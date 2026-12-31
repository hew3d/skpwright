//! Setting the attribute dictionaries of an owner.

use crate::archive_build::geo_reference;
use crate::coherent::owner_exists;
use crate::edit::gone;
use crate::model::geo_located_in;
use crate::{Attributes, Dictionary, Error, Model, Owner, OwnerId, RawModel};

const GEO: &str = "GeoReference";

impl Model {
    /// Replace the attribute dictionaries of an owner. An empty list
    /// removes them, except the model's own `GeoReference` dictionary,
    /// which `set_geo_location` removes.
    ///
    /// The model's own `GeoReference` dictionary, which holds what
    /// [`geo_location`](Self::geo_location) reads, stays after the list when
    /// the owner is [`OwnerId::Model`] and the list has none;
    /// `set_geo_location` removes it.
    pub fn set_attributes(
        &mut self,
        owner: OwnerId,
        mut dictionaries: Vec<Dictionary>,
    ) -> Result<(), Error> {
        let raw_owner = self.raw_owner(owner).ok_or_else(|| gone("owner"))?;
        // The first build of an owner's dictionaries takes no pass over
        // those of every other, so that building them on many owners stays
        // linear.
        if !dictionaries.is_empty()
            && !self.raw.dictionaries.is_empty()
            && self.raw.dictionaries_of(raw_owner).is_empty()
            && owner_exists(&self.raw, raw_owner)
        {
            if raw_owner == Owner::Model {
                self.edit_carried(|carried, _| carried.drop_stream_option_sets());
            }
            let entry = Attributes {
                owner: raw_owner,
                dictionaries,
            };
            if geo_located_in(std::slice::from_ref(&entry)) {
                self.raw.geo_located = true;
            }
            self.raw.append_dictionaries(entry);
            self.changed = true;
            return Ok(());
        }
        if held(&self.raw, raw_owner).eq(dictionaries.iter()) {
            return Ok(());
        }
        if raw_owner == Owner::Layer(0) {
            self.list_default_layer();
        }
        if !owner_exists(&self.raw, raw_owner) {
            return Err(gone("owner"));
        }
        // Without any dictionary the writers make the geo location's from
        // the option entries; the first dictionary would end that.
        if self.raw.dictionaries.is_empty() {
            if let Some(geo) = geo_reference(&self.raw) {
                let keys: Vec<&str> = geo.entries.iter().map(|e| e.0.as_str()).collect();
                let kept = self.raw.carried.has_option_sets(&self.raw);
                self.raw
                    .attributes
                    .retain(|a| !keys.contains(&a.key.as_str()));
                self.raw.dictionaries.push(Attributes {
                    owner: Owner::Model,
                    dictionaries: vec![geo],
                });
                if kept {
                    self.edit_carried(|carried, m| carried.keep_option_sets(m));
                }
            }
        }
        if raw_owner == Owner::Model && dictionaries.iter().all(|d| d.name != GEO) {
            let kept = held(&self.raw, raw_owner).find(|d| d.name == GEO).cloned();
            dictionaries.extend(kept);
        }
        // One entry, where the first of the owner's was.
        let all = &mut self.raw.dictionaries;
        let first = all.iter().position(|a| a.owner == raw_owner);
        all.retain(|a| a.owner != raw_owner);
        let left = dictionaries.len();
        if !dictionaries.is_empty() {
            let at = first.unwrap_or(all.len()).min(all.len());
            all.insert(
                at,
                Attributes {
                    owner: raw_owner,
                    dictionaries,
                },
            );
        }
        if raw_owner == Owner::Model {
            self.edit_carried(|carried, _| carried.drop_stream_option_sets());
        }
        // A nested block stays with a dictionary given again in its place.
        self.raw.carried.cut_dictionaries(raw_owner, &[], left);
        self.raw.geo_located = geo_located_in(&self.raw.dictionaries);
        self.changed = true;
        Ok(())
    }
}

/// The dictionaries of an owner, in the order the model holds them.
fn held(m: &RawModel, owner: Owner) -> impl Iterator<Item = &Dictionary> {
    let entries = m.dictionaries.iter().filter(move |a| a.owner == owner);
    entries.flat_map(|a| &a.dictionaries)
}

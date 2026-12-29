//! The attribute dictionaries of the model's settings and lists (§16.8):
//! the current style, the styles, axes, shadow settings, line styles,
//! scenes and their display, shadow and axes settings, layer folders,
//! hatch patterns, and the lists themselves. Each such record holds its
//! dictionaries in the entity base `0x05dc > 0x05dd`, which leads the
//! record and has no id for the settings that are not listed entities.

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

use std::collections::{HashMap, HashSet};

use crate::archive_read::{attrs_of, entity_id, owned_dictionaries, Dicts, Node, Rec};
use crate::archive_tree::Record;
use crate::Owner;

const FOLDER: u16 = 0x3E80;
const FOLDER_FOLDERS: u16 = 0x3E83;
use crate::features::FOLDER_DEPTH;

/// The list records, each the second record of its section of the
/// model (`0x01f4`), with the owner of their own dictionaries.
const LISTS: [(Owner, [u16; 2]); 8] = [
    (Owner::Materials, [0x01F7, 0x30D4]),
    (Owner::Layers, [0x01F8, 0x3A98]),
    (Owner::Definitions, [0x01F9, 0x1770]),
    (Owner::Scenes, [0x0207, 0x6D60]),
    (Owner::Styles, [0x0206, 0x6978]),
    (Owner::LineStyles, [0x0208, 0x4074]),
    (Owner::HatchPatterns, [0x0211, 0x7D00]),
    (Owner::Environments, [0x0210, 0x7918]),
];

fn node<'a>(n: &Node<'a>, tag: u16) -> Option<Node<'a>> {
    n.node(tag).ok().flatten()
}

/// The dictionaries of the settings and lists of `top`. `scenes` is the
/// count of scenes the model read (a scene past it is dropped); `hatches`
/// maps a hatch pattern's id to its index.
pub(crate) fn read(
    top: &Node<'_>,
    scenes: usize,
    hatches: &HashMap<u32, usize>,
) -> Vec<(Owner, Dicts)> {
    let mut out = Vec::new();
    let mut add = |owner: Owner, rec: Option<Rec<'_>>| {
        let Some(Ok(n)) = rec.map(Node::of) else {
            return;
        };
        out.extend(owned_dictionaries(attrs_of(&n)).map(|d| (owner, d)));
    };
    for (owner, [sec, list]) in LISTS {
        add(owner, node(top, sec).and_then(|s| s.get(list)));
    }
    // The current style settings, then the styles of the list.
    if let Some(mgr) = node(top, 0x0206).and_then(|s| node(&s, 0x6978)) {
        add(
            Owner::CurrentStyle,
            node(&mgr, 0x697B).and_then(|c| c.get(0x6B6C)),
        );
        if let Some(list) = node(&mgr, 0x6979) {
            for (i, r) in list.all(0x6B6C).enumerate() {
                add(Owner::Style(i), Some(r));
            }
        }
    }
    add(
        Owner::Axes,
        node(top, 0x01FC)
            .and_then(|a| node(&a, 0x4650))
            .and_then(|a| a.get(0x07D0)),
    );
    add(
        Owner::ShadowInfo,
        node(top, 0x0204).and_then(|s| s.get(0x6590)),
    );
    if let Some(list) = node(top, 0x0208)
        .and_then(|l| node(&l, 0x4074))
        .and_then(|l| node(&l, 0x4075))
    {
        for (i, r) in list.all(0x4076).enumerate() {
            add(Owner::LineStyle(i), Some(r));
        }
    }
    if let Some(list) = node(top, 0x0207)
        .and_then(|s| node(&s, 0x6D60))
        .and_then(|l| node(&l, 0x6D61))
    {
        for (i, r) in list.all(0x7148).take(scenes).enumerate() {
            let Ok(pg) = Node::of(r) else { continue };
            add(Owner::Scene(i), pg.get(0x6F54));
            add(
                Owner::SceneRendering(i),
                node(&pg, 0x714D).and_then(|o| o.get(0x733C)),
            );
            add(
                Owner::SceneShadowInfo(i),
                node(&pg, 0x714E).and_then(|o| o.get(0x6590)),
            );
            add(
                Owner::SceneAxes(i),
                node(&pg, 0x714F)
                    .and_then(|o| node(&o, 0x4650))
                    .and_then(|a| a.get(0x07D0)),
            );
        }
    }
    if let Some(root) = node(top, 0x01F8)
        .and_then(|s| node(&s, 0x3A98))
        .and_then(|w| node(&w, 0x3A9B))
        .and_then(|w| node(&w, FOLDER))
    {
        let mut next = 0;
        folders(&root, 0, &mut next, &mut add);
    }
    if let Some(items) = node(top, 0x0211)
        .and_then(|l| node(&l, 0x7D00))
        .and_then(|l| node(&l, 0x7D01))
    {
        for r in items.all(0x7D0A) {
            let Ok(n) = Node::of(r) else { continue };
            if let Some(&i) = entity_id(&n).ok().and_then(|id| hatches.get(&id)) {
                add(Owner::HatchPattern(i), Some(r));
            }
        }
    }
    out
}

/// The folders under `n`, in pre-order, as `archive_read_features` lists them.
fn folders(
    n: &Node<'_>,
    depth: usize,
    next: &mut usize,
    add: &mut dyn FnMut(Owner, Option<Rec<'_>>),
) {
    let Some(sub) = n.node(FOLDER_FOLDERS).ok().flatten() else {
        return;
    };
    for r in sub.all(FOLDER) {
        let Ok(f) = Node::of(r) else { continue };
        if depth >= FOLDER_DEPTH {
            continue;
        }
        add(Owner::LayerFolder(*next), Some(r));
        *next = next.saturating_add(1);
        folders(&f, depth.saturating_add(1), next, add);
    }
}

/// The places of the records of the lists owners are numbered in, each
/// list taken once, so that each owner is found without a search.
#[derive(Default)]
struct Places {
    /// By the path of the list and the tag counted, the places among its
    /// children.
    lists: HashMap<(&'static [u16], u16), Vec<usize>>,
    /// The way to each layer folder, in pre-order: its place among the
    /// records of each folder list on the way.
    folders: Option<Vec<Vec<usize>>>,
}

impl Places {
    /// The `i`th record with `tag` of the list at `path`.
    fn nth<'a>(
        &mut self,
        top: &'a mut Record,
        path: &'static [u16],
        tag: u16,
        i: usize,
    ) -> Option<&'a mut Record> {
        let kids = top.path_mut(path)?.children_mut()?;
        let places = self.lists.entry((path, tag)).or_insert_with(|| {
            let tagged = kids.iter().enumerate().filter(|(_, r)| r.tag == tag);
            tagged.map(|(at, _)| at).collect()
        });
        kids.get_mut(*places.get(i)?)
    }

    /// The layer folder in pre-order position `i`.
    fn folder<'a>(&mut self, top: &'a mut Record, i: usize) -> Option<&'a mut Record> {
        let mut at = top.path_mut(&[0x01F8, 0x3A98, 0x3A9B, FOLDER])?;
        let folders = self.folders.get_or_insert_with(|| {
            let mut ways = Vec::new();
            folder_ways(at, &mut Vec::new(), &mut ways);
            ways
        });
        for &k in folders.get(i)? {
            at = at.get_mut(FOLDER_FOLDERS)?.children_mut()?.get_mut(k)?;
        }
        Some(at)
    }
}

/// The ways to the folders under `n`, in pre-order.
fn folder_ways(n: &mut Record, way: &mut Vec<usize>, out: &mut Vec<Vec<usize>>) {
    let Some(kids) = n.get_mut(FOLDER_FOLDERS).and_then(Record::children_mut) else {
        return;
    };
    for (k, r) in kids.iter_mut().enumerate() {
        if r.tag == FOLDER {
            way.push(k);
            out.push(way.clone());
            folder_ways(r, way, out);
            way.pop();
        }
    }
}

/// The record of a settings or list owner in `top`.
fn locate<'a>(top: &'a mut Record, owner: Owner, places: &mut Places) -> Option<&'a mut Record> {
    const SCENES: &[u16] = &[0x0207, 0x6D60, 0x6D61];
    if let Some((_, path)) = LISTS.iter().find(|(o, _)| *o == owner) {
        return top.path_mut(path);
    }
    match owner {
        Owner::CurrentStyle => top.path_mut(&[0x0206, 0x6978, 0x697B, 0x6B6C]),
        Owner::Style(i) => places.nth(top, &[0x0206, 0x6978, 0x6979], 0x6B6C, i),
        Owner::Axes => top.path_mut(&[0x01FC, 0x4650, 0x07D0]),
        Owner::ShadowInfo => top.path_mut(&[0x0204, 0x6590]),
        Owner::LineStyle(i) => places.nth(top, &[0x0208, 0x4074, 0x4075], 0x4076, i),
        Owner::Scene(i) => places.nth(top, SCENES, 0x7148, i)?.path_mut(&[0x6F54]),
        Owner::SceneRendering(i) => places
            .nth(top, SCENES, 0x7148, i)?
            .path_mut(&[0x714D, 0x733C]),
        Owner::SceneShadowInfo(i) => places
            .nth(top, SCENES, 0x7148, i)?
            .path_mut(&[0x714E, 0x6590]),
        Owner::SceneAxes(i) => places
            .nth(top, SCENES, 0x7148, i)?
            .path_mut(&[0x714F, 0x4650, 0x07D0]),
        Owner::HatchPattern(i) => places.nth(top, &[0x0211, 0x7D00, 0x7D01], 0x7D0A, i),
        Owner::LayerFolder(i) => places.folder(top, i),
        _ => None,
    }
}

/// Put `attrs` (a `0x05dd` record) into the entity base of `rec`: in
/// the base it has, else in a new one that leads the record (after the
/// `0x0063` word that opens the definition list, `n-attr-definitions`).
fn attach(rec: &mut Record, attrs: Record) {
    let Some(kids) = rec.children_mut() else {
        return;
    };
    match kids.iter_mut().find(|r| r.tag == 0x05DC) {
        Some(base) => {
            base.remove(0x05DD);
            base.set(attrs);
        }
        None => {
            let at = kids.iter().take_while(|r| r.tag == 0x0063).count();
            kids.insert(at, Record::kids(0x05DC, vec![attrs]))
        }
    }
}

/// Write the dictionaries of the settings and lists into `top`; `attrs`
/// gives an owner's `0x05dd` record. Returns how many owners' dictionaries
/// have no record to sit in.
pub(crate) fn write(
    model: &crate::RawModel,
    top: &mut Record,
    attrs: &mut dyn FnMut(Owner) -> Option<Record>,
) -> usize {
    let mut lost = 0usize;
    let mut seen = HashSet::new();
    let owners = model.dictionaries.iter().map(|a| a.owner);
    let mut places = Places::default();
    for owner in owners.filter(|o| o.is_settings() && seen.insert(*o)) {
        let Some(a) = attrs(owner) else { continue };
        match locate(top, owner, &mut places) {
            Some(r) => attach(r, a),
            None => lost = lost.saturating_add(1),
        }
    }
    lost
}

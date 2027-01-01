//! Reading the post-2017 features of an archive container (`crate::features`):
//! the hatch pattern list and the places that name a pattern. Called from
//! `archive_read::parse_entries`; every child record this module knows is
//! listed, and one it does not know is reported, as in `archive_read`.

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

use std::collections::{BTreeMap, HashMap, HashSet};

use crate::archive_catalogue::SKIPPED;
use crate::archive_read::{
    charge_attributes, entity_id, id_too_wide, pool, report_unknown, section, text, uint, Node, Rec,
};
use crate::archive_settings::ids_checked;
use crate::carried::Carried;
use crate::features::{
    pattern_lines, unbase64, Crs, Environment, EnvironmentImage, HatchPattern, HatchTexture,
    LayerFolder, PageEnvironment, PbrMaterial, PbrTexture, Procedure, ProcedureKind, RenderHatch,
    Snap,
};
use crate::features::{PageExtras, ProcedureResult};
use crate::zip::Entries;
use crate::{Diagnostic, Features, PlacedInstance};

/// The top-level hatch pattern list (`0x0211`), a list wrapper (`0x7d00`)
/// of an item list (`0x7d01`) of items (`0x7d0a`).
const HATCH_LIST: u16 = 0x0211;
const HATCH_WRAPPER: u16 = 0x7D00;
const HATCH_ITEMS: u16 = 0x7D01;
const HATCH_ITEM: u16 = 0x7D0A;
/// The item's name, twice (always the same text in the corpus; the roles
/// are candidates).
const HATCH_NAME: u16 = 0x7D15;
const HATCH_NAME_ALT: u16 = 0x7D0B;
/// The item's preview: a container holding the archive path (`0x2134`).
const HATCH_THUMBNAIL: u16 = 0x7D10;
const HATCH_THUMBNAIL_PATH: u16 = 0x2134;
const ENTITY: u16 = 0x05DC;

/// A material's hatch pattern id (child of `0x32c8`).
const MATERIAL_HATCH: u16 = 0x32CF;
/// A section plane's hatch pattern id (child of `0x445c`).
pub(crate) const SECTION_HATCH: u16 = 0x4460;
/// An instance's hatch pattern id (child of `0x1964`).
pub(crate) const INSTANCE_HATCH: u16 = 0x1969;

/// The rendering options' hatch settings: a container (`0x7388`) of one
/// record (`0x7d0a`) that mirrors the style document's item 7019.
const RENDER_HATCH: u16 = 0x7388;
const RO_COLOR: u16 = 0x7D0C;
const RO_SLOT_A: u16 = 0x7D0D;
const RO_SLOT_B: u16 = 0x7D12;
const RO_X_SCALE: u16 = 0x7D0E;
const RO_Y_SCALE: u16 = 0x7D0F;
const RO_ROTATION: u16 = 0x7D14;
const RO_PATTERN: u16 = 0x7D11;
const RO_PAT_NAME: u16 = 0x7D13;
/// The section fill color of the rendering options.
const RO_SECTION_FILL: u16 = 0x7373;

/// The layer section (`0x01f8 > 0x3a98`): the layer list, and the folder
/// tree (`0x3a9b`) whose root record (`0x3e80`) has no id.
const LAYER_SECTION: u16 = 0x01F8;
const LAYER_LIST_WRAPPER: u16 = 0x3A98;
const LAYER_LIST: u16 = 0x3A99;
const LAYER_FOLDERS: u16 = 0x3A9B;
const LAYER: u16 = 0x3C8C;
/// A layer's page behavior and line style (child of `0x3c8c`).
const LAYER_PAGE_BEHAVIOR: u16 = 0x3C90;
const LAYER_LINE_STYLE: u16 = 0x3C91;
const FOLDER: u16 = 0x3E80;
const FOLDER_NAME: u16 = 0x3E81;
const FOLDER_HIDDEN: u16 = 0x3E82;
const FOLDER_FOLDERS: u16 = 0x3E83;
const FOLDER_LAYERS: u16 = 0x3E84;
const FOLDER_NEW_PAGES: u16 = 0x3E85;
use crate::features::FOLDER_DEPTH;

/// The line style list (`0x0208 > 0x4074 > 0x4075`) of `0x4076` items.
const LINE_STYLES: u16 = 0x0208;
const LINE_STYLE: u16 = 0x4076;
const LINE_STYLE_COLOUR: u16 = 0x407B;

/// The coordinate reference system section (`0x0218`) and its record.
const CRS_SECTION: u16 = 0x0218;
const CRS: u16 = 0x7E90;
const CRS_NAME: u16 = 0x7E97;
const CRS_DESCRIPTION: u16 = 0x7E98;
const CRS_MAP_ZONE: u16 = 0x7E9C;

/// The archive entry of a pattern's definition, by the folder it is in.
pub(crate) fn xml_entry(folder: &str) -> String {
    format!("hatchpatterns/{folder}/hatchpattern.xml")
}

/// The hatch patterns of a file, and the id each is named by.
pub(crate) struct HatchTable {
    pub(crate) patterns: Vec<HatchPattern>,
    /// Persistent id -> index into `patterns`.
    pub(crate) index: HashMap<u32, usize>,
}

fn skipped(diags: &mut Vec<Diagnostic>, class: impl Into<String>, at: usize, bytes: usize) {
    diags.push(Diagnostic::Skipped {
        class: class.into(),
        at,
        bytes,
    });
}

/// The folder of the first definition (`<prefix><folder><suffix>`) that
/// carries each name, built by one pass over the archive the first time a
/// fallback needs it. Every candidate entry is inflated once, however many
/// items fall back.
#[derive(Default)]
struct NameIndex(Option<HashMap<String, String>>);

impl NameIndex {
    fn folder_of(
        &mut self,
        zip: &dyn Entries,
        prefix: &str,
        suffix: &str,
        name_in: impl Fn(&str) -> Option<String>,
        name: &str,
    ) -> Option<String> {
        let map = self.0.get_or_insert_with(|| {
            let mut map = HashMap::new();
            for (entry, _) in zip.list() {
                let Some(folder) = entry
                    .strip_prefix(prefix)
                    .and_then(|e| e.strip_suffix(suffix))
                else {
                    continue;
                };
                let Some(bytes) = zip.peek(&entry).ok().flatten() else {
                    continue;
                };
                let xml = String::from_utf8_lossy(&bytes);
                if charge_attributes(&xml, zip.budget()).is_err() {
                    break;
                }
                if let Some(n) = name_in(&xml) {
                    map.entry(n).or_insert_with(|| folder.to_string());
                }
            }
            map
        });
        map.get(name).cloned()
    }
}

/// The name a `hatchpattern.xml` carries.
fn pattern_name_in(xml: &str) -> Option<String> {
    crate::archive_read::xml_attrs(xml, "<hp:hatchpattern ")?.remove("name")
}

/// The name an `environment.xml` carries.
fn environment_name_in(xml: &str) -> Option<String> {
    let (_, rest) = xml.split_once("<env:environment ")?;
    let a = ordered_attrs(rest.get(..crate::archive_read::tag_end(rest)?)?);
    a.into_iter().find(|(k, _)| k == "name").map(|(_, v)| v)
}

/// The hatch pattern list: each item's name and thumbnail from
/// `model.dat`, the rest from the pattern's `hatchpattern.xml`. A damaged
/// item is skipped and recorded.
pub(crate) fn hatch_patterns(
    top: &Node<'_>,
    zip: &dyn Entries,
    diags: &mut Vec<Diagnostic>,
) -> HatchTable {
    let mut table = HatchTable {
        patterns: Vec::new(),
        index: HashMap::new(),
    };
    let before = diags.len();
    let Some(list) = pool(top, HATCH_LIST, diags) else {
        return table;
    };
    report_unknown(&list, &[HATCH_WRAPPER], "hatch list", diags);
    let Some(wrapper) = pool(&list, HATCH_WRAPPER, diags) else {
        return table;
    };
    report_unknown(&wrapper, &[ENTITY, HATCH_ITEMS], "hatch list", diags);
    let Some(items) = pool(&wrapper, HATCH_ITEMS, diags) else {
        return table;
    };
    if diags
        .iter()
        .skip(before)
        .any(|d| matches!(d, Diagnostic::Skipped { class, .. } if class.starts_with("damaged ")))
    {
        zip.leave_out("hatchpatterns/");
    }
    report_unknown(&items, &[HATCH_ITEM], "hatch list", diags);
    let mut names = NameIndex::default();
    for r in items.all(HATCH_ITEM) {
        match item(r, zip, &mut names, diags) {
            Ok((id, pattern)) => {
                table.index.insert(id, table.patterns.len());
                table.patterns.push(pattern);
            }
            Err(_) => {
                zip.leave_out("hatchpatterns/");
                skipped(diags, "hatch pattern", r.record_at(), r.record_len())
            }
        }
    }
    table
}

fn item(
    r: Rec<'_>,
    zip: &dyn Entries,
    names: &mut NameIndex,
    diags: &mut Vec<Diagnostic>,
) -> Result<(u32, HatchPattern), crate::model::Error> {
    let n = Node::of(r)?;
    n.budget.reserve_of::<[HatchPattern; 2]>(1)?;
    report_unknown(
        &n,
        &[ENTITY, HATCH_NAME, HATCH_NAME_ALT, HATCH_THUMBNAIL],
        "hatch pattern",
        diags,
    );
    let id = entity_id(&n)?;
    let name = text(n.get(HATCH_NAME).or_else(|| n.get(HATCH_NAME_ALT)));
    if n.get(HATCH_NAME).is_some()
        && n.get(HATCH_NAME_ALT).is_some()
        && text(n.get(HATCH_NAME)) != text(n.get(HATCH_NAME_ALT))
    {
        skipped(
            diags,
            "hatch pattern names differ",
            r.record_at(),
            r.record_len(),
        );
    }
    let mut pattern = HatchPattern {
        name: name.clone(),
        ..HatchPattern::default()
    };
    // The preview is named by its full archive path.
    if let Some(t) = n.node(HATCH_THUMBNAIL)? {
        report_unknown(&t, &[HATCH_THUMBNAIL_PATH], "hatch thumbnail", diags);
        let path = text(t.get(HATCH_THUMBNAIL_PATH));
        if !path.is_empty() {
            pattern.thumbnail = zip.read(&path).ok().flatten();
            if pattern.thumbnail.is_none() {
                skipped(diags, path, t.at.saturating_sub(6), t.len.saturating_add(6));
            }
        }
    }
    // The definition: `hatchpatterns/<name>/` in the files seen, whose
    // folder name is not recorded. Candidates, in turn: the name, the
    // folder the preview sits beside (`<folder>_1`), the name as a folder
    // name is made of it, and the one definition that carries the name.
    let preview_folder = n
        .node(HATCH_THUMBNAIL)?
        .map(|t| text(t.get(HATCH_THUMBNAIL_PATH)))
        .and_then(|p| {
            p.strip_prefix("hatchpatterns/")?
                .strip_suffix("_1/thumbnail.jpg")
                .map(str::to_string)
        });
    let sanitized = crate::archive_build::entry_name(&name, &mut HashSet::new());
    let found = [Some(name.clone()), preview_folder, Some(sanitized)]
        .into_iter()
        .flatten()
        .find_map(|f| {
            let bytes = zip.read(&xml_entry(&f)).ok().flatten()?;
            Some((f, bytes))
        })
        .or_else(|| {
            let folder = names.folder_of(
                zip,
                "hatchpatterns/",
                "/hatchpattern.xml",
                pattern_name_in,
                &name,
            )?;
            let bytes = zip.read(&xml_entry(&folder)).ok().flatten()?;
            Some((folder, bytes))
        });
    match found {
        Some((folder, bytes)) => definition(
            &String::from_utf8_lossy(&bytes),
            &folder,
            zip,
            &mut pattern,
            diags,
            r,
        ),
        None => skipped(diags, xml_entry(&name), r.record_at(), r.record_len()),
    }
    Ok((id, pattern))
}

/// The attributes of `<hp:hatchpattern …>` (in the order the writer gives
/// them: `name`, `colorRed`, `colorGreen`, `colorBlue`, `hasTexture`,
/// `xScale`, `yScale`, `rotationAngle`, `hasPat`, then `patName` and
/// `patData` when `hasPat` is 1) and its `textureName` child, if any.
fn definition(
    xml: &str,
    folder: &str,
    zip: &dyn Entries,
    pattern: &mut HatchPattern,
    diags: &mut Vec<Diagnostic>,
    r: Rec<'_>,
) {
    // The attributes, and the lines the data of one gives.
    let budget = zip.budget();
    let copies = budget.copy(xml.len().saturating_mul(4));
    if copies.is_err() || charge_attributes(xml, budget).is_err() {
        return;
    }
    let Some(a) = crate::archive_read::xml_attrs(xml, "<hp:hatchpattern ") else {
        skipped(
            diags,
            "hatchpattern.xml without a pattern",
            r.record_at(),
            r.record_len(),
        );
        return;
    };
    let num = |k: &str| a.get(k).and_then(|v| v.parse::<f64>().ok());
    let byte = |k: &str, d: u8| a.get(k).and_then(|v| v.parse::<u8>().ok()).unwrap_or(d);
    pattern.color = [
        byte("colorRed", 255),
        byte("colorGreen", 255),
        byte("colorBlue", 255),
    ];
    pattern.x_scale = num("xScale").unwrap_or(1.0);
    pattern.y_scale = num("yScale").unwrap_or(1.0);
    pattern.rotation = num("rotationAngle").unwrap_or(0.0);
    if a.get("hasPat").map(String::as_str) == Some("1") {
        pattern.pat_name = Some(a.get("patName").cloned().unwrap_or_default());
        let data = a.get("patData").map(String::as_str).unwrap_or("");
        match unbase64(data).and_then(|b| pattern_lines(&b)) {
            Some(lines) => pattern.lines = lines,
            None => skipped(
                diags,
                "hatch pattern data does not tile as lines",
                r.record_at(),
                r.record_len(),
            ),
        }
    }
    if a.get("hasTexture").map(String::as_str) == Some("1") {
        if let Some(t) = crate::archive_read::xml_attrs(xml, "<textureName ") {
            let path = t.get("path").cloned().unwrap_or_default();
            let entry = format!("hatchpatterns/{folder}/{}", path.trim_start_matches("./"));
            let png = zip.read(&entry).ok().flatten();
            if png.is_none() {
                skipped(diags, entry, r.record_at(), r.record_len());
            }
            pattern.texture = Some(HatchTexture {
                id: t.get("id").and_then(|v| v.parse().ok()).unwrap_or(1),
                path,
                file_name: t.get("file_name").cloned().unwrap_or_default(),
                png: png.unwrap_or_default(),
            });
        }
    }
}

/// The features of a file: the hatch patterns and every reference to one.
/// `materials` maps a material id to its slot (index + 1); `scanned`
/// holds what the entity walk met.
pub(crate) fn features(
    top: &Node<'_>,
    zip: &dyn Entries,
    hatches: &HatchTable,
    materials: &HashMap<u32, u16>,
    layers: &HashMap<u32, u16>,
    scanned: Scanned<'_>,
    diags: &mut Vec<Diagnostic>,
) -> Features {
    let mut f = Features {
        hatch_patterns: hatches.patterns.clone(),
        ..Features::default()
    };
    if let Some(list) = section(top, 0x01F7, &[0x30D4, 0x30D5], diags) {
        for r in list.all(0x32C8) {
            let Ok(m) = Node::of(r) else { continue };
            let Some(hid) = uint(m.get(MATERIAL_HATCH)) else {
                continue;
            };
            let slot = entity_id(&m).ok().and_then(|id| materials.get(&id));
            let at = slot.and_then(|s| usize::from(*s).checked_sub(1));
            match (at, hatches.index.get(&hid)) {
                (Some(at), Some(h)) => f.material_hatch.push((at, *h)),
                _ => skipped(
                    diags,
                    "material hatch reference",
                    r.record_at(),
                    r.record_len(),
                ),
            }
        }
    }
    for &(i, hid) in scanned.instance_hatch {
        match hatches.index.get(&hid) {
            Some(h) => f.instance_hatch.push((i, *h)),
            None => skipped(diags, "instance hatch reference", 0, 0),
        }
    }
    f.render_hatch = render_hatch(top, diags);
    crate::ObjectIds::places(
        &mut scanned.object_ids.hatch_patterns,
        hatches.index.iter().map(|(&id, &at)| (id, at)),
    );
    layer_features(
        top,
        layers,
        &mut f,
        scanned.carried,
        scanned.object_ids,
        diags,
    );
    f.crs = crs(top, diags);
    pbr_materials(top, zip, materials, scanned.material_folders, &mut f, diags);
    let env_index = environments(top, zip, &mut f, diags);
    crate::ObjectIds::places(
        &mut scanned.object_ids.environments,
        env_index.iter().map(|(&id, &at)| (id, at)),
    );
    page_environments(top, &env_index, &mut f, diags);
    page_extras(top, &mut f, diags);
    f.snaps = scanned.snaps;
    procedures(
        top,
        scanned.results,
        scanned.definition_links,
        scanned.bare_procedures,
        &mut f,
        diags,
    );
    f
}

/// What the entity walk of `archive_read` hands over for the features.
pub(crate) struct Scanned<'a> {
    /// `(instance index, hatch id)` as the entity walk met them.
    pub(crate) instance_hatch: &'a [(usize, u32)],
    /// The snaps of the model and of the definitions.
    pub(crate) snaps: Vec<Snap>,
    /// `(definition index, placements in the wrapper of its result)`.
    pub(crate) results: Vec<(usize, Vec<PlacedInstance>)>,
    /// `(definition container id, index into the definitions)`, sorted.
    pub(crate) definition_links: &'a [(u32, usize)],
    /// The definitions whose procedure record holds no parameters, filled
    /// by the read.
    pub(crate) bare_procedures: &'a mut HashSet<usize>,
    /// What the model carries for writing it again.
    pub(crate) carried: &'a mut Carried,
    /// The ids of the objects that are not entities.
    pub(crate) object_ids: &'a mut crate::ObjectIds,
    /// The folder a writer gives each material, which a PBR slot can share
    /// the image of.
    pub(crate) material_folders: &'a HashSet<String>,
}

/// A layer's index in `RawModel::layers` from its id.
fn layer_index(layers: &HashMap<u32, u16>, id: u32) -> Option<usize> {
    usize::from(*layers.get(&id)?).checked_sub(1)
}

/// The layers' line styles and page behavior, and the layer folders.
/// `layers` maps a layer id to its slot (index + 1).
fn layer_features(
    top: &Node<'_>,
    layers: &HashMap<u32, u16>,
    f: &mut Features,
    carried: &mut Carried,
    object_ids: &mut crate::ObjectIds,
    diags: &mut Vec<Diagnostic>,
) {
    let line_styles: HashMap<u32, usize> = section(top, LINE_STYLES, &[0x4074, 0x4075], diags)
        .map(|list| {
            // The colour of each, in list order; a style without one
            // keeps its place.
            carried.read_line_colours(
                list.all(LINE_STYLE)
                    .map(|r| {
                        let n = Node::of(r).ok()?;
                        n.get(LINE_STYLE_COLOUR)?.data.try_into().ok()
                    })
                    .collect(),
            );
            for (at, r) in list.all(LINE_STYLE).enumerate() {
                let id = Node::of(r).and_then(|n| entity_id(&n));
                crate::ObjectIds::push(&mut object_ids.line_styles, at, id.unwrap_or(0));
            }
            // A style whose id is too wide to read is left out, and reported.
            let mut ids = Vec::new();
            for r in list.all(LINE_STYLE) {
                let Ok(n) = Node::of(r) else { continue };
                match entity_id(&n) {
                    Ok(id) => ids.push(id),
                    Err(_) if id_too_wide(&n) => {
                        skipped(diags, "line style", r.record_at(), r.record_len());
                    }
                    Err(_) => {}
                }
            }
            ids.into_iter().enumerate().map(|(i, id)| (id, i)).collect()
        })
        .unwrap_or_default();
    if let Some(list) = section(top, LAYER_SECTION, &[LAYER_LIST_WRAPPER, LAYER_LIST], diags) {
        for r in list.all(LAYER) {
            let Ok(l) = Node::of(r) else { continue };
            let Some(index) = entity_id(&l).ok().and_then(|id| layer_index(layers, id)) else {
                continue;
            };
            if let Some(b) = uint(l.get(LAYER_PAGE_BEHAVIOR)).filter(|b| *b != 0) {
                f.layer_page_behavior.push((index, b));
            }
            if let Some(sr) = l.get(LAYER_LINE_STYLE) {
                match uint(Some(sr)).and_then(|id| line_styles.get(&id)) {
                    Some(s) => f.layer_line_styles.push((index, *s)),
                    None => skipped(diags, "layer line style", sr.record_at(), sr.record_len()),
                }
            }
        }
    }
    let Some(wrapper) = section(
        top,
        LAYER_SECTION,
        &[LAYER_LIST_WRAPPER, LAYER_FOLDERS],
        diags,
    ) else {
        return;
    };
    let Some(root) = wrapper.get(FOLDER) else {
        return;
    };
    let Ok(root) = Node::of(root) else {
        skipped(diags, "layer folders", root_off(&wrapper), wrapper.len);
        return;
    };
    let (folders, plain) = folder_children(&root, layers, 0, diags);
    let mut pids = Vec::new();
    folder_ids(&root, 0, &mut pids);
    for (at, id) in pids.into_iter().enumerate() {
        crate::ObjectIds::push(&mut object_ids.layer_folders, at, id.unwrap_or(0));
    }
    // The root holds the folders and nothing else: a loose layer is in
    // no list, and its own flags stay clear. Another value of its records
    // is carried ([`crate::carried::constants`]).
    if !plain {
        skipped(
            diags,
            "layer folder root",
            root.at.saturating_sub(6),
            root.len.saturating_add(6),
        );
    }
    f.layer_folders = folders;
}

fn root_off(n: &Node<'_>) -> usize {
    n.at.saturating_sub(6)
}

/// The folders under `n` (`0x3e83`), and whether the whole subtree read
/// without loss.
fn folder_children(
    n: &Node<'_>,
    layers: &HashMap<u32, u16>,
    depth: usize,
    diags: &mut Vec<Diagnostic>,
) -> (Vec<LayerFolder>, bool) {
    let Some(sub) = n.get(FOLDER_FOLDERS) else {
        return (Vec::new(), true);
    };
    let mut out = Vec::new();
    let mut ok = true;
    let Ok(sub) = Node::of(sub) else {
        skipped(diags, "layer folders", sub.record_at(), sub.record_len());
        return (out, false);
    };
    report_unknown(&sub, &[FOLDER], "layer folders", diags);
    for r in sub.all(FOLDER) {
        if depth >= FOLDER_DEPTH {
            skipped(
                diags,
                "layer folders nested too deep",
                r.record_at(),
                r.record_len(),
            );
            ok = false;
            continue;
        }
        let Ok(fnode) = Node::of(r) else {
            skipped(diags, "layer folder", r.record_at(), r.record_len());
            ok = false;
            continue;
        };
        report_unknown(
            &fnode,
            &[
                ENTITY,
                FOLDER_NAME,
                FOLDER_HIDDEN,
                FOLDER_FOLDERS,
                FOLDER_LAYERS,
                FOLDER_NEW_PAGES,
            ],
            "layer folder",
            diags,
        );
        let mut members = Vec::new();
        if n.budget.reserve_of::<LayerFolder>(1).is_err() {
            break;
        }
        let (member_ids, cut) = ids_checked(fnode.get(FOLDER_LAYERS));
        if cut {
            skipped(
                diags,
                "layer folder member list",
                r.record_at(),
                r.record_len(),
            );
            ok = false;
        }
        for id in member_ids {
            match layer_index(layers, id) {
                Some(i) => members.push(i),
                // Of an id of one byte.
                None if n.budget.reserve(SKIPPED).is_err() => break,
                None => {
                    skipped(diags, "layer folder member", r.record_at(), r.record_len());
                    ok = false;
                }
            }
        }
        let (folders, inner) = folder_children(&fnode, layers, depth.saturating_add(1), diags);
        ok &= inner;
        out.push(LayerFolder {
            name: text(fnode.get(FOLDER_NAME)),
            hidden: uint(fnode.get(FOLDER_HIDDEN)).unwrap_or(0) != 0,
            hidden_on_new_pages: uint(fnode.get(FOLDER_NEW_PAGES)).unwrap_or(0) != 0,
            layers: members,
            folders,
        });
    }
    (out, ok)
}

/// The coordinate reference system; `None` while its record is empty.
fn crs(top: &Node<'_>, diags: &mut Vec<Diagnostic>) -> Option<Crs> {
    let sec = pool(top, CRS_SECTION, diags)?;
    report_unknown(&sec, &[CRS], "crs section", diags);
    let r = sec.get(CRS)?;
    if r.data.is_empty() {
        return None;
    }
    let Ok(n) = Node::of(r) else {
        skipped(diags, "crs", r.record_at(), r.record_len());
        return None;
    };
    // A record that is there but not an f64 is reported and reads as 0.
    let f64_of = |tag: u16, diags: &mut Vec<Diagnostic>| match n.get(tag) {
        None => 0.0,
        Some(r) => match <[u8; 8]>::try_from(r.data) {
            Ok(a) => f64::from_le_bytes(a),
            Err(_) => {
                skipped(
                    diags,
                    format!("crs record {tag:#06x}"),
                    r.record_at(),
                    r.record_len(),
                );
                0.0
            }
        },
    };
    let mut c = Crs {
        eastings: f64_of(0x7E91, diags),
        northings: f64_of(0x7E92, diags),
        height: f64_of(0x7E93, diags),
        x_axis: [f64_of(0x7E94, diags), f64_of(0x7E95, diags)],
        scale: f64_of(0x7E96, diags),
        name: text(n.get(CRS_NAME)),
        description: text(n.get(CRS_DESCRIPTION)),
        map_zone: text(n.get(CRS_MAP_ZONE)),
        geodetic_datum: text(n.get(0x7E99)),
        vertical_datum: text(n.get(0x7E9A)),
        map_projection: text(n.get(0x7E9B)),
        map_unit: text(n.get(0x7E9D)),
        map_unit_meters: n
            .get(0x7E9E)
            .and_then(|r| crate::extract::le_bytes::<8>(r.data, 0))
            .map(f64::from_le_bytes),
        tgl_id: text(n.get(0x7E9F)),
        calibration_file_name: text(n.get(0x7EA0)),
        unknown: Vec::new(),
    };
    const KNOWN: [u16; 16] = [
        0x7E91,
        0x7E92,
        0x7E93,
        0x7E94,
        0x7E95,
        0x7E96,
        CRS_NAME,
        CRS_DESCRIPTION,
        CRS_MAP_ZONE,
        0x7E99,
        0x7E9A,
        0x7E9B,
        0x7E9D,
        0x7E9E,
        0x7E9F,
        0x7EA0,
    ];
    for k in &n.kids {
        if !KNOWN.contains(&k.tag) {
            if n.budget.reserve_of::<(u16, Vec<u8>)>(1).is_err() {
                break;
            }
            c.unknown.push((k.tag, k.to_vec()));
        }
    }
    Some(c)
}

fn f32_of(r: Option<Rec<'_>>) -> Option<f32> {
    <[u8; 4]>::try_from(r?.data).ok().map(f32::from_le_bytes)
}

/// The rendering options' hatch settings; `None` while they are the
/// defaults (the fill color then being the section fill color).
fn render_hatch(top: &Node<'_>, diags: &mut Vec<Diagnostic>) -> Option<RenderHatch> {
    let ro = top.node(0x01FB).ok()??.node(0x733C).ok()??;
    let r = ro.get(RENDER_HATCH)?;
    let n = Node::of(r).ok()?;
    report_unknown(&n, &[HATCH_ITEM], "rendering hatch", diags);
    let inner = n.get(HATCH_ITEM)?;
    let Ok(h) = Node::of(inner) else {
        skipped(
            diags,
            "rendering hatch",
            inner.record_at(),
            inner.record_len(),
        );
        return None;
    };
    report_unknown(
        &h,
        &[
            RO_COLOR,
            RO_SLOT_A,
            RO_SLOT_B,
            RO_X_SCALE,
            RO_Y_SCALE,
            RO_ROTATION,
            RO_PATTERN,
            RO_PAT_NAME,
        ],
        "rendering hatch",
        diags,
    );
    let bad = |diags: &mut Vec<Diagnostic>| {
        skipped(
            diags,
            "rendering hatch",
            inner.record_at(),
            inner.record_len(),
        )
    };
    let Some(color) = h
        .get(RO_COLOR)
        .and_then(|c| <[u8; 4]>::try_from(c.data).ok())
    else {
        bad(diags);
        return None;
    };
    let (Some(x_scale), Some(y_scale), Some(rotation)) = (
        f32_of(h.get(RO_X_SCALE)),
        f32_of(h.get(RO_Y_SCALE)),
        f32_of(h.get(RO_ROTATION)),
    ) else {
        bad(diags);
        return None;
    };
    let lines = match h.get(RO_PATTERN) {
        None => Vec::new(),
        // A line is of 24 bytes, and a dash of 8.
        Some(p) if p.budget.copy(p.data.len().saturating_mul(3)).is_err() => return None,
        Some(p) => match pattern_lines(p.data) {
            Some(l) => l,
            None => {
                bad(diags);
                return None;
            }
        },
    };
    let slot = |t: u16| h.get(t).map(Rec::to_vec).unwrap_or_default();
    let found = RenderHatch {
        color,
        x_scale,
        y_scale,
        rotation,
        pat_name: text(h.get(RO_PAT_NAME)),
        lines,
        texture_slots: [slot(RO_SLOT_A), slot(RO_SLOT_B)],
    };
    // The fill colour is the section fill colour, written twice: with the
    // rest at its defaults there is nothing of the hatch to carry.
    let fill = ro
        .get(RO_SECTION_FILL)
        .and_then(|c| <[u8; 4]>::try_from(c.data).ok());
    let plain = RenderHatch {
        color: fill.unwrap_or(RenderHatch::default().color),
        ..RenderHatch::default()
    };
    (found != plain).then_some(found)
}

// ------------------------------------------------- physically based materials

/// The attributes of `mat:material` the reader types; any other is kept
/// on [`PbrMaterial::other_material_attrs`].
pub(crate) const MATERIAL_ATTRS: [&str; 11] = [
    "name",
    "type",
    "workflow",
    "colorRed",
    "colorGreen",
    "colorBlue",
    "colorizeType",
    "trans",
    "useTrans",
    "pbrPromoState",
    "hasTexture",
];

/// The attributes of a start tag in file order; `tag` is the text between
/// the element name and the closing `>` (a trailing `/` is ignored).
pub(crate) fn ordered_attrs(tag: &str) -> Vec<(String, String)> {
    let mut out = Vec::new();
    let mut rest = tag.trim_end_matches('/');
    while let Some((key, value)) = rest.split_once("=\"") {
        let Some((value, after)) = value.split_once('"') else {
            break;
        };
        out.push((key.trim().to_string(), crate::archive_read::unescape(value)));
        rest = after;
    }
    out
}

/// One element of an XML fragment, as [`elements`] scans them.
pub(crate) struct Elem {
    pub(crate) name: String,
    pub(crate) attrs: Vec<(String, String)>,
    /// The element's text; empty for a self-closing element.
    pub(crate) text: String,
    /// The element exactly as the fragment has it.
    pub(crate) raw: String,
}

/// The child elements of `s`, one level deep: a start tag with its end
/// tag, or a self-closing tag. Comments and declarations are skipped.
pub(crate) fn elements(s: &str) -> Vec<Elem> {
    let mut out = Vec::new();
    let mut unread = s;
    while let Some(rest) = unread.find('<').and_then(|lt| unread.get(lt..)) {
        if let Some(c) = rest.strip_prefix("<!--") {
            match c.split_once("-->") {
                Some((_, after)) => unread = after,
                None => break,
            }
            continue;
        }
        // The start tag through its `>`, and what follows it.
        let Some((start, after)) = crate::archive_read::tag_end(rest)
            .and_then(|gt| rest.split_at_checked(gt.checked_add(1)?))
        else {
            break;
        };
        let Some(tag) = start.strip_prefix('<').and_then(|t| t.strip_suffix('>')) else {
            break;
        };
        if rest.starts_with("<?") || rest.starts_with("</") {
            unread = after;
            continue;
        }
        let (name, attr_text) = tag.split_once(char::is_whitespace).unwrap_or((tag, ""));
        let name = name.trim_end_matches('/');
        if tag.ends_with('/') {
            out.push(Elem {
                name: name.to_string(),
                attrs: ordered_attrs(attr_text),
                text: String::new(),
                raw: start.to_string(),
            });
            unread = after;
            continue;
        }
        let close = format!("</{name}>");
        let Some((body, after)) = after.split_once(&close) else {
            break;
        };
        out.push(Elem {
            name: name.to_string(),
            attrs: ordered_attrs(attr_text),
            text: crate::archive_read::unescape(body.trim()),
            raw: [start, body, &close].concat(),
        });
        unread = after;
    }
    out
}

/// The slot of each texture element of `mat:pbrMR`, in the order the file
/// has them.
const PBR_TEXTURES: [&str; 4] = [
    "mat:metallic_texture",
    "mat:roughness_texture",
    "mat:normal_texture",
    "mat:occlusion_texture",
];

/// The physically based properties of every material that has any
/// (`Features::material_pbr`).
fn pbr_materials(
    top: &Node<'_>,
    zip: &dyn Entries,
    materials: &HashMap<u32, u16>,
    folders: &HashSet<String>,
    f: &mut Features,
    diags: &mut Vec<Diagnostic>,
) {
    let Some(list) = section(top, 0x01F7, &[0x30D4, 0x30D5], diags) else {
        return;
    };
    for r in list.all(0x32C8) {
        let Ok(m) = Node::of(r) else { continue };
        let Some(slot) = entity_id(&m).ok().and_then(|id| materials.get(&id)) else {
            continue;
        };
        let folder = text(m.get(0x32CC));
        let Some(bytes) = zip
            .read(&format!("materials/{folder}/material.xml"))
            .ok()
            .flatten()
        else {
            continue;
        };
        let xml = String::from_utf8_lossy(&bytes);
        let (xml, _) = crate::matdict::split(&xml, zip.budget());
        // The attributes and elements, and the copies of each: an element of
        // four bytes is kept with its name and its text.
        let elements = xml.matches('<').count();
        let charged = (charge_attributes(&xml, zip.budget()))
            .and_then(|()| zip.budget().copy(xml.len().saturating_mul(4)))
            .and_then(|()| zip.budget().reserve_of::<(Elem, [String; 2])>(elements))
            .and_then(|()| zip.budget().reserve_of::<PbrMaterial>(1));
        if charged.is_err() {
            return;
        }
        let p = pbr_of(
            &xml,
            &folder,
            folders,
            zip,
            diags,
            (r.record_at(), r.record_len()),
        );
        // Listed only with a `pbrMR` block, and not for the unused `trans`
        // alone: a material of an older file can hold it. An entry is
        // carried content; whether it makes the material physically based
        // is `PbrMaterial::is_physically_based`.
        let plain = PbrMaterial {
            trans_unused: p.trans_unused,
            ..PbrMaterial::default()
        };
        if xml.contains("<mat:pbrMR") && p != plain {
            if let Some(at) = usize::from(*slot).checked_sub(1) {
                f.material_pbr.push((at, p));
            }
        }
    }
}

/// The text of the start tag `s` is inside of, up to its `>`; all of `s`
/// when it does not end.
fn start_tag(s: &str) -> &str {
    crate::archive_read::tag_end(s)
        .and_then(|end| s.get(..end))
        .unwrap_or(s)
}

/// The physically based properties in a `material.xml`.
fn pbr_of(
    xml: &str,
    folder: &str,
    folders: &HashSet<String>,
    zip: &dyn Entries,
    diags: &mut Vec<Diagnostic>,
    at: (usize, usize),
) -> PbrMaterial {
    let mut p = PbrMaterial::default();
    let bad = |diags: &mut Vec<Diagnostic>, what: &str| {
        skipped(diags, format!("material.xml {what}"), at.0, at.1)
    };
    if let Some((_, tag)) = xml.split_once("<mat:material ") {
        let attrs = ordered_attrs(start_tag(tag));
        let get = |k: &str| attrs.iter().find(|(a, _)| a == k).map(|(_, v)| v.as_str());
        let uint = |k: &str, d: u32, diags: &mut Vec<Diagnostic>| match get(k) {
            None => d,
            Some(v) => v.parse().unwrap_or_else(|_| {
                bad(diags, k);
                d
            }),
        };
        p.workflow = uint("workflow", 0, diags);
        p.promo_state = uint("pbrPromoState", 0, diags);
        if get("useTrans") != Some("1") {
            p.trans_unused = get("trans")
                .and_then(|v| v.parse::<f64>().ok())
                .filter(|t| *t != 1.0);
        }
        p.other_material_attrs = attrs
            .iter()
            // A namespace declaration is no property of the material.
            .filter(|(k, _)| {
                !MATERIAL_ATTRS.contains(&k.as_str()) && k != "xmlns" && !k.starts_with("xmlns:")
            })
            .cloned()
            .collect();
    }
    // The scale a material gives the block: 1 for a solid colour, the
    // applied size of its texture otherwise.
    let own_scale = || {
        let t = xml
            .split_once("<mat:texture ")
            .map(|(_, t)| ordered_attrs(start_tag(t)));
        let num = |t: &[(String, String)], k: &str| {
            t.iter()
                .find(|(a, _)| a == k)
                .and_then(|(_, v)| v.parse::<f64>().ok())
        };
        match t {
            Some(t) => (
                num(&t, "xScale").unwrap_or(1.0),
                num(&t, "yScale").unwrap_or(1.0),
            ),
            None => (1.0, 1.0),
        }
    };
    let Some((_, after)) = xml.split_once("<mat:pbrMR") else {
        return p;
    };
    let Some((head, inner)) = crate::archive_read::tag_end(after)
        .and_then(|gt| after.split_at_checked(gt))
        .and_then(|(head, tail)| Some((head, tail.strip_prefix('>')?)))
    else {
        return p;
    };
    let attrs = ordered_attrs(head);
    let inner = inner
        .split_once("</mat:pbrMR>")
        .map_or(inner, |(inner, _)| inner);
    let scale = |k: &str| {
        attrs
            .iter()
            .find(|(a, _)| a == k)
            .and_then(|(_, v)| v.parse::<f64>().ok())
    };
    let own = own_scale();
    let (x, y) = (
        scale("xScale").unwrap_or(own.0),
        scale("yScale").unwrap_or(own.1),
    );
    if (x, y) != own {
        p.scale = Some([x, y]);
    }
    p.other_pbr_attrs = attrs
        .into_iter()
        .filter(|(k, _)| k != "xScale" && k != "yScale")
        .collect();
    let mut seen: HashSet<String> = HashSet::new();
    for e in elements(inner) {
        let first = seen.insert(e.name.clone());
        let flag = |diags: &mut Vec<Diagnostic>| match e.text.as_str() {
            "0" => false,
            "1" => true,
            _ => {
                bad(diags, &e.name);
                false
            }
        };
        let float = |diags: &mut Vec<Diagnostic>| {
            e.text.parse::<f32>().unwrap_or_else(|_| {
                bad(diags, &e.name);
                1.0
            })
        };
        let uint = |diags: &mut Vec<Diagnostic>, d: u32| {
            e.text.parse::<u32>().unwrap_or_else(|_| {
                bad(diags, &e.name);
                d
            })
        };
        match e.name.as_str() {
            _ if !first => {}
            "mat:enable_metalness" => p.enable_metalness = flag(diags),
            "mat:enable_roughness" => p.enable_roughness = flag(diags),
            "mat:enable_normal" => p.enable_normal = flag(diags),
            "mat:enable_occlusion" => p.enable_occlusion = flag(diags),
            "mat:roughness_texture_invert" => p.roughness_texture_invert = flag(diags),
            "mat:metallicFactor" => p.metallic_factor = float(diags),
            "mat:roughnessFactor" => p.roughness_factor = float(diags),
            "mat:normalScale" => p.normal_scale = float(diags),
            "mat:occlusionStrength" => p.occlusion_strength = float(diags),
            "mat:normalMapStyle" => p.normal_map_style = uint(diags, 1),
            "mat:baseColorFactor" => p.base_color_factor = uint(diags, 0xFFFF_FFFF),
            n if PBR_TEXTURES.contains(&n) => {
                let a = |k: &str| {
                    e.attrs
                        .iter()
                        .find(|(a, _)| a == k)
                        .map(|(_, v)| v.clone())
                        .unwrap_or_default()
                };
                let path = a("path");
                let entry = crate::archive_build_features::slot_entry(&path, folder);
                let own = entry.starts_with(&format!("materials/{folder}/"));
                // Another material's image is shared by its whole name. A
                // path the writer would refuse is reported and the slot
                // left out of the model.
                if !(crate::archive_build_features::inside(&path)
                    && (own || crate::archive_build_features::shared_slot(&entry, folders)))
                {
                    skipped(diags, entry, at.0, at.1);
                    continue;
                }
                let png = zip.read(&entry).ok().flatten();
                // A shared slot is written only with its image.
                let missing = png.as_ref().is_none_or(|b| !own && b.is_empty());
                if missing {
                    skipped(diags, entry, at.0, at.1);
                    if !own {
                        continue;
                    }
                }
                let tex = PbrTexture {
                    id: a("id").parse().unwrap_or(0),
                    path,
                    file_name: a("file_name"),
                    png: png.unwrap_or_default(),
                    other_attrs: e
                        .attrs
                        .iter()
                        .filter(|(k, _)| !["id", "path", "file_name"].contains(&k.as_str()))
                        .cloned()
                        .collect(),
                };
                match n {
                    "mat:metallic_texture" => p.metallic = Some(tex),
                    "mat:roughness_texture" => p.roughness = Some(tex),
                    "mat:normal_texture" => p.normal = Some(tex),
                    _ => p.occlusion = Some(tex),
                }
            }
            _ => p.other_elements.push(e.raw),
        }
    }
    p
}

// ------------------------------------------------------------- environments

/// The environment section (`0x0210`): a collection (`0x7918`) of the
/// list (`0x7919`) of environments (`0x7b0c`) and the current
/// environment's id (`0x791a`).
const ENV_SECTION: u16 = 0x0210;
const ENV_COLLECTION: u16 = 0x7918;
const ENV_LIST: u16 = 0x7919;
const ENV_CURRENT: u16 = 0x791A;
const ENV_ITEM: u16 = 0x7B0C;
const ENV_NAME: u16 = 0x7B0D;
const ENV_THUMBNAIL: u16 = 0x7B0E;

/// A page's environment id and the two flag bytes of `0x715b`.
const SCENE_ENV_ID: u16 = 0x715A;
const SCENE_ENV_FLAGS: u16 = 0x715B;
const SCENE_FLAG_A: u16 = 0x7B0F;
const SCENE_FLAG_B: u16 = 0x7B10;
/// The scene's saved-properties word (`0x7149`) and its environment bit.
const SCENE_SAVED: u16 = 0x7149;
const SCENE_SAVED_ENVIRONMENT: u32 = 0x200;

/// The attributes of `env:environment` that fields of the model hold.
pub(crate) const ENVIRONMENT_ATTRS: [&str; 11] = [
    "name",
    "description",
    "ibl_enabled",
    "rotation_angle",
    "skybox_enabled",
    "skybox_gain",
    "reflection_gain",
    "shadow_light_enabled",
    "shadow_light_positionX",
    "shadow_light_positionY",
    "ibl_filename",
];

/// The archive entry of an environment's settings, by its folder.
pub(crate) fn environment_entry(folder: &str) -> String {
    format!("environments/{folder}/environment.xml")
}

/// The archive entry an environment's `ibl_image` path names: the path
/// itself where it is a whole entry name under `environments/`, else the
/// path relative to the environment's folder, with or without a leading
/// `./`. The reader and the writer both go by this.
pub(crate) fn environment_image_entry(path: &str, folder: &str) -> String {
    if path.starts_with("environments/") {
        path.to_string()
    } else {
        format!("environments/{folder}/{}", path.trim_start_matches("./"))
    }
}

/// The environments and the current one; returns each environment's id as
/// an index into `Features::environments`.
fn environments(
    top: &Node<'_>,
    zip: &dyn Entries,
    f: &mut Features,
    diags: &mut Vec<Diagnostic>,
) -> HashMap<u32, usize> {
    let mut index = HashMap::new();
    let before = diags.len();
    let coll = section(top, ENV_SECTION, &[ENV_COLLECTION], diags);
    if diags.len() > before {
        zip.leave_out("environments/");
    }
    let Some(coll) = coll else {
        return index;
    };
    report_unknown(
        &coll,
        &[ENTITY, ENV_LIST, ENV_CURRENT],
        "environments",
        diags,
    );
    let before = diags.len();
    let list = pool(&coll, ENV_LIST, diags);
    if diags.len() > before {
        zip.leave_out("environments/");
    }
    if let Some(list) = list {
        report_unknown(&list, &[ENV_ITEM], "environment list", diags);
        let mut names = NameIndex::default();
        for r in list.all(ENV_ITEM) {
            match environment(r, zip, &mut names, diags) {
                Ok((id, e)) => {
                    index.insert(id, f.environments.len());
                    f.environments.push(e);
                }
                Err(_) => {
                    zip.leave_out("environments/");
                    skipped(diags, "environment", r.record_at(), r.record_len())
                }
            }
        }
    }
    if let Some(cur) = coll.get(ENV_CURRENT) {
        match uint(Some(cur)).and_then(|id| index.get(&id)) {
            Some(i) => f.current_environment = Some(*i),
            None => skipped(
                diags,
                "current environment",
                cur.record_at(),
                cur.record_len(),
            ),
        }
    }
    index
}

fn environment(
    r: Rec<'_>,
    zip: &dyn Entries,
    names: &mut NameIndex,
    diags: &mut Vec<Diagnostic>,
) -> Result<(u32, Environment), crate::model::Error> {
    let n = Node::of(r)?;
    n.budget.reserve_of::<Environment>(1)?;
    report_unknown(&n, &[ENTITY, ENV_NAME, ENV_THUMBNAIL], "environment", diags);
    let id = entity_id(&n)?;
    let name = text(n.get(ENV_NAME));
    let mut e = Environment {
        name: name.clone(),
        ..Environment::default()
    };
    // The folder is the one the preview sits in; without a preview, the
    // name, then the one definition that carries the name.
    let mut preview = None;
    if let Some(t) = n.node(ENV_THUMBNAIL)? {
        report_unknown(&t, &[HATCH_THUMBNAIL_PATH], "environment thumbnail", diags);
        let path = text(t.get(HATCH_THUMBNAIL_PATH));
        if !path.is_empty() {
            e.thumbnail = zip.read(&path).ok().flatten();
            if e.thumbnail.is_none() {
                skipped(
                    diags,
                    path.clone(),
                    t.at.saturating_sub(6),
                    t.len.saturating_add(6),
                );
            }
            preview = path
                .strip_prefix("environments/")
                .and_then(|p| p.strip_suffix("/thumbnail.jpg"))
                .map(str::to_string);
        }
    }
    let sanitized = crate::archive_build::entry_name(&name, &mut HashSet::new());
    // A folder holds the environment only if its XML names it: two names
    // can give one folder name.
    let names_it = |bytes: &[u8]| {
        let xml = String::from_utf8_lossy(bytes);
        charge_attributes(&xml, zip.budget()).is_ok()
            && environment_name_in(&xml).as_deref() == Some(name.as_str())
    };
    let found = [preview, Some(name.clone()), Some(sanitized)]
        .into_iter()
        .flatten()
        .find_map(|f| {
            let bytes = zip.peek(&environment_entry(&f)).ok().flatten()?;
            names_it(&bytes).then_some((f, bytes))
        })
        .or_else(|| {
            let folder = names.folder_of(
                zip,
                "environments/",
                "/environment.xml",
                environment_name_in,
                &name,
            )?;
            let bytes = zip.read(&environment_entry(&folder)).ok().flatten()?;
            Some((folder, bytes))
        });
    let Some((folder, bytes)) = found else {
        skipped(
            diags,
            environment_entry(&name),
            r.record_at(),
            r.record_len(),
        );
        return Ok((id, e));
    };
    // The candidates were only looked at; this one the environment names.
    let _ = zip.read(&environment_entry(&folder));
    let xml = String::from_utf8_lossy(&bytes);
    charge_attributes(&xml, zip.budget())?;
    zip.budget().copy(xml.len().saturating_mul(2))?;
    let bad = |diags: &mut Vec<Diagnostic>, what: &str| {
        skipped(
            diags,
            format!("environment.xml {what}"),
            r.record_at(),
            r.record_len(),
        )
    };
    let Some((_, tag)) = xml.split_once("<env:environment ") else {
        bad(diags, "without an environment");
        return Ok((id, e));
    };
    for (k, v) in ordered_attrs(start_tag(tag)) {
        let flag = |diags: &mut Vec<Diagnostic>| match v.as_str() {
            "0" => false,
            "1" => true,
            _ => {
                bad(diags, &k);
                false
            }
        };
        let float = |diags: &mut Vec<Diagnostic>| {
            v.parse::<f32>().unwrap_or_else(|_| {
                bad(diags, &k);
                0.0
            })
        };
        match k.as_str() {
            "name" => e.name = v.clone(),
            "description" => e.description = v.clone(),
            "ibl_enabled" => e.ibl_enabled = flag(diags),
            "rotation_angle" => e.rotation_angle = float(diags),
            "skybox_enabled" => e.skybox_enabled = flag(diags),
            "skybox_gain" => e.skybox_gain = float(diags),
            "reflection_gain" => e.reflection_gain = float(diags),
            "shadow_light_enabled" => e.shadow_light_enabled = flag(diags),
            "shadow_light_positionX" => e.shadow_light_position[0] = float(diags),
            "shadow_light_positionY" => e.shadow_light_position[1] = float(diags),
            "ibl_filename" => e.ibl_filename = v.clone(),
            _ => e.other_attrs.push((k.clone(), v.clone())),
        }
    }
    if let Some(a) = crate::archive_read::xml_attrs(&xml, "<ibl_image ") {
        e.image = EnvironmentImage {
            id: a.get("id").and_then(|v| v.parse().ok()).unwrap_or(1),
            path: a.get("path").cloned().unwrap_or_default(),
            file_name: a.get("file_name").cloned().unwrap_or_default(),
        };
        // Relative to the folder, with or without a leading `./`, unless it
        // is a whole entry name.
        // An empty path names no image.
        // An image in another folder is not this environment's: the writer
        // refuses it, so it is reported and not read.
        if !e.image.path.is_empty() {
            let entry = environment_image_entry(&e.image.path, &folder);
            if !(crate::archive_build_features::inside(&e.image.path)
                && entry.starts_with(&format!("environments/{folder}/")))
            {
                // Not written, so the image is left out of the environment.
                skipped(diags, entry, r.record_at(), r.record_len());
                e.image = EnvironmentImage::default();
            } else {
                match zip.read(&entry).ok().flatten() {
                    Some(b) => e.hdr = b,
                    None => skipped(diags, entry, r.record_at(), r.record_len()),
                }
            }
        }
    }
    Ok((id, e))
}

/// The pages' environment settings, for the pages that differ from the
/// default [`PageEnvironment`].
fn page_environments(
    top: &Node<'_>,
    env_index: &HashMap<u32, usize>,
    f: &mut Features,
    diags: &mut Vec<Diagnostic>,
) {
    // Before the environment section (2025), bit 0x200 of the
    // saved-properties word has no environment meaning and no page holds
    // `0x715b`; the mask is kept on the scene as read.
    if top.get(ENV_SECTION).is_none() {
        return;
    }
    let Some(list) = section(top, 0x0207, &[0x6D60, 0x6D61], diags) else {
        return;
    };
    for (k, r) in list.all(0x7148).enumerate() {
        let Ok(pg) = Node::of(r) else { continue };
        let saved = uint(pg.get(SCENE_SAVED)).unwrap_or(0) & SCENE_SAVED_ENVIRONMENT != 0;
        let mut pe = PageEnvironment {
            saved,
            ..PageEnvironment::default()
        };
        if let Some(id) = pg.get(SCENE_ENV_ID) {
            match uint(Some(id)).and_then(|i| env_index.get(&i)) {
                Some(i) => pe.environment = Some(*i),
                None => skipped(diags, "page environment", id.record_at(), id.record_len()),
            }
        }
        let flag = |r: Option<Rec<'_>>| r.is_some_and(|r| r.data.first().is_some_and(|b| *b != 0));
        match pg.node(SCENE_ENV_FLAGS) {
            Ok(Some(fl)) => {
                pe.flag_a = flag(fl.get(SCENE_FLAG_A));
                pe.flag_b = flag(fl.get(SCENE_FLAG_B));
            }
            Ok(None) => {}
            Err(_) => skipped(
                diags,
                "page environment flags",
                r.record_at(),
                r.record_len(),
            ),
        }
        // A record out of step with the saved bit has no place in the
        // model.
        if saved != pg.get(SCENE_ENV_FLAGS).is_some() {
            skipped(
                diags,
                "page environment flags out of step with the saved properties",
                r.record_at(),
                r.record_len(),
            );
        }
        if pe != PageEnvironment::default() {
            f.scene_environment.push((k, pe));
        }
    }
}

// ------------------------------------------------------- pages, procedures

/// The pre-order list of the layer folders' ids: each folder before its
/// subfolders, the folders [`layer_features`] keeps and no others.
fn folder_ids(n: &Node<'_>, depth: usize, out: &mut Vec<Option<u32>>) {
    let Some(Ok(sub)) = n.get(FOLDER_FOLDERS).map(Node::of) else {
        return;
    };
    for r in sub.all(FOLDER) {
        if depth >= FOLDER_DEPTH {
            continue;
        }
        let Ok(fnode) = Node::of(r) else { continue };
        out.push(entity_id(&fnode).ok());
        folder_ids(&fnode, depth.saturating_add(1), out);
    }
}

fn f64_of(r: Option<Rec<'_>>) -> Option<f64> {
    let b = r?.data;
    <[u8; 8]>::try_from(b).ok().map(f64::from_le_bytes)
}

/// The scene records' layer folders, display names and times.
fn page_extras(top: &Node<'_>, f: &mut Features, diags: &mut Vec<Diagnostic>) {
    let Some(list) = section(top, 0x0207, &[0x6D60, 0x6D61], diags) else {
        return;
    };
    let mut folders = Vec::new();
    if let Some(root) = section(
        top,
        LAYER_SECTION,
        &[LAYER_LIST_WRAPPER, LAYER_FOLDERS],
        diags,
    )
    .and_then(|w| w.node(FOLDER).ok().flatten())
    {
        folder_ids(&root, 0, &mut folders);
    }
    // The first folder with each id, looked up once for every page.
    let mut folder_at: HashMap<u32, usize> = HashMap::new();
    for (i, id) in folders.iter().enumerate() {
        if let Some(id) = id {
            folder_at.entry(*id).or_insert(i);
        }
    }
    for (k, r) in list.all(0x7148).enumerate() {
        let Ok(pg) = Node::of(r) else { continue };
        let mut extra = PageExtras::default();
        if let Some(rec) = pg.get(0x7159) {
            let (hidden, cut) = ids_checked(Some(rec));
            if cut {
                skipped(
                    diags,
                    "page layer folder list",
                    rec.record_at(),
                    rec.record_len(),
                );
            }
            for id in hidden {
                match folder_at.get(&id) {
                    Some(&i) => extra.hidden_layer_folders.push(i),
                    None if rec.budget.reserve(SKIPPED).is_err() => break,
                    None => skipped(
                        diags,
                        "page layer folder",
                        rec.record_at(),
                        rec.record_len(),
                    ),
                }
            }
        }
        let name = pg
            .node(0x6F54)
            .ok()
            .flatten()
            .map(|b| text(b.get(0x6F55)))
            .unwrap_or_default();
        let shown = pg.get(0x7153).map(|r| text(Some(r)));
        let in_animation = uint(pg.get(0x7152)).unwrap_or(1) != 0;
        let derived = if in_animation {
            name
        } else {
            format!("({name})")
        };
        // An empty name (web saves of 22 and 23) is not an override.
        extra.display_name = shown.filter(|s| !s.is_empty() && *s != derived);
        let own = |tag: u16| f64_of(pg.get(tag)).filter(|v| *v != -1.0);
        extra.transition_s = own(0x7154);
        extra.delay_s = own(0x7155);
        if extra != PageExtras::default() {
            f.scene_pages.push((k, extra));
        }
    }
}

/// The procedure records of the definitions, the placements of their
/// results, and the registry.
fn procedures(
    top: &Node<'_>,
    results: Vec<(usize, Vec<PlacedInstance>)>,
    links: &[(u32, usize)],
    bare: &mut HashSet<usize>,
    f: &mut Features,
    diags: &mut Vec<Diagnostic>,
) {
    // One for a definition at most, in the order of the definitions.
    let mut results: BTreeMap<usize, Vec<PlacedInstance>> = results.into_iter().collect();
    let index_of = |id: u32| {
        links
            .binary_search_by_key(&id, |l| l.0)
            .ok()
            .and_then(|i| links.get(i))
            .map(|l| l.1)
    };
    if let Some(sec) = pool(top, 0x01F9, diags) {
        for lrec in sec.all(0x1770) {
            let Some(list) = pool(&Node::of_lenient(lrec).0, 0x1771, diags) else {
                continue;
            };
            for drec in list.all(0x157C) {
                let (d, _) = Node::of_lenient(drec);
                let Some(rec) = d.get(PROCEDURE) else {
                    continue;
                };
                let Some(def) = d
                    .get(0x1388)
                    .and_then(|e| Node::of_lenient(e).0.into())
                    .and_then(|e| crate::archive_read::container_id(&e))
                    .and_then(index_of)
                else {
                    continue;
                };
                let parameters = Node::of_lenient(rec)
                    .0
                    .node(PROCEDURE_RECORD)
                    .ok()
                    .flatten()
                    .map(|r| r.get(PROCEDURE_PARAMETERS).is_some());
                if parameters == Some(false) {
                    bare.insert(def);
                }
                match procedure(rec, def, &mut results, links, diags) {
                    Some(p) => f.procedures.push(p),
                    None => skipped(diags, "procedure", rec.record_at(), rec.record_len()),
                }
            }
        }
    }
    // A wrapper in a definition that names no procedure has no place in
    // the model.
    for (_, r) in results {
        if !r.is_empty() {
            skipped(diags, "procedure result without a procedure", 0, 0);
        }
    }
    if let Some(reg) = pool(top, REGISTRY, diags) {
        report_unknown(&reg, &[REGISTRY_ITEM], "procedure registry", diags);
        for item in reg.all(REGISTRY_ITEM) {
            let Ok(n) = Node::of(item) else {
                skipped(diags, "procedure kind", item.record_at(), item.record_len());
                continue;
            };
            report_unknown(
                &n,
                &[REGISTRY_NAME, REGISTRY_DESCRIPTION],
                "procedure kind",
                diags,
            );
            // The empty item every file holds names nothing.
            if n.kids.is_empty() {
                continue;
            }
            f.procedure_kinds.push(ProcedureKind {
                name: text(n.get(REGISTRY_NAME)),
                description: text(n.get(REGISTRY_DESCRIPTION)),
            });
        }
    }
}

fn procedure(
    rec: Rec<'_>,
    definition: usize,
    results: &mut BTreeMap<usize, Vec<PlacedInstance>>,
    links: &[(u32, usize)],
    diags: &mut Vec<Diagnostic>,
) -> Option<Procedure> {
    let n = Node::of(rec).ok()?;
    report_unknown(&n, &[PROCEDURE_RECORD], "procedure", diags);
    let r = n.get(PROCEDURE_RECORD)?;
    let r = Node::of(r).ok()?;
    report_unknown(
        &r,
        &[
            PROCEDURE_NAME,
            PROCEDURE_VERSION,
            PROCEDURE_FLAGS,
            PROCEDURE_PARAMETERS,
        ],
        "procedure",
        diags,
    );
    let placed = results.remove(&definition).unwrap_or_default();
    r.budget.reserve_of::<Procedure>(1).ok()?;
    r.budget.reserve_of::<ProcedureResult>(placed.len()).ok()?;
    let mut out = Vec::new();
    for p in placed {
        let Some(&(_, placed_definition)) = links
            .binary_search_by_key(&p.defref, |l| l.0)
            .ok()
            .and_then(|i| links.get(i))
        else {
            skipped(diags, "procedure result definition", 0, 0);
            continue;
        };
        out.push(ProcedureResult {
            pid: p.pid,
            definition: placed_definition,
            transform: p.transform,
            is_group: p.is_group,
            material: p.material,
            layer: p.layer,
            hidden: p.hidden,
            casts_shadows: p.casts_shadows,
            receives_shadows: p.receives_shadows,
            locked: p.locked,
            guid: p.guid,
        });
    }
    Some(Procedure {
        definition,
        name: text(r.get(PROCEDURE_NAME)),
        version: uint(r.get(PROCEDURE_VERSION)).unwrap_or(0),
        flags: uint(r.get(PROCEDURE_FLAGS)).unwrap_or(0),
        parameters: text(r.get(PROCEDURE_PARAMETERS)),
        results: out,
    })
}

/// A definition's procedure (`0x1588 > 0x7ec2`).
const PROCEDURE: u16 = 0x1588;
const PROCEDURE_RECORD: u16 = 0x7EC2;
const PROCEDURE_NAME: u16 = 0x7EC3;
const PROCEDURE_VERSION: u16 = 0x7EC4;
const PROCEDURE_FLAGS: u16 = 0x7EC5;
const PROCEDURE_PARAMETERS: u16 = 0x7EC6;
/// The registry of procedure kinds (`0x0215`).
const REGISTRY: u16 = 0x0215;
const REGISTRY_ITEM: u16 = 0x7D82;
const REGISTRY_NAME: u16 = 0x7D83;
const REGISTRY_DESCRIPTION: u16 = 0x7D84;

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_close_tag_inside_an_attribute_value_is_not_the_close_tag() {
        let e = elements(r#"<a b="</a>">x</a><c/>"#);
        let names: Vec<&str> = e.iter().map(|e| e.name.as_str()).collect();
        assert_eq!(names, ["a", "c"]);
        assert_eq!(e[0].text, "x");
        assert_eq!(e[0].attrs, [("b".to_string(), "</a>".to_string())]);
    }

    #[test]
    fn a_gt_inside_an_attribute_value_does_not_end_the_tag() {
        let e =
            elements(r#"<m:t id="1" path="a>b" file_name="x"/><m:on>1</m:on><m:q a='>'>2</m:q>"#);
        let names: Vec<&str> = e.iter().map(|e| e.name.as_str()).collect();
        assert_eq!(names, ["m:t", "m:on", "m:q"]);
        assert_eq!(e[0].attrs[1], ("path".to_string(), "a>b".to_string()));
        assert_eq!(e[1].text, "1");
        assert_eq!(e[2].text, "2");
    }

    #[test]
    fn hostile_fragments_never_panic() {
        let cases = [
            "<",
            "<a",
            "<a b=\"",
            "<a b=\"</a>",
            "<a>",
            "</a>x</a>",
            "<a b=\"</a>\">",
            "<a>\u{e9}</a",
            "<!--",
            "<!-- x --",
            "<?x",
            "<a b='>",
            "<a/",
            "<a b=\"x\"</a>",
            "<\u{e9}>\u{e9}</\u{e9}>",
            "<a><a></a>",
        ];
        for c in cases {
            let _ = elements(c);
            let _ = ordered_attrs(c);
            let _ = crate::archive_read::xml_attrs(c, "<a");
            let _ = crate::archive_read::tag_end(c);
        }
        // Every prefix of a document that mixes the hazards.
        let doc = r#"<x a="</x>" b='>'><y c="1>2"/>t</y></x>"#;
        for i in (0..=doc.len()).filter(|i| doc.is_char_boundary(*i)) {
            let _ = elements(&doc[..i]);
            let _ = elements(&doc[i..]);
        }
    }

    struct Counting {
        entries: Vec<(String, String)>,
        reads: std::cell::Cell<usize>,
    }

    impl Entries for Counting {
        fn budget(&self) -> &crate::budget::Budget {
            crate::budget::unlimited()
        }
        fn read(&self, name: &str) -> Result<Option<Vec<u8>>, crate::Error> {
            self.reads.set(self.reads.get() + 1);
            Ok(self
                .entries
                .iter()
                .find(|(n, _)| n == name)
                .map(|(_, b)| b.clone().into_bytes()))
        }
        fn list(&self) -> Vec<(String, usize)> {
            self.entries
                .iter()
                .map(|(n, b)| (n.clone(), b.len()))
                .collect()
        }
    }

    #[test]
    fn the_name_fallback_reads_each_definition_once() {
        let n = 200;
        let zip = Counting {
            entries: (0..n)
                .map(|i| {
                    (
                        format!("hatchpatterns/f{i}/hatchpattern.xml"),
                        format!("<hp:hatchpattern name=\"p{i}\"/>"),
                    )
                })
                .collect(),
            reads: Default::default(),
        };
        let mut idx = NameIndex::default();
        for i in 0..n {
            let folder = idx.folder_of(
                &zip,
                "hatchpatterns/",
                "/hatchpattern.xml",
                pattern_name_in,
                &format!("p{i}"),
            );
            assert_eq!(folder, Some(format!("f{i}")));
        }
        assert_eq!(
            idx.folder_of(
                &zip,
                "hatchpatterns/",
                "/hatchpattern.xml",
                pattern_name_in,
                "none"
            ),
            None
        );
        assert_eq!(zip.reads.get(), n);
    }
}

//! The 2017 settings records (SKP_FORMAT §10.6–§10.10) decoded into the
//! typed structs of [`crate::settings`]. These are signature scans over
//! the archive bytes, like the extractors in [`crate::extract`]; the
//! text, dimension and font entities come from the continuous walk's map
//! when the caller has one.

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

use crate::budget::Budget;
use crate::carchive::{Child, Slot};
use crate::entity::Entity;
use crate::extract::{
    camera_at, f64le, le_bytes, mfc_str_at, mfc_str_end_at, u16le, u32le, viewpage_tag_before,
};
use crate::model::Error;
use crate::release::ClassVersions;
use crate::settings::*;
use crate::twin::Twin;
use crate::{Release, INCH};
use std::collections::{HashMap, HashSet};

/// Everything this module decodes.
#[derive(Default)]
pub(crate) struct Settings17 {
    pub camera: Option<Camera>,
    pub rendering: Option<RenderingOptions>,
    pub shadows: Option<ShadowInfo>,
    pub scenes: Vec<Scene>,
    pub selected_scene: Option<usize>,
    pub styles: Vec<Style>,
    pub active_style: Option<usize>,
    pub watermarks: Vec<Watermark>,
    pub fonts: Vec<Font>,
    pub texts: Vec<Text>,
    pub dimensions: Vec<Dimension>,
    pub radial_dimensions: Vec<RadialDimension>,
    pub axes: Option<Axes>,
    pub text_defaults: Option<TextDefaults>,
    pub dimension_defaults: Option<DimensionDefaults>,
    pub anti_aliased_textures: Option<bool>,
    pub style_modified: bool,
    /// Of each scene without a thumbnail whose release stores one: its
    /// index in `scenes` and its first thumbnail byte (§10.10).
    pub(crate) scene_flags: Vec<(usize, u8)>,
    /// Map slot → index into `fonts`, for resolving font references.
    pub(crate) font_index: std::collections::HashMap<usize, usize>,
    /// The grammar's: each saved style's record items, by its place in
    /// `styles`.
    pub(crate) style_items: Vec<Vec<crate::stream_file::StyleItem>>,
    /// The grammar's: the slot of each of `styles`.
    pub(crate) listed_styles: Vec<u32>,
    /// The grammar's: the slot of the record of each watermark, by the style
    /// that lists it, `None` for the current settings, and its place there.
    pub(crate) watermark_slots: Vec<((Option<usize>, usize), u32)>,
    /// The grammar's: the current style's record.
    pub(crate) current_style: Option<CurrentStyle17>,
    /// What the reader left out for the file's release (§14.4).
    pub(crate) diagnostics: Vec<crate::Diagnostic>,
}

/// The release whose layouts the file is read by: the one it names, and
/// release 2020 for a label past the stream releases. A header naming none
/// reads as release 2017.
fn stream_release(d: &[u8]) -> Release {
    crate::header::parse_header(d)
        .and_then(|h| crate::Release::of_version(&h.version))
        .map_or(crate::Release::R2017, |r| match r.container() {
            crate::Container::Stream => r,
            _ => crate::Release::R2020,
        })
}

/// The class versions the file's inventory states (§3.3); none where it
/// cannot be read.
fn inventory(d: &[u8], budget: &Budget) -> ClassVersions {
    let mut entries: Vec<(String, u32)> = Vec::new();
    let found = budget
        .charge(d.len())
        .ok()
        .and_then(|()| d.windows(11).position(|w| w == b"CVersionMap"));
    if let Some(i) = found {
        let mut at = i.saturating_add(11);
        while budget.charge(1).is_ok() {
            let Some(name) = mfc_str_at(d, at, budget) else {
                break;
            };
            let Some(end) = mfc_str_end_at(d, at) else {
                break;
            };
            let Some(schema) = u32le(d, end) else {
                break;
            };
            if name == "End-Of-Version-Map" || budget.reserve_of::<(String, u32)>(1).is_err() {
                break;
            }
            entries.push((name, schema));
            at = end.saturating_add(4);
        }
    }
    ClassVersions::of_entries(entries.iter().map(|(n, s)| (n.as_str(), *s)))
}

/// The release whose display-settings block a file of `release` holds: its
/// own, or release 6's for the early build of release 7, which the file's
/// inventory names (§14).
fn display_release(d: &[u8], release: Release, budget: &Budget) -> Release {
    if release == Release::R7 && release.early_build_in(inventory(d, budget)) {
        Release::R6
    } else {
        release
    }
}

/// What an entity preamble holds in a file of one release (§5.1, §14): the
/// attribute-container pointer from release 4, then the persistent id from
/// 2017.
#[derive(Clone, Copy)]
struct Preamble<'a> {
    /// The continuous walk's map, which names the class of an index.
    map: Option<&'a [Slot]>,
    attrs: bool,
    pids: bool,
    /// Whether a dictionary ends with a u32 (§10.5).
    tail: bool,
}

/// The most attribute containers and value arrays inside one another a
/// preamble is read through.
const PREAMBLE_DEPTH: u32 = 16;

impl<'a> Preamble<'a> {
    fn of(release: Release, map: Option<&'a [Slot]>) -> Preamble<'a> {
        Preamble {
            map,
            attrs: release.has_attributes(),
            pids: release.has_pids(),
            tail: release.attribute_has_tail(),
        }
    }

    /// The length of a preamble with no attributes and an empty
    /// persistent id.
    fn len(self) -> usize {
        usize::from(self.attrs)
            .saturating_mul(2)
            .saturating_add(usize::from(self.pids))
    }

    /// Where the preamble at `at` ends, its attribute container with it, or
    /// `None` where the bytes are not one.
    fn end(self, d: &[u8], at: usize, budget: &Budget) -> Option<usize> {
        self.end_within(d, at, PREAMBLE_DEPTH, budget)
    }

    fn end_within(self, d: &[u8], at: usize, depth: u32, budget: &Budget) -> Option<usize> {
        let mut at = at;
        if self.attrs {
            at = if u16le(d, at)? == 0 {
                at.saturating_add(2)
            } else {
                self.attributes_end(d, at, depth.checked_sub(1)?, budget)?
            };
        }
        if self.pids {
            let mask = *d.get(at)?;
            if mask > 0x0f {
                return None;
            }
            at = at
                .saturating_add(1)
                .saturating_add(mask.count_ones() as usize);
        }
        Some(at)
    }

    /// Where the pointer to an attribute container at `at` ends (§10.5): a
    /// reference, or the container in place, its dictionaries ended by a
    /// null.
    fn attributes_end(self, d: &[u8], at: usize, depth: u32, budget: &Budget) -> Option<usize> {
        let (new, body) = object_ref(d, at)?;
        if !new {
            return Some(body);
        }
        // A new object here is a container, or the bytes are no preamble.
        let known = self.is_container(d, at);
        if known == Some(false) {
            return None;
        }
        // Where nothing names the class, the object has to hold what a
        // container does: no attributes of its own, and a dictionary.
        if known.is_none()
            && (u16le(d, body)? != 0
                || u16le(d, self.end_within(d, body, depth, budget)?)? & 0x8000 == 0)
        {
            return None;
        }
        let mut at = self.end_within(d, body, depth, budget)?;
        loop {
            budget.charge(1).ok()?;
            if u16le(d, at)? == 0 {
                return Some(at.saturating_add(2));
            }
            let (new, body) = object_ref(d, at)?;
            at = if new {
                self.dictionary_end(d, body, depth, budget)?
            } else {
                body
            };
        }
    }

    /// Whether the tag of a new object at `at` is the attribute container's
    /// class record, or the index the walk gave that class. `None` where
    /// the walk gives the index no class.
    fn is_container(self, d: &[u8], at: usize) -> Option<bool> {
        const CLASS: &str = "CAttributeContainer";
        let index = match u16le(d, at) {
            Some(0xFFFF) => {
                return Some(
                    u16le(d, at.saturating_add(4)).is_some_and(|n| usize::from(n) == CLASS.len())
                        && span(d, at.saturating_add(6), CLASS.len()) == Some(CLASS.as_bytes()),
                );
            }
            Some(0x7FFF) => u32le(d, at.saturating_add(2)).map(|v| (v & 0x7FFF_FFFF) as usize),
            tag => tag.map(|t| usize::from(t & 0x7FFF)),
        };
        match index.and_then(|k| self.map?.get(k)) {
            None | Some(Slot::Pad) => None,
            Some(Slot::Class(name)) => Some(name == CLASS),
            Some(_) => Some(false),
        }
    }

    /// Where the dictionary at `at` ends: its preamble, a u32, its name, the
    /// keys and values up to an empty key, then from release 7 a u32.
    fn dictionary_end(self, d: &[u8], at: usize, depth: u32, budget: &Budget) -> Option<usize> {
        let at = self.end_within(d, at, depth, budget)?;
        let mut at = mfc_str_end_at(d, at.saturating_add(4))?;
        loop {
            budget.charge(1).ok()?;
            let (len, _) = crate::carchive::mfc_strlen(d, at)?;
            at = mfc_str_end_at(d, at)?;
            if len == 0 {
                break;
            }
            at = value_end(d, at, depth, budget)?;
        }
        Some(at.saturating_add(if self.tail { 4 } else { 0 }))
    }
}

/// Where the attribute value at `at`, its type byte first, ends (§10.5).
fn value_end(d: &[u8], at: usize, depth: u32, budget: &Budget) -> Option<usize> {
    let body = at.saturating_add(1);
    let size = match *d.get(at)? {
        0x00 => 0,
        0x07 => 1,
        0x04 | 0x05 | 0x09 => 4,
        0x06 | 0x0C => 8,
        0x11 | 0x12 => 24,
        0x14 => 104,
        0x0A => return mfc_str_end_at(d, body),
        0x0B => {
            let depth = depth.checked_sub(1)?;
            let n = u32le(d, body)?;
            let mut at = body.saturating_add(4);
            for _ in 0..n {
                budget.charge(1).ok()?;
                at = value_end(d, at, depth, budget)?;
            }
            return Some(at);
        }
        _ => return None,
    };
    Some(body.saturating_add(size))
}

/// The display settings whose block, of the display release `release`,
/// starts at `at`, whether they show shadows, and the block's end; read as
/// the grammar reads the block.
fn rendering_at(
    d: &[u8],
    at: usize,
    release: Release,
    budget: &Budget,
) -> Option<(RenderingOptions, bool, usize)> {
    let held = span(d, at, release.rendering_len())?;
    budget.charge(RO_FIELDS.len()).ok()?;
    let (ro, shown) = crate::stream_read::rendering(held, release)?;
    Some((ro, shown, at.saturating_add(held.len())))
}

/// The `n` bytes of `d` at `off`, or `None` when fewer than `n` remain.
fn span(d: &[u8], off: usize, n: usize) -> Option<&[u8]> {
    d.get(off..)?.get(..n)
}

/// The current style's record (§10.8) as the grammar read it.
pub(crate) struct CurrentStyle17 {
    pub(crate) name: String,
    /// In hex, as [`crate::Style::guid`] is.
    pub(crate) guid: String,
    /// Its items as stored.
    pub(crate) held: Vec<crate::stream_file::StyleItem>,
    /// The display settings with the fields its items set.
    pub(crate) settings: RenderingOptions,
    /// Its items the settings do not name.
    pub(crate) items: Vec<crate::StyleItem>,
    pub(crate) strokes: Option<Strokes>,
}

/// Read the settings, charged to `budget`: the length of the file for each
/// scan over it, and what a record found holds. A record may lie over
/// another in a damaged file, so each pays for itself. Where the budget is
/// spent the scans end with what they have.
pub(crate) fn read(
    d: &[u8],
    map: Option<&[Slot]>,
    layer_slots: &[usize],
    budget: &Budget,
) -> Settings17 {
    let mut s = Settings17::default();
    // A flag of the display settings: unknown where they are unread.
    let mut displayed = None;
    let release = stream_release(d);
    let display = display_release(d, release, budget);
    let preamble = Preamble::of(release, map);
    let (camera, block) = document_view(d, release, preamble, budget);
    s.camera = camera;
    if let Some((ro, shown, _)) = block.and_then(|at| rendering_at(d, at, display, budget)) {
        displayed = Some(shown);
        s.rendering = Some(ro);
    }
    if s.camera.is_none() {
        s.diagnostics.push(unread("document camera", 0, 0));
    }
    if s.rendering.is_none() {
        let len = block.map_or(0, |_| display.rendering_len());
        s.diagnostics
            .push(unread("display settings", block.unwrap_or(0), len));
    }
    let style_recs = style_records(d, release, budget);
    let bodies = watermark_bodies(d, release, budget);
    let current = current_style(d, release, s.rendering.as_ref(), budget);
    let unread_style = first_unread_style(d, &style_recs, budget);
    // The current settings' record, where it is one that was read, and the
    // saved styles' records.
    let last = style_recs.split_last();
    let (current_rec, saved) = match (last, &current) {
        (Some((last, saved)), Current::Style(r)) if r.end == last.end => (Some(last), saved),
        // The current one is after the last that was read.
        (Some((last, _)), _) if unread_style.is_some_and(|at| at >= last.end) => {
            (None, style_recs.as_slice())
        }
        // The last may be the current one or a saved style: it is neither.
        (Some((_, saved)), _) => (None, saved),
        (None, _) => (None, style_recs.as_slice()),
    };
    let unread_style = unread_style.or(match (last, current_rec) {
        (Some((last, _)), None) => Some(last.at),
        _ => None,
    });
    // Also for the active style and the current view's watermarks, which
    // only the current settings' record gives.
    if let Some(at) = unread_style {
        s.diagnostics.push(unread("styles", at, 0));
    }
    let (styles, active, watermarks) = match current_rec {
        Some(_) => styles_of(&style_recs, &bodies, budget),
        None => saved_styles(saved, &bodies, budget).map(|styles| (styles, None, Vec::new())),
    }
    .unwrap_or_default();
    // One diagnostic for the items of all the saved styles.
    let unread_items = saved
        .iter()
        .filter_map(|r| r.unread_items)
        .reduce(|(at, sum), (_, len)| (at, sum.saturating_add(len)));
    if let Some((at, len)) = unread_items {
        s.diagnostics.push(unread("style settings", at, len));
    }
    s.styles = styles;
    s.active_style = active;
    s.watermarks = watermarks;
    // Settings the display block has no byte for are the current style's,
    // where a later SketchUp saved them there.
    if let Some(ro) = s.rendering.as_mut() {
        match current {
            Current::Style(of_style) => {
                for (field, (_, value)) in RO_FIELDS.iter().zip(of_style.settings.values()) {
                    if let (None, Some(item), Some(value)) = (field.off17, field.item, value) {
                        ro.set_item(item, value);
                    }
                }
            }
            // The fields a style alone holds stay absent.
            Current::Unknown(at) => s.diagnostics.push(unread("display settings", at, 0)),
            Current::None => {}
        }
    }
    let first_scene = first_scene(d, budget);
    let shadow = document_shadow(d, release, preamble, block, first_scene, budget);
    let shadow_end = shadow.as_ref().map(|(.., end)| *end);
    // From its time to its last byte, one before a scene's record would end.
    let (shadow_at, shadow_len) = shadow.as_ref().map_or((0, 0), |&(_, at, end)| {
        (at, end.saturating_sub(at).saturating_sub(1))
    });
    // Without the flag the record would say the shadows are hidden.
    s.shadows = shadow.zip(displayed).map(|((mut sh, ..), displayed)| {
        sh.displayed = displayed;
        sh
    });
    if s.shadows.is_none() {
        s.diagnostics
            .push(unread("shadow settings", shadow_at, shadow_len));
    }
    // After the current settings' style record (§10.11): the
    // unsaved-changes flag, the current view's watermark list (a count
    // and that many references), a u32, then anti-aliased textures
    // (Model Info ▸ Rendering).
    s.anti_aliased_textures = current_rec
        .and_then(|r| ref_slots(d, r.end.saturating_add(4), budget))
        .and_then(|(_, end)| d.get(end.saturating_add(4)))
        .map(|&b| b != 0);
    let scenes = Scenes {
        d,
        release,
        display,
        preamble,
        style_recs: &style_recs,
        sole_style: sole_style(saved, budget).filter(|_| unread_style.is_none()),
        displayed,
        map,
        layer_slots,
        budget,
    };
    let (found, mut lost) = match shadow_end {
        Some(end) => scenes.read(end),
        // A file with no scene loses none.
        None => (Vec::new(), first_scene),
    };
    // A list read as empty in a file that holds a scene is not its list.
    if found.is_empty() {
        lost = lost.or(first_scene);
    }
    if let Some(at) = lost {
        s.diagnostics.push(unread("scenes", at, 0));
    }
    // Where the records after the scenes start, taken at release 17 alone:
    // at other releases the fallback's map does not give their fonts, and
    // defaults without them would be wrong.
    let last_scene_end = found
        .last()
        .map(|f| f.end)
        .filter(|_| lost.is_none() && release == Release::R2017);
    // One diagnostic for each kind of value, over all the scenes.
    let mut missed: [Option<(usize, usize)>; 5] = [None; 5];
    for (k, f) in found.iter().enumerate() {
        s.scene_flags.extend(f.flag.map(|flag| (k, flag)));
        for (total, of_scene) in missed.iter_mut().zip(&f.missed) {
            if let Some((at, len)) = *of_scene {
                let (first, sum) = total.unwrap_or((at, 0));
                *total = Some((first, sum.saturating_add(len)));
            }
        }
    }
    for (class, total) in SCENE_CLASSES.iter().zip(missed) {
        if let Some((at, len)) = total {
            s.diagnostics.push(unread(class, at, len));
        }
    }
    s.scenes = found.into_iter().map(|f| f.scene).collect();
    if let Some(map) = map {
        // The caller sees a spent budget.
        let _ = annotations(map, &mut s, budget);
    }
    if let Some(end) = shadow_end {
        document_tail(d, end, last_scene_end, map, &mut s, budget);
    }
    s
}

/// A value the file holds, or may hold, and this reader does not give.
fn unread(class: &str, at: usize, bytes: usize) -> crate::Diagnostic {
    crate::Diagnostic::Skipped {
        class: class.into(),
        at,
        bytes,
    }
}

/// After the document shadow record (§10.9): a u16, the page count, the
/// pages, a reference to the selected page, the model axes (110 bytes),
/// 70 zero bytes, then the annotation defaults (§10.11): a font object,
/// the dimension defaults, a font reference, the text defaults, a font
/// reference.
fn document_tail(
    d: &[u8],
    shadow_end: usize,
    last_scene_end: Option<usize>,
    map: Option<&[Slot]>,
    s: &mut Settings17,
    budget: &Budget,
) -> Option<()> {
    let n = u32le(d, shadow_end.saturating_add(2))?;
    let after_pages = if n == 0 {
        shadow_end.saturating_add(6)
    } else {
        last_scene_end?
    };
    let (_, ax) = object_ref(d, after_pages)?;
    let v = |o: usize| -> Option<[f64; 3]> {
        Some([
            f64le(d, o)?,
            f64le(d, o.saturating_add(8))?,
            f64le(d, o.saturating_add(16))?,
        ])
    };
    let (x, y, z) = (
        v(ax.saturating_add(37))?,
        v(ax.saturating_add(61))?,
        v(ax.saturating_add(85))?,
    );
    let unit = |a: [f64; 3]| ((a[0] * a[0] + a[1] * a[1] + a[2] * a[2]).sqrt() - 1.0).abs() < 1e-6;
    if !(unit(x) && unit(y) && unit(z)) {
        return None;
    }
    let origin = v(ax.saturating_add(13))?;
    s.axes = Some(Axes {
        twin: Twin::new(origin, m3(origin)),
        origin_m: m3(origin),
        x,
        y,
        z,
    });
    let b0 = ax.saturating_add(110).saturating_add(70);
    let (dim_font, b) = font_ref(d, b0, map, s, budget)?;
    let rgba = |o: usize| le_bytes::<4>(d, o);
    let dims = DimensionDefaults {
        font: dim_font,
        aligned: *d.get(b)? != 0,
        arrow: u32le(d, b.saturating_add(14))?,
        text_position: u32le(d, b.saturating_add(54))?,
        highlight_non_associated: *d.get(b.saturating_add(22))? != 0,
        radius_prefix: *d.get(b.saturating_add(27))? != 0,
        hide_foreshortened: *d.get(b.saturating_add(28))? != 0,
        hide_small: *d.get(b.saturating_add(37))? != 0,
        color: rgba(b.saturating_add(46))?,
    };
    let (font, t) = font_ref(d, b.saturating_add(61), map, s, budget)?;
    let (screen_font, _) = font_ref(d, t.saturating_add(22), map, s, budget)?;
    s.text_defaults = Some(TextDefaults {
        font,
        screen_font,
        arrow: u32le(d, t.saturating_add(9))?,
        leader_text_color: rgba(t.saturating_add(14))?,
        screen_text_color: rgba(t.saturating_add(18))?,
        leader: u32le(d, t)?,
    });
    s.dimension_defaults = Some(dims);
    Some(())
}

/// A font object reference at `at`: an inline CSkFont (added to the font
/// list) or a reference to one the map holds. Returns the font index and
/// the end offset.
fn font_ref(
    d: &[u8],
    at: usize,
    map: Option<&[Slot]>,
    s: &mut Settings17,
    budget: &Budget,
) -> Option<(Option<usize>, usize)> {
    let tag = u16le(d, at)?;
    let (new, body, slot) = match tag {
        0 => return Some((None, at.saturating_add(2))),
        0xFFFF => (
            true,
            at.saturating_add(6)
                .saturating_add(u16le(d, at.saturating_add(4))? as usize),
            None,
        ),
        0x7FFF => {
            let v = u32le(d, at.saturating_add(2))?;
            (
                v & 0x8000_0000 != 0,
                at.saturating_add(6),
                Some((v & 0x7FFF_FFFF) as usize),
            )
        }
        t => (
            t & 0x8000 != 0,
            at.saturating_add(2),
            Some((t & 0x7FFF) as usize),
        ),
    };
    if !new {
        let idx = slot
            .and_then(|sl| s.font_index.get(&sl).copied())
            .or_else(|| {
                let Some(Slot::Object(Entity::Font { name, .. })) = map.and_then(|m| m.get(slot?))
                else {
                    return None;
                };
                budget.charge(s.fonts.len()).ok()?;
                s.fonts.iter().position(|f| &f.family == name)
            });
        return Some((idx, body));
    }
    // inline: 3 zero bytes, the name, then bold, italic, u32 size, u8, f64
    let name = mfc_str_at(d, body.saturating_add(3), budget)?;
    let j = mfc_str_end_at(d, body.saturating_add(3))?;
    let t = span(d, j, 15)?;
    let &[bold, italic, s0, s1, s2, s3, model, ..] = t else {
        return None;
    };
    let height_in = f64::from_le_bytes(t.get(7..15)?.try_into().ok()?);
    s.fonts.push(Font {
        twin: Twin::new(height_in, height_in / INCH),
        family: name,
        bold: bold != 0,
        italic: italic != 0,
        size_pt: u32::from_le_bytes([s0, s1, s2, s3]),
        model_height: model != 0,
        height_m: height_in / INCH,
    });
    Some((Some(s.fonts.len().checked_sub(1)?), j.saturating_add(15)))
}

/// The camera of a file of `release`: the body at `body` and the tail at
/// `tail`. A tail shorter than release 6's holds no two-point-perspective
/// byte, 2D zoom or pan (§14.4), and such a camera reads as unzoomed.
fn camera_in(
    d: &[u8],
    body: usize,
    tail: usize,
    description: String,
    release: Release,
) -> Option<Camera> {
    let mut camera = Camera::from_2017(d, body, tail, description)?;
    if release.camera_tail_len() < 33 {
        camera.two_point_perspective = false;
        camera.image_width = 0.0;
        camera.scale_2d = 1.0;
        camera.offset_2d = [0.0; 2];
    }
    Some(camera)
}

/// Whether the three f64 at `at` are a unit vector.
fn unit_at(d: &[u8], at: usize) -> bool {
    let v = |k: usize| f64le(d, at.saturating_add(k));
    match (v(0), v(8), v(16)) {
        (Some(x), Some(y), Some(z)) => ((x * x + y * y + z * z).sqrt() - 1.0).abs() < 1e-6,
        _ => false,
    }
}

/// The length of a camera held in place (§14.4): the eye, the direction, up
/// and the fields after them.
const CAMERA_IN_PLACE: usize = 129;

/// The camera held in place at `at`, before release 4, as the grammar reads
/// it.
fn camera_in_place(d: &[u8], at: usize, release: Release) -> Option<Camera> {
    if !(unit_at(d, at.saturating_add(24)) && unit_at(d, at.saturating_add(48))) {
        return None;
    }
    let mut held = crate::stream_file::Camera17::default();
    held.body
        .get_mut(..CAMERA_IN_PLACE)?
        .copy_from_slice(span(d, at, CAMERA_IN_PLACE)?);
    crate::stream_read::camera(&held, release)
}

/// The document camera and where its display-settings block starts (§10.6,
/// §10.7). A release 3 file holds the camera in place (§14.4), with no class
/// name: it is found by the empty string before it and its two unit vectors.
fn document_view(
    d: &[u8],
    release: Release,
    preamble: Preamble,
    budget: &Budget,
) -> (Option<Camera>, Option<usize>) {
    if budget.charge(d.len()).is_err() {
        return (None, None);
    }
    if !release.camera_is_object() {
        let found = d.windows(4).enumerate().find_map(|(i, w)| {
            if w != [0xff, 0xfe, 0xff, 0x00] {
                return None;
            }
            let body = i.saturating_add(4);
            let camera = camera_in_place(d, body, release)?;
            Some((camera, body.saturating_add(CAMERA_IN_PLACE)))
        });
        return found.map_or((None, None), |(camera, end)| (Some(camera), Some(end)));
    }
    let read = || {
        let i = d.windows(7).position(|w| w == b"CCamera")?;
        let body = i.saturating_add(7);
        let after = body.saturating_add(137);
        let desc = mfc_str_at(d, after.saturating_add(2), budget)?;
        let tail = mfc_str_end_at(d, after.saturating_add(2))?;
        let camera = camera_in(d, body, tail, desc, release)?;
        let end = tail.saturating_add(release.camera_tail_len());
        Some((camera, preamble.end(d, end, budget)))
    };
    match read() {
        Some((camera, block)) => (Some(camera), block),
        None => (None, None),
    }
}

/// Where the file's first scene starts: its tag, the one `CViewPage` class
/// record, which nothing before the scene list refers to (§10.10).
fn first_scene(d: &[u8], budget: &Budget) -> Option<usize> {
    const CLASS: &[u8] = b"\x09\x00CViewPage";
    budget.charge(d.len()).ok()?;
    // The mark of a new class and its schema stand before the name.
    d.windows(CLASS.len().saturating_add(4))
        .position(|w| w.starts_with(b"\xff\xff") && w.ends_with(CLASS))
}

/// The document's shadow record, where its time is and its end. It is the
/// first §10.9 record of the file: an empty preamble, a UNIX time, a byte,
/// then two strings. It stands before the first scene, at `first_scene`: a
/// record after that is a scene's. A time that is not plausible is taken only
/// where the scene list follows the record.
fn document_shadow(
    d: &[u8],
    release: Release,
    preamble: Preamble,
    block: Option<usize>,
    first_scene: Option<usize>,
    budget: &Budget,
) -> Option<(ShadowInfo, usize, usize)> {
    budget.charge(d.len()).ok()?;
    let limit = first_scene.unwrap_or(d.len());
    let pre = Preamble::of(release, None).len();
    // With no preamble to hold the scan to the record, it starts after the
    // display settings, which the header strings precede.
    let mut time = if pre == 0 { block? } else { pre };
    while time.saturating_add(9) <= limit && budget.spent().is_none() {
        if time
            .checked_sub(pre)
            .and_then(|at| d.get(at..time))
            .is_some_and(|b| b.iter().all(|&b| b == 0))
            && le_bytes::<3>(d, time.saturating_add(5)) == Some([0xff, 0xfe, 0xff])
        {
            let timely =
                u32le(d, time).is_some_and(|t| (1_000_000_000..3_000_000_000).contains(&t));
            // With no preamble the bytes before say nothing, so the
            // record's own values have to.
            if let Some((found, end)) = shadow_at(d, time, budget)
                .filter(|(s, _)| (timely && pre > 0) || plausible_values(d, time, s))
                .filter(|&(_, end)| {
                    timely || scene_list_follows(d, end, preamble, first_scene, budget)
                })
            {
                return Some((found, time, end));
            }
        }
        time = time.saturating_add(1);
    }
    None
}

/// Where the scene list's count is (§10.10): after the document's shadow
/// record, which holds 13 bytes after the north vector, one less than the
/// scene's that [`shadow_at`] reads up to `shadow_end`, and a preamble.
fn scene_count_at(
    d: &[u8],
    shadow_end: usize,
    preamble: Preamble,
    budget: &Budget,
) -> Option<usize> {
    preamble.end(d, shadow_end.saturating_sub(1), budget)
}

/// Whether the scene list follows the shadow record that ends at
/// `shadow_end`: its first scene, or a count of none.
fn scene_list_follows(
    d: &[u8],
    shadow_end: usize,
    preamble: Preamble,
    first_scene: Option<usize>,
    budget: &Budget,
) -> bool {
    let Some(count) = scene_count_at(d, shadow_end, preamble, budget) else {
        return false;
    };
    match first_scene {
        Some(at) => count.saturating_add(4) == at,
        None => u32le(d, count) == Some(0),
    }
}

/// Whether a shadow record found by its contents alone holds what every
/// record does: a flag for its daylight byte and a unit north vector.
fn plausible_values(d: &[u8], time: usize, shadows: &ShadowInfo) -> bool {
    let n = shadows.north;
    d.get(time.saturating_add(4)).is_some_and(|&b| b <= 1)
        && ((n[0] * n[0] + n[1] * n[1] + n[2] * n[2]).sqrt() - 1.0).abs() < 1e-6
}

/// The shadow record whose time is at `i`, after its preamble, and its end
/// (§10.9). `displayed` is not part of the record; the caller sets it.
fn shadow_at(d: &[u8], i: usize, budget: &Budget) -> Option<(ShadowInfo, usize)> {
    let time = u32le(d, i)?;
    let city = mfc_str_at(d, i.saturating_add(5), budget)?;
    let j = mfc_str_end_at(d, i.saturating_add(5))?;
    let country = mfc_str_at(d, j, budget)?;
    let j = mfc_str_end_at(d, j)?;
    let longitude = f64le(d, j)?;
    let latitude = f64le(d, j.saturating_add(8))?;
    let tz_offset_h = f64le(d, j.saturating_add(16))?;
    if !(-181.0..=181.0).contains(&longitude) || !(-91.0..=91.0).contains(&latitude) {
        return None;
    }
    let k = j.saturating_add(48); // after the north vector
    let b = le_bytes::<14>(d, k)?;
    Some((
        ShadowInfo {
            time,
            city,
            country,
            longitude,
            latitude,
            tz_offset_h,
            displayed: false,
            on_faces: b[1] != 0,
            on_ground: b[2] != 0,
            from_edges: b[3] != 0,
            light: u32::from_le_bytes([b[4], b[5], b[6], b[7]]),
            dark: u32::from_le_bytes([b[8], b[9], b[10], b[11]]),
            use_sun_for_shading: b[12] != 0,
            daylight_saving: d.get(i.saturating_add(4)).is_some_and(|x| *x != 0),
            north: [
                f64le(d, j.saturating_add(24))?,
                f64le(d, j.saturating_add(32))?,
                f64le(d, j.saturating_add(40))?,
            ],
            north_displayed: b[0] != 0,
        },
        k.saturating_add(14),
    ))
}

/// A CSkpStyle record (§10.8) as found in the file.
struct StyleRec {
    at: usize,
    end: usize,
    guid: String,
    name: String,
    description: String,
    settings: RenderingOptions,
    /// The item-5001 entries: an inline watermark, a back-reference, or the
    /// null that separates backgrounds from overlays.
    list: Vec<WmEntry>,
    /// Item 1013, a sketchy-edge style's strokes: the images written
    /// inline (a back-reference is not followed).
    strokes: Option<Strokes>,
    /// Where the first item that no field of the settings holds is, and the
    /// length of all such items.
    unread_items: Option<(usize, usize)>,
}

enum WmEntry {
    Inline(Watermark),
    Back,
    Model,
}

/// Skip an object reference at `at` (§3.1): returns `(is_new_object,
/// body start)`; a new class record is skipped with its name.
fn object_ref(d: &[u8], at: usize) -> Option<(bool, usize)> {
    let tag = u16le(d, at)?;
    Some(match tag {
        0 => (false, at.saturating_add(2)),
        0xFFFF => {
            let n = u16le(d, at.saturating_add(4))? as usize;
            (true, at.saturating_add(6).saturating_add(n))
        }
        0x7FFF => {
            let v = u32le(d, at.saturating_add(2))?;
            (v & 0x8000_0000 != 0, at.saturating_add(6))
        }
        t => (t & 0x8000 != 0, at.saturating_add(2)),
    })
}

/// Every CWatermark body in the file, in order (§10.8): the pre-model
/// manager serializes each once; style lists refer back to them.
fn watermark_bodies(d: &[u8], release: Release, budget: &Budget) -> Vec<(usize, Watermark)> {
    let mut out: Vec<(usize, Watermark)> = Vec::new();
    if budget.charge(d.len()).is_err() {
        return out;
    }
    // An empty preamble and a zero byte stand before the source file.
    let zeros = Preamble::of(release, None).len().saturating_add(1);
    let mut i: usize = 0;
    while i.saturating_add(8) <= d.len() && budget.spent().is_none() {
        if span(d, i, zeros).is_some_and(|b| b.iter().all(|&b| b == 0))
            && le_bytes::<3>(d, i.saturating_add(zeros)) == Some([0xff, 0xfe, 0xff])
        {
            if let Some((w, end)) = watermark_at(d, i, false, release, budget) {
                if budget.reserve_of::<(usize, Watermark)>(1).is_err() {
                    break;
                }
                out.push((i, w));
                i = end;
                continue;
            }
        }
        i = i.saturating_add(1);
    }
    // Watermarks of the same image share one image object (§10.8): a
    // watermark that refers back takes the bytes of the watermark before
    // it that was loaded from the same file.
    let mut last: HashMap<String, usize> = HashMap::new();
    for k in 0..out.len() {
        let Some((_, w)) = out.get(k) else {
            break;
        };
        let held = last.get(&w.source_file).copied();
        match (w.image_bytes.is_some(), held) {
            (true, Some(_)) => {
                if let Some(at) = last.get_mut(&w.source_file) {
                    *at = k;
                }
            }
            (true, None) => {
                let row = w
                    .source_file
                    .len()
                    .saturating_add(size_of::<(String, usize)>());
                if budget.reserve(row).is_err() {
                    break;
                }
                last.insert(w.source_file.clone(), k);
            }
            (false, Some(j)) => {
                let image = out.get(j).and_then(|(_, b)| b.image_bytes.as_deref());
                match copied(image, budget) {
                    Some(image) => {
                        if let Some((_, slot)) = out.get_mut(k) {
                            slot.image_bytes = image;
                        }
                    }
                    None => break,
                }
            }
            (false, None) => {}
        }
    }
    out
}

/// A copy of an image where the file holds it, charged first: `None` where
/// the budget is spent.
fn copied(bytes: Option<&[u8]>, budget: &Budget) -> Option<Option<Vec<u8>>> {
    let Some(bytes) = bytes else {
        return Some(None);
    };
    budget.copy(bytes.len()).ok()?;
    Some(Some(bytes.to_vec()))
}

/// A CWatermark body at `i` (§10.8) and its end.
fn watermark_at(
    d: &[u8],
    i: usize,
    background: bool,
    release: Release,
    budget: &Budget,
) -> Option<(Watermark, usize)> {
    let at = Preamble::of(release, None)
        .end(d, i, budget)?
        .saturating_add(1);
    let source_file = mfc_str_at(d, at, budget)?;
    let j = mfc_str_end_at(d, at)?;
    let time = u32le(d, j)?;
    let position = u32le(d, j.saturating_add(4))?;
    let b = le_bytes::<5>(d, j.saturating_add(8))?;
    let blend = f64le(d, j.saturating_add(13))?;
    let scale = f64le(d, j.saturating_add(21))?;
    if source_file.is_empty()
        || !(1_000_000_000..3_000_000_000).contains(&time)
        || position > 8
        || b.iter().any(|&x| x > 1)
        || !(0.0..=1.0).contains(&blend)
        || !(0.0..=1.0).contains(&scale)
    {
        return None;
    }
    let name = mfc_str_at(d, j.saturating_add(29), budget)?;
    let k = mfc_str_end_at(d, j.saturating_add(29))?;
    let (new, body) = object_ref(d, k)?;
    // An inline CDib (§8.2): subtype u32, length u32, payload, and from
    // release 6 a quality after a JPEG.
    let (end, image_bytes) = if new {
        let subtype = u32le(d, body)?;
        let len = u32le(d, body.saturating_add(4))? as usize;
        let data = body.saturating_add(8);
        let quality = subtype == 1 && release.dib_has_quality();
        (
            data.saturating_add(len)
                .saturating_add(if quality { 4 } else { 0 }),
            copied(d.get(data..data.saturating_add(len)), budget)?,
        )
    } else {
        (body, None)
    };
    // The 2017 record keeps the aspect-ratio byte set while the wizard
    // hides the control; the flag only means anything for a stretched
    // watermark, as the 2026 conversion also decides (§10.8).
    let stretched = b[1] != 0;
    Some((
        Watermark {
            name,
            source_file,
            background,
            tiled: b[0] != 0,
            stretched,
            keep_aspect_ratio: stretched && b[2] != 0,
            position,
            mask: b[4] != 0,
            blend,
            scale,
            image_bytes,
            time,
        },
        end,
    ))
}

/// Every CSkpStyle record in the file, in order (§10.8).
fn style_records(d: &[u8], release: Release, budget: &Budget) -> Vec<StyleRec> {
    let mut out = Vec::new();
    if budget.charge(d.len()).is_err() {
        return out;
    }
    let mut i: usize = 0;
    // Preamble: null attribute pointer + pid field (mask 0 on authored
    // files; third-party styles carry pids), then GUID, empty string,
    // u32 3, name.
    while budget.spent().is_none() {
        let Some(head) = le_bytes::<30>(d, i) else {
            break;
        };
        let k = (head[2] & 0x0f).count_ones() as usize;
        let at = |n: usize| i.saturating_add(n).saturating_add(k);
        if head[0] == 0
            && head[1] == 0
            && head[2] <= 0x0f
            && d.get(at(19)..at(27)) == Some(&[0xff, 0xfe, 0xff, 0x00, 0x03, 0x00, 0x00, 0x00][..])
            && d.get(at(27)..at(30)) == Some(&[0xff, 0xfe, 0xff][..])
        {
            if let Some(r) = style_at(d, i, at(3), release, budget) {
                if budget.reserve_of::<StyleRec>(1).is_err() {
                    break;
                }
                i = r.end;
                out.push(r);
                continue;
            }
        }
        i = i.saturating_add(1);
    }
    out
}

/// The style record at `i`, whose preamble ends, and identifier starts, at
/// `id`.
fn style_at(d: &[u8], i: usize, id: usize, release: Release, budget: &Budget) -> Option<StyleRec> {
    budget.reserve(32).ok()?; // the digits
    let at = |n: usize| id.saturating_add(n);
    let guid: String = d
        .get(at(0)..at(16))?
        .iter()
        .map(|b| format!("{b:02x}"))
        .collect();
    let name = mfc_str_at(d, at(24), budget)?;
    let j = mfc_str_end_at(d, at(24))?;
    let description = mfc_str_at(d, j, budget)?;
    let mut j = mfc_str_end_at(d, j)?;
    let n = u32le(d, j)?;
    if !(10..200).contains(&n) {
        return None;
    }
    j = j.saturating_add(4);
    let mut settings = RenderingOptions::default();
    let mut list = Vec::new();
    let mut strokes = None;
    let mut unread_items: Option<(usize, usize)> = None;
    for _ in 0..n {
        let item = j;
        let key = u32le(d, j)?;
        let count = u32le(d, j.saturating_add(4))? as usize;
        j = j.saturating_add(8);
        budget.charge(1).ok()?;
        if key == crate::stream_file::ITEM_STROKES {
            // Two f64 (the count is 2), u32, u8, u32, u32 variants, the
            // counted lengths, the counted images (§10.8).
            if count != 2 {
                return None;
            }
            let (dropout_length, fade_factor) = (f64le(d, j)?, f64le(d, j.saturating_add(8))?);
            let width = u32le(d, j.saturating_add(16))?;
            let halo = *d.get(j.saturating_add(20))? != 0;
            let halo_length = u32le(d, j.saturating_add(21))?;
            let variants = u32le(d, j.saturating_add(25))?;
            let nl = u32le(d, j.saturating_add(29))? as usize;
            if nl > 64 {
                return None;
            }
            j = j.saturating_add(33);
            budget.reserve_of::<u32>(nl).ok()?;
            let lengths = (0..nl)
                .map(|k| u32le(d, j.saturating_add(k.saturating_mul(4))))
                .collect::<Option<Vec<_>>>()?;
            j = j.saturating_add(nl.saturating_mul(4));
            let ni = u32le(d, j)? as usize;
            if ni > 4096 {
                return None;
            }
            j = j.saturating_add(4);
            let mut images = Vec::new();
            for _ in 0..ni {
                budget.charge(1).ok()?;
                let (inline, body) = object_ref(d, j)?;
                if inline {
                    let subtype = u32le(d, body)?;
                    let len = u32le(d, body.saturating_add(4))? as usize;
                    budget.reserve_of::<Vec<u8>>(1).ok()?;
                    let data = body.saturating_add(8);
                    images.push(copied(d.get(data..data.saturating_add(len)), budget)??);
                    j = data
                        .saturating_add(len)
                        .saturating_add(if subtype == 1 { 4 } else { 0 });
                } else {
                    j = body;
                }
            }
            strokes = Some(Strokes {
                dropout_length,
                fade_factor,
                width,
                halo,
                halo_length,
                variants,
                lengths,
                images,
            });
            continue;
        }
        if key == 5001 {
            let mut background = true;
            for _ in 0..count {
                budget.charge(1).ok()?;
                budget.reserve_of::<WmEntry>(1).ok()?;
                let (new, body) = object_ref(d, j)?;
                if u16le(d, j)? == 0 {
                    background = false;
                    list.push(WmEntry::Model);
                    j = body;
                } else if new {
                    let (w, end) = watermark_at(d, body, background, release, budget)?;
                    list.push(WmEntry::Inline(w));
                    j = end;
                } else {
                    list.push(WmEntry::Back);
                    j = body;
                }
            }
            continue;
        }
        for _ in 0..count {
            // The table of fields is looked through twice.
            budget.charge(2).ok()?;
            let ty = u32le(d, j)?;
            // Four f32, which no field of the settings holds.
            if ty == 6 {
                span(d, j.saturating_add(4), 16)?;
                j = j.saturating_add(20);
                continue;
            }
            let (kind, size) = match ty {
                1 => (RoKind::Bool, 1),
                4 => (RoKind::U32, 4),
                5 => (RoKind::Rgba, 4),
                7 => (RoKind::F64, 8),
                _ => return None,
            };
            let raw = span(d, j.saturating_add(4), size)?;
            let v = match RO_FIELDS.iter().find(|f| f.item == Some(key)) {
                Some(f) if f.kind == RoKind::Rgba => RoValue::Rgba(raw.try_into().ok()?),
                _ => RoValue::decode(kind, raw)?,
            };
            settings.set_item(key, v);
            j = j.saturating_add(4).saturating_add(size);
        }
        if count > 0 && !RO_FIELDS.iter().any(|f| f.item == Some(key)) {
            let (first, sum) = unread_items.unwrap_or((item, 0));
            unread_items = Some((first, sum.saturating_add(j.saturating_sub(item))));
        }
    }
    Some(StyleRec {
        at: i,
        end: j,
        guid,
        name,
        description,
        settings,
        list,
        strokes,
        unread_items,
    })
}

/// In a style record, the empty string, the u32 3 and the marker of the name.
const STYLE_MARK: &[u8] = b"\xff\xfe\xff\x00\x03\x00\x00\x00\xff\xfe\xff";

/// Where the first style record that `recs`, in file order, lacks is: its
/// GUID.
fn first_unread_style(d: &[u8], recs: &[StyleRec], budget: &Budget) -> Option<usize> {
    budget.charge(d.len().saturating_add(recs.len())).ok()?;
    let mut recs = recs.iter().peekable();
    // Each record holds one mark.
    for (mark, _) in d
        .windows(STYLE_MARK.len())
        .enumerate()
        .filter(|(_, w)| *w == STYLE_MARK)
    {
        while recs.next_if(|r| r.end <= mark).is_some() {}
        if recs.next_if(|r| r.at < mark).is_none() {
            return Some(mark.saturating_sub(16));
        }
    }
    None
}

/// The name of the one saved style, whose records are `saved`. `None` where
/// the file has several: a reference to a style can then name another.
fn sole_style<'a>(saved: &'a [StyleRec], budget: &Budget) -> Option<&'a str> {
    let (first, rest) = saved.split_first()?;
    budget.charge(rest.len()).ok()?;
    rest.iter()
        .all(|r| r.guid == first.guid && r.name == first.name)
        .then_some(first.name.as_str())
}

/// What the file shows of the current settings' style record (§10.8).
enum Current {
    Style(Box<StyleRec>),
    /// No record known to be the current one, though a record, the first
    /// at this offset, holds a setting the display settings lack.
    Unknown(usize),
    /// No such setting to read.
    None,
}

/// The current style's record: the one that ends the style list, after its
/// count, its entries and the pointer to the active style (§10.8). No other
/// style record stands there.
fn current_style(
    d: &[u8],
    release: Release,
    ro: Option<&RenderingOptions>,
    budget: &Budget,
) -> Current {
    if !release.has_styles() || budget.charge(d.len()).is_err() {
        return Current::None;
    }
    let preamble = Preamble::of(release, None);
    let mut first = None;
    // Of each record so far, where it starts, by where it ends.
    let mut ends: HashMap<usize, usize> = HashMap::new();
    for (mark, _) in d
        .windows(STYLE_MARK.len())
        .enumerate()
        .filter(|(_, w)| *w == STYLE_MARK)
    {
        let Some(guid) = mark.checked_sub(16) else {
            continue;
        };
        // An empty preamble, or one with a persistent id of up to 4 bytes.
        let start = (0..=if preamble.pids { 4 } else { 0 }).find_map(|k: usize| {
            let at = guid.checked_sub(preamble.len().checked_add(k)?)?;
            (u16le(d, at) == Some(0) && preamble.end(d, at, budget) == Some(guid)).then_some(at)
        });
        let Some(r) = style_at(d, start.unwrap_or(guid), guid, release, budget) else {
            continue;
        };
        let fields = RO_FIELDS.iter().zip(r.settings.values());
        let holds = ro.is_some_and(|ro| {
            fields.zip(ro.values()).any(|((f, (_, v)), (_, own))| {
                f.off17.is_none() && f.item.is_some() && v.is_some() && own.is_none()
            })
        });
        if holds {
            first.get_or_insert(r.at);
        }
        // A record with attributes starts where nothing here tells.
        if start.is_none() {
            continue;
        }
        if ends_style_list(d, r.at, preamble, &ends, budget) {
            return Current::Style(Box::new(r));
        }
        if budget.reserve_of::<(usize, usize)>(1).is_err() {
            break;
        }
        ends.insert(r.end, r.at);
    }
    first.map_or(Current::None, Current::Unknown)
}

/// The most entries of a style list that are walked back over, so that the
/// records of a file do not each pay for all before them.
const STYLE_LIST_ENTRIES: u32 = 1024;

/// Where the reference that ends at `end` starts, if one does.
fn reference_before(d: &[u8], end: usize) -> Option<usize> {
    if let Some(at) = end.checked_sub(6) {
        if u16le(d, at) == Some(0x7FFF) {
            return u32le(d, at.saturating_add(2))
                .is_some_and(|v| v & 0x8000_0000 == 0)
                .then_some(at);
        }
    }
    let at = end.checked_sub(2)?;
    u16le(d, at).filter(|t| t & 0x8000 == 0).map(|_| at)
}

/// Whether the style record at `at` follows a whole style list: walking
/// back over its class tag, the pointer to the active style and the entries,
/// each a reference or a record in `ends`, comes to the count of the entries
/// passed, after an empty preamble.
fn ends_style_list(
    d: &[u8],
    at: usize,
    preamble: Preamble,
    ends: &HashMap<usize, usize>,
    budget: &Budget,
) -> bool {
    // The tag of a record: the class record, or a class reference of either
    // length (§11).
    let tag = |end: usize| {
        let class = end
            .checked_sub(15)
            .filter(|&t| u16le(d, t) == Some(0xFFFF))
            .filter(|&t| span(d, t.saturating_add(4), 11) == Some(b"\x09\x00CSkpStyle"));
        class
            .or_else(|| {
                end.checked_sub(6)
                    .filter(|&t| u16le(d, t) == Some(0x7FFF))
                    .or_else(|| end.checked_sub(2))
                    .filter(|&t| u16le(d, t) != Some(0xFFFF))
            })
            .filter(|&t| object_ref(d, t) == Some((true, end)))
    };
    let Some(mut pos) = tag(at).and_then(|t| reference_before(d, t)) else {
        return false;
    };
    let mut passed: u32 = 0;
    loop {
        if passed > STYLE_LIST_ENTRIES || budget.charge(1).is_err() {
            return false;
        }
        let count = pos.checked_sub(4);
        let empty = count
            .and_then(|c| c.checked_sub(preamble.len()))
            .is_some_and(|p| preamble.end(d, p, budget) == count && u16le(d, p) == Some(0));
        if passed > 0 && empty && count.and_then(|c| u32le(d, c)) == Some(passed) {
            return true;
        }
        // An entry written in place, after its tag, or a reference.
        let entry = match ends.get(&pos) {
            Some(&start) => tag(start),
            None => reference_before(d, pos).filter(|&r| u16le(d, r) != Some(0)),
        };
        // Each step goes back.
        match entry {
            Some(e) if e < pos => pos = e,
            _ => return false,
        }
        passed = passed.saturating_add(1);
    }
}

/// The saved styles, the active style's index and the current settings'
/// watermarks. The last record holds the current settings (its GUID names
/// the active style); every other record is a saved style, listed once by
/// GUID.
///
/// `bodies` are in file order. `None` where the budget is spent.
#[allow(clippy::type_complexity)]
fn styles_of(
    recs: &[StyleRec],
    bodies: &[(usize, Watermark)],
    budget: &Budget,
) -> Option<(Vec<Style>, Option<usize>, Vec<Watermark>)> {
    let Some((current, saved)) = recs.split_last() else {
        return Some((Vec::new(), None, Vec::new()));
    };
    let styles = saved_styles(saved, bodies, budget)?;
    budget.charge(styles.len()).ok()?;
    let active = styles.iter().position(|s| s.guid == current.guid);
    let named = named_bodies(bodies, budget)?;
    let current_wm = style_watermarks(current, bodies, &named, budget)?;
    Some((styles, active, current_wm))
}

/// Watermark bodies by name and source file.
type NamedBodies<'a> = HashMap<(&'a str, &'a str), &'a Watermark>;

/// The first body of each name and source file.
fn named_bodies<'a>(bodies: &'a [(usize, Watermark)], budget: &Budget) -> Option<NamedBodies<'a>> {
    let mut named = NamedBodies::new();
    budget.charge(bodies.len()).ok()?;
    budget
        .reserve_of::<((&str, &str), &Watermark)>(bodies.len())
        .ok()?;
    for (_, b) in bodies {
        named.entry((&b.name, &b.source_file)).or_insert(b);
    }
    Some(named)
}

/// The watermarks of a style record. Those referenced rather than inlined
/// resolve, in order, to the watermark bodies outside the record itself.
fn style_watermarks(
    r: &StyleRec,
    bodies: &[(usize, Watermark)],
    named: &NamedBodies,
    budget: &Budget,
) -> Option<Vec<Watermark>> {
    let before = bodies.partition_point(|(at, _)| *at < r.at);
    let within = bodies
        .partition_point(|(at, _)| *at < r.end)
        .saturating_sub(before);
    let mut k = 0;
    let mut background = true;
    let mut out = Vec::new();
    for e in &r.list {
        budget.charge(1).ok()?;
        match e {
            WmEntry::Inline(w) => {
                // A watermark sharing its image with another holds a
                // reference; the bodies carry the resolved bytes.
                let shared = match w.image_bytes {
                    None => named.get(&(w.name.as_str(), w.source_file.as_str())),
                    Some(_) => None,
                };
                let mut w = watermark_copy(w, budget)?;
                if let Some(image) = shared.and_then(|b| b.image_bytes.as_ref()) {
                    budget.copy(image.len()).ok()?;
                    w.image_bytes = Some(image.clone());
                }
                out.push(w)
            }
            WmEntry::Model => background = false,
            WmEntry::Back => {
                let at = if k < before {
                    k
                } else {
                    k.saturating_add(within)
                };
                if let Some((_, w)) = bodies.get(at) {
                    let mut w = watermark_copy(w, budget)?;
                    w.background = background;
                    out.push(w);
                }
                k = k.saturating_add(1);
            }
        }
    }
    Some(out)
}

/// The saved styles of the records `saved`, listed once by GUID. `None` where
/// the budget is spent.
fn saved_styles(
    saved: &[StyleRec],
    bodies: &[(usize, Watermark)],
    budget: &Budget,
) -> Option<Vec<Style>> {
    let named = named_bodies(bodies, budget)?;
    let mut styles: Vec<Style> = Vec::new();
    let mut seen: HashSet<&str> = HashSet::new();
    for r in saved {
        budget.charge(1).ok()?;
        budget.reserve_of::<&str>(1).ok()?;
        if !seen.insert(&r.guid) {
            continue;
        }
        budget.reserve_of::<Style>(1).ok()?;
        budget
            .copy(
                r.name
                    .len()
                    .saturating_add(r.description.len())
                    .saturating_add(r.guid.len()),
            )
            .ok()?;
        if let Some(st) = &r.strokes {
            budget.reserve_of::<u32>(st.lengths.len()).ok()?;
            budget.reserve_of::<Vec<u8>>(st.images.len()).ok()?;
            budget.copy(st.images.iter().map(Vec::len).sum()).ok()?;
        }
        styles.push(Style {
            name: r.name.clone(),
            description: r.description.clone(),
            guid: r.guid.clone(),
            settings: r.settings.clone(),
            watermarks: style_watermarks(r, bodies, &named, budget)?,
            strokes: r.strokes.clone(),
            items: Vec::new(),
        });
    }
    Some(styles)
}

/// A copy of a watermark with its image, charged first.
fn watermark_copy(w: &Watermark, budget: &Budget) -> Option<Watermark> {
    let image = w.image_bytes.as_ref().map_or(0, Vec::len);
    budget.reserve_of::<Watermark>(1).ok()?;
    budget
        .copy(
            w.name
                .len()
                .saturating_add(w.source_file.len())
                .saturating_add(image),
        )
        .ok()?;
    Some(w.clone())
}

/// Read a reference list (`u32 n`, n object references) and return the
/// referenced entities' persistent ids (when a map is available), how many
/// references are not null, and the end offset.
fn ref_list(
    d: &[u8],
    at: usize,
    map: Option<&[Slot]>,
    budget: &Budget,
) -> Option<(Vec<u32>, usize, usize)> {
    let (slots, end) = ref_slots(d, at, budget)?;
    budget.reserve_of::<u32>(slots.len()).ok()?;
    let ids = slots
        .iter()
        .filter_map(|&slot| match map?.get(slot)? {
            Slot::Object(e) => e.pid(),
            _ => None,
        })
        .collect();
    let held = slots.iter().filter(|&&slot| slot != 0).count();
    Some((ids, held, end))
}

/// A counted list of object references as global map slots.
fn ref_slots(d: &[u8], at: usize, budget: &Budget) -> Option<(Vec<usize>, usize)> {
    let n = u32le(d, at)?;
    if n > 0xFFFF {
        return None;
    }
    budget.charge(n as usize).ok()?;
    budget.reserve_of::<usize>(n as usize).ok()?;
    let mut i = at.saturating_add(4);
    let mut slots = Vec::with_capacity(n as usize);
    for _ in 0..n {
        let tag = u16le(d, i)?;
        let (slot, next) = if tag == 0x7FFF {
            (
                (u32le(d, i.saturating_add(2))? & 0x7FFF_FFFF) as usize,
                i.saturating_add(6),
            )
        } else {
            ((tag & 0x7FFF) as usize, i.saturating_add(2))
        };
        slots.push(slot);
        i = next;
    }
    Some((slots, i))
}

/// What the scenes are read with.
struct Scenes<'a> {
    d: &'a [u8],
    release: Release,
    /// The release whose display-settings block the file holds.
    display: Release,
    preamble: Preamble<'a>,
    /// In file order.
    style_recs: &'a [StyleRec],
    /// The style every reference to a saved style names, where that is known.
    sole_style: Option<&'a str>,
    /// Whether the document shows its shadows, where that is known.
    displayed: Option<bool>,
    map: Option<&'a [Slot]>,
    layer_slots: &'a [usize],
    budget: &'a Budget,
}

/// The scene values a read can leave absent, by the class of the diagnostic
/// that says so.
const SCENE_CLASSES: [&str; 5] = [
    "scene hidden entities",
    "scene hidden layers",
    "scene active section planes",
    "scene style",
    "scene shadow settings",
];

/// A scene as read.
struct SceneRead {
    scene: Scene,
    end: usize,
    /// Without a thumbnail, the byte that says so.
    flag: Option<u8>,
    /// For each of `SCENE_CLASSES` not read, where it is and its length.
    missed: [Option<(usize, usize)>; 5],
}

impl Scenes<'_> {
    /// The scene list after the document's shadow record, which ends at
    /// `shadow_end` (§10.9, §10.10): a preamble, a count and that many
    /// CViewPage objects, one after another. Also where the first that was
    /// not read is, or the list itself: the scenes given end before it.
    fn read(&self, shadow_end: usize) -> (Vec<SceneRead>, Option<usize>) {
        let (d, budget) = (self.d, self.budget);
        let mut out = Vec::new();
        let paid = budget
            .charge(self.layer_slots.len())
            .and_then(|()| budget.reserve_of::<(usize, usize)>(self.layer_slots.len()));
        if paid.is_err() {
            return (out, Some(shadow_end));
        }
        // The layer-list objects, list order, are `RawModel::layers` (model.rs);
        // each definition's inline Layer0 copy is a separate map object.
        let mut layers: HashMap<usize, usize> = HashMap::new();
        for (at, slot) in self.layer_slots.iter().enumerate() {
            layers.entry(*slot).or_insert(at);
        }
        let list = scene_count_at(d, shadow_end, self.preamble, budget);
        let Some((list, n)) = list.and_then(|at| Some((at, u32le(d, at)?))) else {
            return (out, Some(shadow_end));
        };
        let mut at = list.saturating_add(4);
        for _ in 0..n {
            let read = budget.charge(1).ok().and_then(|()| {
                let (new, body) = object_ref(d, at)?;
                (new && viewpage_tag_before(d, body)).then(|| scene_at(self, body, &layers))?
            });
            let Some(read) = read else {
                return (out, Some(at));
            };
            if budget.reserve_of::<SceneRead>(1).is_err() {
                return (out, Some(at));
            }
            at = read.end;
            out.push(read);
        }
        (out, None)
    }
}

/// The scene at `i`. `layers` gives the place of a layer's slot in the list.
fn scene_at(of: &Scenes, i: usize, layers: &HashMap<usize, usize>) -> Option<SceneRead> {
    let &Scenes {
        d,
        release,
        display,
        preamble,
        style_recs,
        sole_style,
        displayed: doc_displayed,
        map,
        budget,
        ..
    } = of;
    let mut missed: [Option<(usize, usize)>; 5] = [None; 5];
    let pre = preamble.end(d, i, budget)?;
    let name = mfc_str_at(d, pre, budget)?;
    let j = mfc_str_end_at(d, pre)?;
    let description = mfc_str_at(d, j, budget)?;
    let mut j = mfc_str_end_at(d, j)?;
    let flags = u32le(d, j)?;
    if flags > 0xFFFF {
        return None;
    }
    j = j.saturating_add(4);
    let saved = SceneProperties(flags);
    let mut camera = None;
    if flags & 1 != 0 {
        if release.camera_is_object() {
            if !camera_at(d, j) {
                return None;
            }
            let (_, body) = object_ref(d, j)?;
            let after = body.saturating_add(137);
            let desc = mfc_str_at(d, after.saturating_add(2), budget)?;
            let tail = mfc_str_end_at(d, after.saturating_add(2))?;
            camera = Some(camera_in(d, body, tail, desc, release)?);
            j = tail.saturating_add(release.camera_tail_len());
        } else {
            camera = Some(camera_in_place(d, j, release)?);
            j = j.saturating_add(CAMERA_IN_PLACE);
        }
    }
    let mut rendering = None;
    let mut style = None;
    let mut scene_displayed = None;
    if flags & 2 != 0 {
        let at = preamble.end(d, j, budget)?;
        let (ro, shown, end) = rendering_at(d, at, display, budget)?;
        rendering = Some(ro);
        scene_displayed = Some(shown);
        j = end;
        // A release without styles holds no scene style (§14, 5 → 6).
        if release.has_styles() {
            let (new, body) = object_ref(d, j)?;
            if new {
                // A record of a release before 2017 is found a byte before
                // its preamble, where the style's three zeros start.
                let at = body.saturating_sub(3usize.saturating_sub(preamble.len()));
                let parsed;
                let r = match style_recs.binary_search_by_key(&at, |r| r.at) {
                    Ok(k) => style_recs.get(k)?,
                    Err(_) => {
                        let guid = preamble.end(d, body, budget)?;
                        parsed = style_at(d, at, guid, release, budget)?;
                        &parsed
                    }
                };
                budget.copy(r.name.len()).ok()?;
                style = Some(r.name.clone());
                j = r.end;
            } else {
                if u16le(d, j)? != 0 {
                    if let Some(only) = sole_style {
                        budget.copy(only.len()).ok()?;
                        style = Some(only.to_string());
                    } else {
                        missed[3] = Some((j, body.saturating_sub(j)));
                    }
                }
                j = body;
            }
        }
    }
    let mut shadows = None;
    if flags & 4 != 0 {
        let (mut sh, end) = shadow_at(d, preamble.end(d, j, budget)?, budget)?;
        if let Some(displayed) = scene_displayed.or(doc_displayed) {
            sh.displayed = displayed;
            shadows = Some(sh);
        } else {
            missed[4] = Some((j, end.saturating_sub(j)));
        }
        j = end;
    }
    let mut axes = None;
    if flags & 8 != 0 {
        let v = |o: usize| -> Option<[f64; 3]> {
            Some([
                f64le(d, o)?,
                f64le(d, o.saturating_add(8))?,
                f64le(d, o.saturating_add(16))?,
            ])
        };
        // The preamble and the drawing base (§5.2): material, flags, layer.
        let (_, at) = object_ref(d, preamble.end(d, j, budget)?)?;
        let held = 5usize.saturating_add(usize::from(release.drawbase_has_locked()));
        let (_, at) = object_ref(d, at.saturating_add(held))?;
        let o = v(at)?;
        axes = Some(Axes {
            twin: Twin::new(o, m3(o)),
            origin_m: m3(o),
            x: v(at.saturating_add(24))?,
            y: v(at.saturating_add(48))?,
            z: v(at.saturating_add(72))?,
        });
        // The axes end with their shown byte.
        j = at.saturating_add(97);
    }
    let mut hidden_entities = Vec::new();
    let mut hidden_layers = Vec::new();
    let mut active_section_planes = Vec::new();
    if flags & 16 != 0 {
        let (ids, held, end) = ref_list(d, j, map, budget)?;
        missed[0] = (ids.len() < held).then(|| (j, end.saturating_sub(j)));
        hidden_entities = ids;
        j = end;
    }
    if flags & 32 != 0 {
        // Layers carry no pid on authored files: resolve by map slot.
        let (slots, end) = ref_slots(d, j, budget)?;
        budget.reserve_of::<usize>(slots.len()).ok()?;
        hidden_layers = slots
            .iter()
            .filter_map(|s| layers.get(s).copied())
            .collect();
        missed[1] = (hidden_layers.len() < slots.iter().filter(|&&s| s != 0).count())
            .then(|| (j, end.saturating_sub(j)));
        j = end;
    }
    if flags & 64 != 0 {
        let (ids, held, end) = ref_list(d, j, map, budget)?;
        missed[2] = (ids.len() < held).then(|| (j, end.saturating_sub(j)));
        active_section_planes = ids;
        j = end;
    }
    // Before release 6 a byte stands before the animation byte, and the
    // scene holds no matched photo.
    if !release.scene_has_photo() {
        j = j.saturating_add(1);
    }
    let anim = *d.get(j)?;
    if anim > 1 {
        return None;
    }
    j = j.saturating_add(1);
    if release.scene_has_pair() {
        j = j.saturating_add(16);
    }
    // Then (§10.10) a nullable pointer to the scene's matched photo, and
    // from release 8 the thumbnail flags: `01 01` is followed by a u8 (1),
    // the PNG length and the PNG; `01 00` and `00 00` by nothing (the
    // reference that follows the last scene is the document's selected
    // scene, not a thumbnail).
    let (match_photo, a) = if release.scene_has_photo() {
        photo_at(d, j, release, preamble, budget)?
    } else {
        (None, j)
    };
    let mut end = a;
    let mut flag = None;
    if release.scene_has_thumbnail() {
        let held = le_bytes::<2>(d, a)?;
        end = a.saturating_add(2);
        if held == [1, 1] {
            end = a
                .saturating_add(7)
                .saturating_add(u32le(d, a.saturating_add(3))? as usize);
        } else {
            flag = Some(held[0]);
        }
    }
    let (saved, stream_flags) = SceneProperties::of_stream_word(saved.0, release);
    Some(SceneRead {
        scene: Scene {
            name,
            description,
            saved,
            stream_flags,
            camera,
            rendering,
            style,
            shadows,
            axes,
            hidden_entities,
            active_section_planes,
            hidden_layers,
            in_animation: anim != 0,
            thumbnail: None,
            match_photo,
        },
        end,
        // A scene with `01 01` holds its image.
        flag,
        missed,
    })
}

/// A scene's matched-photo pointer at `at` (§10.10): null, a reference
/// to a photo written before, or an inline `CBackgroundImage` — the
/// photo and the offset after it.
fn photo_at(
    d: &[u8],
    at: usize,
    release: Release,
    preamble: Preamble,
    budget: &Budget,
) -> Option<(Option<MatchPhoto>, usize)> {
    let (new, b) = object_ref(d, at)?;
    if !new {
        return Some((None, b));
    }
    let p = preamble.end(d, b, budget)?;
    let path = mfc_str_at(d, p, budget)?;
    let mut q = mfc_str_end_at(d, p)?;
    // From release 7 the image comes first, between a zero word and the
    // size, another zero word and the time; before, it ends the record.
    let sized = release.photo_has_size();
    let (mut image, mut width, mut height, mut time) = (Vec::new(), 0, 0, 0);
    if sized {
        (image, q) = image_at(d, q.saturating_add(4), release, budget)?;
        width = u32le(d, q)?;
        height = u32le(d, q.saturating_add(4))?;
        time = u32le(d, q.saturating_add(12))?;
        q = q.saturating_add(16);
    }
    let scale = f64le(d, q.saturating_add(1))?;
    let n = u32le(d, q.saturating_add(9))? as usize;
    if n > 64 {
        return None;
    }
    budget.reserve_of::<[f64; 3]>(n).ok()?;
    let points = (0..n)
        .map(|k| {
            let o = q.saturating_add(13).saturating_add(k.saturating_mul(24));
            Some([
                f64le(d, o)?,
                f64le(d, o.saturating_add(8))?,
                f64le(d, o.saturating_add(16))?,
            ])
        })
        .collect::<Option<Vec<_>>>()?;
    let mut end = q.saturating_add(13).saturating_add(n.saturating_mul(24));
    if sized {
        end = end.saturating_add(release.photo_tail_len());
        d.get(end.saturating_sub(1))?;
    } else {
        (image, end) = image_at(d, end, release, budget)?;
    }
    Some((
        Some(MatchPhoto {
            path,
            image,
            width,
            height,
            time,
            scale,
            points,
        }),
        end,
    ))
}

/// The image pointer at `at`, an inline CDib (subtype, length, bytes, and
/// from release 6 a quality after a JPEG) or a reference, and its end.
fn image_at(d: &[u8], at: usize, release: Release, budget: &Budget) -> Option<(Vec<u8>, usize)> {
    let (inline, r) = object_ref(d, at)?;
    if !inline {
        return Some((Vec::new(), r));
    }
    let subtype = u32le(d, r)?;
    let n = u32le(d, r.saturating_add(4))? as usize;
    let data = r.saturating_add(8);
    let bytes = copied(d.get(data..data.saturating_add(n)), budget)??;
    let quality = subtype == 1 && release.dib_has_quality();
    Some((
        bytes,
        data.saturating_add(n)
            .saturating_add(if quality { 4 } else { 0 }),
    ))
}

fn m3(v: [f64; 3]) -> [f64; 3] {
    [v[0] / INCH, v[1] / INCH, v[2] / INCH]
}

/// The meters of an anchor's point: an edge's anchor (kind 5) keeps its
/// first component, the parameter along the edge, as it is.
fn anchor_m(kind: u32, p: [f64; 3]) -> [f64; 3] {
    if kind == 5 {
        [p[0], p[1] / INCH, p[2] / INCH]
    } else {
        m3(p)
    }
}

/// Fonts, texts and dimensions from the continuous walk's map: a unit for
/// each slot, and the rows with the texts and paths copied into them.
pub(crate) fn annotations(map: &[Slot], s: &mut Settings17, budget: &Budget) -> Result<(), Error> {
    budget.charge(map.len())?;
    let mut font_index = HashMap::new();
    for (slot, e) in map.iter().enumerate() {
        if let Slot::Object(Entity::Font {
            name,
            bold,
            italic,
            size_pt,
            model_height,
            height_in,
        }) = e
        {
            // The slot is kept in two tables.
            budget.reserve_of::<(Font, [(usize, usize); 2])>(1)?;
            budget.copy(name.len())?;
            font_index.insert(slot, s.fonts.len());
            s.fonts.push(Font {
                twin: Twin::new(*height_in, height_in / INCH),
                family: name.clone(),
                bold: *bold,
                italic: *italic,
                size_pt: *size_pt,
                model_height: *model_height,
                height_m: height_in / INCH,
            });
        }
    }
    s.font_index = font_index.clone();
    let font_of = |c: &Child| match c {
        Child::Obj(i) => font_index.get(i).copied(),
        _ => None,
    };
    let pid_of = |c: &Child| match c {
        Child::Obj(slot) | Child::Ref(slot) => match map.get(*slot) {
            Some(Slot::Object(e)) => e.pid(),
            _ => None,
        },
        Child::Null => None,
    };
    // The placing instances, as persistent ids, as far as the file
    // resolves them: a step that names no entity the file holds ends the
    // path there (a malformed file), and a writer follows what it has.
    let path_of = |path: &[Child]| path.iter().map_while(pid_of).collect::<Vec<u32>>();
    let anchor = |kind: u32, p: [f64; 3], entity: &Child, path: &[Child]| Anchor {
        twin: Twin::new(p, anchor_m(kind, p)),
        path: path_of(path),
        second: None,
        second_path: Vec::new(),
        kind,
        point_m: anchor_m(kind, p),
        entity: match entity {
            Child::Obj(slot) => match map.get(*slot) {
                Some(Slot::Object(e)) => e.pid(),
                _ => None,
            },
            _ => None,
        },
    };
    let path_len = |path: &[Child]| path.len().saturating_mul(size_of::<u32>());
    for e in map {
        match e {
            Slot::Object(Entity::Text { pid, body: t }) => {
                budget.reserve_of::<Text>(1)?;
                budget.copy(
                    t.content
                        .len()
                        .saturating_add(path_len(&t.anchor_path))
                        .saturating_add(path_len(&t.anchor_second_path)),
                )?;
                let leader_kind = match t.leader {
                    1 => Leader::ViewBased,
                    2 => Leader::Pushpin,
                    _ => Leader::None,
                };
                s.texts.push(Text {
                    twin: if leader_kind == Leader::Pushpin {
                        Twin::new(t.leader_offset, m3(t.leader_offset))
                    } else {
                        Default::default()
                    },
                    pid: *pid,
                    def_index: None, // set by the caller from the map slot
                    content: t.content.clone(),
                    screen_position: t.screen_position,
                    anchor: Anchor {
                        second: pid_of(&t.anchor_second),
                        second_path: path_of(&t.anchor_second_path),
                        ..anchor(
                            t.anchor_kind,
                            t.anchor_point,
                            &t.anchor_entity,
                            &t.anchor_path,
                        )
                    },
                    leader_offset: if leader_kind == Leader::Pushpin {
                        m3(t.leader_offset)
                    } else {
                        t.leader_offset
                    },
                    leader: leader_kind,
                    view_direction: t.view_direction,
                    arrow: t.arrow,
                    font: font_of(&t.font),
                    layer: t.drawn.layer,
                    material: (t.drawn.material != 0).then_some(t.drawn.material),
                    hidden: t.drawn.hidden,
                    casts_shadows: t.drawn.casts_shadows,
                    receives_shadows: t.drawn.receives_shadows,
                    leader_hidden: t.leader_hidden,
                });
            }
            Slot::Object(Entity::RadialDimension { pid, body: rd }) => {
                budget.reserve_of::<RadialDimension>(1)?;
                budget.copy(rd.text_override.len())?;
                s.radial_dimensions.push(RadialDimension {
                    pid: *pid,
                    def_index: None, // set by the caller from the map slot
                    edge: match rd.edge {
                        Child::Obj(slot) => match map.get(slot) {
                            Some(Slot::Object(e)) => e.pid(),
                            _ => None,
                        },
                        _ => None,
                    },
                    diameter: rd.diameter,
                    leader: rd.leader,
                    arc: rd.arc.as_ref().map(crate::model::arc_of),
                    text_override: rd.text_override.clone(),
                    font: font_of(&rd.font),
                    aligned: rd.aligned,
                    arrow: rd.arrow,
                    layer: rd.drawn.layer,
                    material: (rd.drawn.material != 0).then_some(rd.drawn.material),
                    hidden: rd.drawn.hidden,
                    casts_shadows: rd.drawn.casts_shadows,
                    receives_shadows: rd.drawn.receives_shadows,
                });
            }
            Slot::Object(Entity::Dimension { pid, body: dm }) => {
                budget.reserve_of::<Dimension>(1)?;
                let paths = dm.paths.iter().chain(dm.seconds.iter().map(|(_, p)| p));
                let paths: usize = paths.map(|p| path_len(p)).sum();
                budget.copy(dm.text_override.len().saturating_add(paths))?;
                s.dimensions.push(Dimension {
                    twin: Twin::new(dm.offset, dm.offset / INCH),
                    pid: *pid,
                    def_index: None, // set by the caller from the map slot
                    text_override: dm.text_override.clone(),
                    start: Anchor {
                        second: pid_of(&dm.seconds[0].0),
                        second_path: path_of(&dm.seconds[0].1),
                        ..anchor(
                            dm.anchors[0].0,
                            dm.anchors[0].1,
                            &dm.anchors[0].2,
                            &dm.paths[0],
                        )
                    },
                    end: Anchor {
                        second: pid_of(&dm.seconds[1].0),
                        second_path: path_of(&dm.seconds[1].1),
                        ..anchor(
                            dm.anchors[1].0,
                            dm.anchors[1].1,
                            &dm.anchors[1].2,
                            &dm.paths[1],
                        )
                    },
                    normal: dm.normal,
                    x_axis: dm.x_axis,
                    offset_m: dm.offset / INCH,
                    text_position: dm.text_position,
                    aligned: dm.aligned,
                    variant: dm.variant,
                    undecoded: dm.zero,
                    font: font_of(&dm.font),
                    arrow: dm.arrow,
                    layer: dm.drawn.layer,
                    material: (dm.drawn.material != 0).then_some(dm.drawn.material),
                    hidden: dm.drawn.hidden,
                    casts_shadows: dm.drawn.casts_shadows,
                    receives_shadows: dm.drawn.receives_shadows,
                });
            }
            _ => {}
        }
    }
    Ok(())
}

#[cfg(test)]
mod budget_tests {
    use super::*;
    use crate::budget::unlimited;

    fn text(d: &mut Vec<u8>, s: &str) {
        d.extend([0xff, 0xfe, 0xff, s.len() as u8]);
        d.extend(s.encode_utf16().flat_map(u16::to_le_bytes));
    }

    /// A watermark body with an image of its own, or a reference to one.
    fn body(name: &str, source: &str, image: Option<&[u8]>) -> Vec<u8> {
        let mut d = vec![0; 4];
        text(&mut d, source);
        d.extend(1_500_000_000u32.to_le_bytes());
        d.extend([0; 4 + 5 + 16]);
        text(&mut d, name);
        match image {
            Some(b) => {
                d.extend([0x01, 0x80, 4, 0, 0, 0]);
                d.extend((b.len() as u32).to_le_bytes());
                d.extend(b);
            }
            None => d.extend([7, 0]),
        }
        d
    }

    #[test]
    fn a_shared_image_is_the_last_one_of_its_source() {
        let d = [
            body("a", "x.png", None),
            body("b", "x.png", Some(&[1; 9])),
            body("c", "y.png", Some(&[2; 9])),
            body("d", "x.png", None),
            body("e", "x.png", Some(&[3; 9])),
            body("f", "x.png", None),
        ]
        .concat();
        let images: Vec<Option<u8>> = watermark_bodies(&d, Release::R2017, unlimited())
            .iter()
            .map(|(_, w)| w.image_bytes.as_ref().map(|b| b[0]))
            .collect();
        assert_eq!(images, [None, Some(1), Some(2), Some(1), Some(3), Some(3)]);
    }

    #[test]
    fn a_shared_image_is_charged_each_time() {
        let mut d = body("a", "x.png", Some(&[1; 10_000]));
        for _ in 0..100 {
            d.extend(body("b", "x.png", None));
        }
        let budget = Budget::unlimited();
        assert_eq!(watermark_bodies(&d, Release::R2017, &budget).len(), 101);
        assert!(budget.used().1 > 101 * 10_000);
        let small = crate::ReadOptions::new().memory(500_000).budget();
        watermark_bodies(&d, Release::R2017, &small);
        assert!(small.spent().is_some());
    }

    /// The references of a style's list name, in order, the bodies that
    /// lie outside its record.
    #[test]
    fn a_reference_skips_the_bodies_within_its_own_record() {
        let mark = |at: usize, name: &str| {
            let d = body(name, "x.png", Some(&[1]));
            (
                at,
                watermark_at(&d, 0, false, Release::R2017, unlimited())
                    .unwrap()
                    .0,
            )
        };
        let bodies = [mark(10, "a"), mark(50, "b"), mark(90, "c")];
        let rec = StyleRec {
            at: 40,
            end: 60,
            guid: String::new(),
            name: String::new(),
            description: String::new(),
            settings: RenderingOptions::default(),
            list: vec![WmEntry::Back, WmEntry::Model, WmEntry::Back, WmEntry::Back],
            strokes: None,
            unread_items: None,
        };
        let (_, _, current) = styles_of(&[rec], &bodies, unlimited()).unwrap();
        let names: Vec<(&str, bool)> = current
            .iter()
            .map(|w| (w.name.as_str(), w.background))
            .collect();
        assert_eq!(names, [("a", true), ("c", false)]);
    }
}

#[cfg(test)]
mod release_label_tests {
    use super::*;

    /// The early build of release 7 holds release 6's display settings,
    /// and the inventory is what names it.
    #[test]
    fn the_early_build_of_release_7_is_read_by_release_6s_block() {
        let inventory = |version: u32| {
            let mut d = b"CVersionMap".to_vec();
            for (name, schema) in [("CRenderingOptions", version), ("End-Of-Version-Map", 0)] {
                d.extend([0xff, 0xfe, 0xff, name.len() as u8]);
                d.extend(name.encode_utf16().flat_map(u16::to_le_bytes));
                d.extend(schema.to_le_bytes());
            }
            d
        };
        let read = |version, release| {
            display_release(&inventory(version), release, crate::budget::unlimited())
        };
        assert_eq!(read(32, Release::R7), Release::R6);
        assert_eq!(read(35, Release::R7), Release::R7);
        assert_eq!(read(32, Release::R8), Release::R8);
    }

    /// The settings readers ask release layouts, which only a stream
    /// release has: a label of the archive container must not reach them.
    #[test]
    fn a_stream_file_labelled_past_the_stream_releases_reads_as_2020() {
        let path = concat!(env!("CARGO_MANIFEST_DIR"), "/../../corpus/2017/box.skp");
        let bytes = std::fs::read(path).unwrap();
        let utf16 = |s: &str| {
            s.encode_utf16()
                .flat_map(u16::to_le_bytes)
                .collect::<Vec<_>>()
        };
        let was = utf16("{17.3.116}");
        let at = bytes.windows(was.len()).position(|w| w == was).unwrap();
        for label in ["{21.3.116}", "{25.0.634}", "{27.0.267}"] {
            let mut d = bytes.clone();
            d[at..at + was.len()].copy_from_slice(&utf16(label));
            assert_eq!(stream_release(&d), crate::Release::R2020, "{label}");
        }
    }
}

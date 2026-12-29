//! The side files of a 2026 archive that the authoring path writes
//! (`docs/WRITING.md`): `materials/<folder>/material.xml`,
//! `styles/<name>/style.xml`, the two `meta/` thumbnail PNGs and
//! `meta/meta.dat`. Every element, attribute and constant below is the
//! one the corpus files carry (SKP_FORMAT §16.6, §16.14, §16.1).

use crate::builds::Held;
use crate::builds::Row;
use crate::carried::file_values::OwnItems;
use std::cell::Cell;
use std::collections::BTreeSet;

use crate::archive_tree::Record;
use crate::carried::{Carried, LayerColour, Transparency};
use crate::constants;
use crate::features::{base64, pattern_bytes, PbrMaterial, RenderHatch};
use crate::settings::{RenderingOptions, RoKind, RoValue, Watermark, RO_FIELDS};

/// Whether XML 1.0 can carry `c` at all (its `Char` production): the three
/// whitespace controls, everything from U+0020 up except the surrogates
/// and U+FFFE and U+FFFF.
#[cfg_attr(
    not(test),
    deny(
        clippy::indexing_slicing,
        clippy::arithmetic_side_effects,
        clippy::cast_possible_truncation,
        clippy::cast_sign_loss,
        clippy::string_slice
    )
)]
pub(crate) fn xml_char(c: char) -> bool {
    matches!(
        c,
        '\t' | '\n' | '\r' | '\u{20}'..='\u{d7ff}' | '\u{e000}'..='\u{fffd}' | '\u{10000}'..='\u{10ffff}'
    )
}

thread_local! {
    /// Characters [`esc`] has dropped since the enclosing [`counting`] began.
    static DROPPED: Cell<usize> = const { Cell::new(0) };
}

/// Runs `f` and returns its result with the number of characters XML 1.0
/// cannot carry that [`esc`] dropped while it ran. Scopes nest: the count
/// of an inner scope is not added to the outer one.
pub(crate) fn counting<T>(f: impl FnOnce() -> T) -> (T, usize) {
    let outer = DROPPED.with(|d| d.replace(0));
    let out = f();
    let dropped = DROPPED.with(|d| d.replace(outer));
    (out, dropped)
}

/// The escaped text and the number of characters dropped from `s`.
#[cfg_attr(
    not(test),
    deny(
        clippy::indexing_slicing,
        clippy::arithmetic_side_effects,
        clippy::cast_possible_truncation,
        clippy::cast_sign_loss,
        clippy::string_slice
    )
)]
fn escape(s: &str) -> (String, usize) {
    let mut out = String::with_capacity(s.len());
    let mut dropped = 0_usize;
    for c in s.chars() {
        match c {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            '"' => out.push_str("&quot;"),
            '\'' => out.push_str("&apos;"),
            c if !xml_char(c) => dropped = dropped.saturating_add(1),
            c => out.push(c),
        }
    }
    (out, dropped)
}

/// XML attribute/text escaping. Characters XML 1.0 cannot carry are dropped
/// and counted by the enclosing [`counting`] scope, which notes them.
#[cfg_attr(
    not(test),
    deny(
        clippy::indexing_slicing,
        clippy::arithmetic_side_effects,
        clippy::cast_possible_truncation,
        clippy::cast_sign_loss,
        clippy::string_slice
    )
)]
pub(crate) fn esc(s: &str) -> String {
    let (out, dropped) = escape(s);
    DROPPED.with(|d| d.set(d.get().saturating_add(dropped)));
    out
}

/// [`esc_attr`] for a caller that counts the characters it drops itself,
/// so that they are not counted twice.
#[cfg_attr(
    not(test),
    deny(
        clippy::indexing_slicing,
        clippy::arithmetic_side_effects,
        clippy::cast_possible_truncation,
        clippy::cast_sign_loss,
        clippy::string_slice
    )
)]
pub(crate) fn esc_attr_uncounted(s: &str) -> String {
    attr_breaks(escape(s).0)
}

/// [`esc`] for an attribute value. A conforming reader turns a raw newline,
/// tab or CR in an attribute into a space, so they are written as character
/// references, which the readers of this crate decode.
#[allow(dead_code)] // the attribute writers counted here use `esc`; the unit test uses this
pub(crate) fn esc_attr(s: &str) -> String {
    attr_breaks(esc(s))
}

fn attr_breaks(s: String) -> String {
    s.replace('\n', "&#10;")
        .replace('\t', "&#9;")
        .replace('\r', "&#13;")
}

/// C's `%.17g`, which is how the style document prints its decimals
/// (`0.65000000000000002`, `1`, `0.80000000000000004`).
#[cfg_attr(
    not(test),
    deny(
        clippy::indexing_slicing,
        clippy::arithmetic_side_effects,
        clippy::cast_possible_truncation,
        clippy::cast_sign_loss,
        clippy::string_slice
    )
)]
pub(crate) fn g17(v: f64) -> String {
    g_digits(v, 17)
}

/// C's `%.<n>g`.
// bound: `{:.*e}` of a finite v always writes an `e` and an integer exponent.
#[allow(clippy::unwrap_used)]
#[cfg_attr(
    not(test),
    deny(
        clippy::indexing_slicing,
        clippy::arithmetic_side_effects,
        clippy::cast_possible_truncation,
        clippy::cast_sign_loss,
        clippy::string_slice
    )
)]
pub(crate) fn g_digits(v: f64, n: i32) -> String {
    if v == 0.0 {
        return "0".into();
    }
    if v.is_nan() {
        return "nan".into();
    }
    if v.is_infinite() {
        return if v < 0.0 { "-inf" } else { "inf" }.into();
    }
    // `n` significant digits in scientific form, then choose %g's style.
    let places = usize::try_from(n).map_or(0, |n| n.saturating_sub(1));
    let sci = format!("{v:.places$e}"); // d.ddde±x
    let (mant, exp) = sci.split_once('e').unwrap();
    let exp: i32 = exp.parse().unwrap();
    let neg = mant.starts_with('-');
    let digits: String = mant.chars().filter(|c| c.is_ascii_digit()).collect();
    let digits = digits.trim_end_matches('0');
    let digits = if digits.is_empty() { "0" } else { digits };
    let mut out = String::new();
    if neg {
        out.push('-');
    }
    if !(-4..n).contains(&exp) {
        let (first, rest) = digits.split_at_checked(1).unwrap_or((digits, ""));
        out.push_str(first);
        if !rest.is_empty() {
            out.push('.');
            out.push_str(rest);
        }
        out.push_str(&format!(
            "e{}{:02}",
            if exp < 0 { '-' } else { '+' },
            exp.abs()
        ));
        return out;
    }
    if exp < 0 {
        out.push_str("0.");
        for _ in 0..exp.saturating_neg().saturating_sub(1) {
            out.push('0');
        }
        out.push_str(digits);
    } else {
        // Not negative in this branch.
        let int_len = usize::try_from(exp).map_or(0, |e| e.saturating_add(1));
        match digits.split_at_checked(int_len) {
            Some((whole, part)) if !part.is_empty() => {
                out.push_str(whole);
                out.push('.');
                out.push_str(part);
            }
            _ => {
                out.push_str(digits);
                for _ in digits.len()..int_len {
                    out.push('0');
                }
            }
        }
    }
    out
}

/// The `<mat:pbrMR>` block (§16.6): the constant block of a plain
/// material, or the one `p` describes. `x` and `y` are the material's own
/// scale, which `p` may override.
// bound: the infinite range `1..` minus a few claimed ids always has a free one.
#[allow(clippy::expect_used)]
#[cfg_attr(
    not(test),
    deny(
        clippy::indexing_slicing,
        clippy::arithmetic_side_effects,
        clippy::cast_possible_truncation,
        clippy::cast_sign_loss,
        clippy::string_slice
    )
)]
fn pbr(row: &Row, x: &str, y: &str, p: Option<&PbrMaterial>, base: Option<u32>) -> String {
    let d = PbrMaterial::default();
    let p = p.unwrap_or(&d);
    let (x, y) = match p.scale {
        Some([sx, sy]) => (g17(sx), g17(sy)),
        None => (x.to_string(), y.to_string()),
    };
    let f32t = |v: f32| g_digits(v as f64, 8);
    let mut out = format!("    <mat:pbrMR xScale=\"{x}\" yScale=\"{y}\"");
    for (k, v) in &p.other_pbr_attrs {
        out.push_str(&format!(" {k}=\"{}\"", esc(v)));
    }
    out.push_str(">\n");
    let mut line = |s: String| {
        out.push_str("      ");
        out.push_str(&s);
        out.push('\n');
    };
    line(format!(
        "<mat:enable_metalness>{}</mat:enable_metalness>",
        p.enable_metalness as u8
    ));
    line(format!(
        "<mat:enable_roughness>{}</mat:enable_roughness>",
        p.enable_roughness as u8
    ));
    if row.since((26, 0, 0)) {
        line(format!(
            "<mat:roughness_texture_invert>{}</mat:roughness_texture_invert>",
            p.roughness_texture_invert as u8
        ));
    }
    line(format!(
        "<mat:enable_normal>{}</mat:enable_normal>",
        p.enable_normal as u8
    ));
    line(format!(
        "<mat:enable_occlusion>{}</mat:enable_occlusion>",
        p.enable_occlusion as u8
    ));
    let slots: Vec<_> = [
        ("metallic_texture", &p.metallic),
        ("roughness_texture", &p.roughness),
        ("normal_texture", &p.normal),
        ("occlusion_texture", &p.occlusion),
    ]
    .into_iter()
    .filter_map(|(name, t)| t.as_ref().map(|t| (name, t)))
    .collect();
    // A textured material's base image has the id `base`. A slot keeps its id unless
    // an earlier one has it; then it takes the next id above all the ids in
    // use, or the lowest one free where none is above, so every image id in
    // the document is distinct.
    let mut claimed: Vec<u32> = base.into_iter().collect();
    let mut fresh = slots
        .iter()
        .map(|(_, t)| t.id)
        .chain([1])
        .chain(base)
        .max()
        .unwrap_or(1);
    for &(name, t) in &slots {
        let id = if claimed.contains(&t.id) {
            match fresh.checked_add(1) {
                Some(next) => {
                    fresh = next;
                    next
                }
                // Four slots and the base image leave one of the first six.
                None => (1..)
                    .find(|n| !claimed.contains(n) && slots.iter().all(|(_, o)| o.id != *n))
                    .expect("a free id"),
            }
        } else {
            t.id
        };
        claimed.push(id);
        let mut e = format!(
            "<mat:{name} id=\"{id}\" path=\"{}\" file_name=\"{}\"",
            esc(&t.path),
            esc(&t.file_name)
        );
        for (k, v) in &t.other_attrs {
            e.push_str(&format!(" {k}=\"{}\"", esc(v)));
        }
        e.push_str("/>");
        line(e);
    }
    line(format!(
        "<mat:metallicFactor>{}</mat:metallicFactor>",
        f32t(p.metallic_factor)
    ));
    line(format!(
        "<mat:roughnessFactor>{}</mat:roughnessFactor>",
        f32t(p.roughness_factor)
    ));
    line(format!(
        "<mat:normalMapStyle>{}</mat:normalMapStyle>",
        p.normal_map_style
    ));
    line(format!(
        "<mat:normalScale>{}</mat:normalScale>",
        f32t(p.normal_scale)
    ));
    line(format!(
        "<mat:occlusionStrength>{}</mat:occlusionStrength>",
        f32t(p.occlusion_strength)
    ));
    line(format!(
        "<mat:baseColorFactor>{}</mat:baseColorFactor>",
        p.base_color_factor
    ));
    for e in &p.other_elements {
        line(e.clone());
    }
    out.push_str("    </mat:pbrMR>\n");
    out
}

/// Whether `block`, a `<mat:pbrMR>` element, is the one written for a
/// material of scale 1 without physically based properties, at the rows
/// with `roughness_texture_invert` or at those without.
#[cfg_attr(
    not(test),
    deny(
        clippy::indexing_slicing,
        clippy::arithmetic_side_effects,
        clippy::cast_possible_truncation,
        clippy::cast_sign_loss,
        clippy::string_slice
    )
)]
pub(crate) fn is_plain_pbr(block: &str) -> bool {
    let squeezed = |s: &str| s.split_whitespace().collect::<String>();
    static PLAIN: std::sync::OnceLock<Vec<String>> = std::sync::OnceLock::new();
    let plain = PLAIN.get_or_init(|| {
        let rows = crate::Build::rows().iter().map(|b| b.row());
        rows.filter(|r| r.since(PBR_SINCE))
            .map(|r| squeezed(&pbr(r, "1", "1", None, None)))
            .collect()
    });
    plain.contains(&squeezed(block))
}

/// The `workflow`, `pbrPromoState` and trailing attributes of
/// `mat:material` for `p` (the plain values without it), and the `trans`
/// text to use when the material is opaque.
fn material_extras(p: Option<&PbrMaterial>) -> (u32, u32, String) {
    match p {
        Some(p) => (
            p.workflow,
            p.promo_state,
            p.other_material_attrs
                .iter()
                .map(|(k, v)| format!(" {k}=\"{}\"", esc(v)))
                .collect(),
        ),
        None => (0, 0, String::new()),
    }
}

const MATERIAL_HEAD: &str = "<?xml version=\"1.0\" encoding=\"UTF-8\" standalone=\"no\" ?>\n\
<materialDocument xmlns=\"http://sketchup.google.com/schemas/sketchup/1.0/material\" xmlns:mat=\"http://sketchup.google.com/schemas/sketchup/1.0/material\">\n";

/// The `trans`/`useTrans` pair for an opacity (§16.6). `trans` is the
/// transparency, one minus the opacity. Opacity 1 writes `trans="1"
/// useTrans="0"`, as every opaque corpus material does; anything else
/// writes the transparency with `useTrans="1"`.
pub(crate) fn trans_attrs(opacity: f64) -> (String, u8) {
    // An opacity that is no number is written as opaque.
    if !opacity.is_finite() || opacity >= 1.0 {
        ("1".to_string(), 0)
    } else {
        (g17(1.0 - opacity.max(0.0)), 1)
    }
}

/// The first builds whose `material.xml` holds `workflow` and the image
/// `file_name`, and whose every material holds `pbrPromoState` and `pbrMR`.
pub(crate) const WORKFLOW_SINCE: (u32, u32, u32) = (23, 1, 0);
pub(crate) const PBR_SINCE: (u32, u32, u32) = (25, 0, 0);

/// The `workflow` attribute, the `pbrPromoState` one and the `pbrMR` block
/// the row holds, and the other attributes of `p`. A block's own scale is
/// `x` and `y` unless `p` overrides it.
fn row_extras(
    row: &Row,
    x: &str,
    y: &str,
    p: Option<&PbrMaterial>,
    base: Option<u32>,
) -> (String, String, String, String) {
    let (workflow, promo, extra) = material_extras(p);
    let workflow = if row.since(WORKFLOW_SINCE) {
        format!(" workflow=\"{workflow}\"")
    } else {
        String::new()
    };
    let (promo, block) = if row.since(PBR_SINCE) {
        (
            format!(" pbrPromoState=\"{promo}\""),
            pbr(row, x, y, p, base),
        )
    } else {
        (String::new(), String::new())
    };
    (workflow, promo, extra, block)
}

/// A solid material's document (§16.6), its opacity written as
/// [`trans_attrs`] does (`pbrPromoState` is 0 without `pbr`, as the
/// converted files have it).
#[allow(clippy::too_many_arguments)]
pub(crate) fn solid_material_xml(
    row: &Row,
    name: &str,
    rgb: [u8; 3],
    opacity: f64,
    colorize_type: u32,
    pbr: Option<&PbrMaterial>,
    stored: Option<Transparency>,
    kind: &str,
) -> String {
    let (trans, use_trans) = trans_attrs_for(opacity, pbr, stored);
    // A solid's `hasTexture` follows from its being one.
    solid_xml(
        [kind, "0", &colorize_type.to_string()],
        row,
        name,
        rgb,
        &trans,
        use_trans,
        pbr,
        None,
    )
}

/// What was stored when read, else [`trans_attrs`], an opaque material
/// taking the unused `trans` its physically based properties carry.
pub(crate) fn trans_attrs_for(
    opacity: f64,
    pbr: Option<&PbrMaterial>,
    stored: Option<Transparency>,
) -> (String, u8) {
    // A stored value that is not a number is derived again.
    if let Some(s) = stored.filter(|s| s.value.is_finite()) {
        return (g17(s.value), s.flag);
    }
    match pbr.and_then(|p| p.trans_unused) {
        Some(t) if opacity >= 1.0 => (g17(t), 0),
        _ => trans_attrs(opacity),
    }
}

/// The material document of the color of the layer `name`: what it stored
/// beside its color where that is carried, else the derived opacity with
/// the flag clear. A promo state is written where the row holds the
/// attribute. `constants` are the document's `type`, `hasTexture` and
/// `colorizeType`.
pub(crate) fn layer_material_xml(
    row: &Row,
    name: &str,
    rgb: [u8; 3],
    stored: Option<LayerColour>,
    constants: [&str; 3],
) -> String {
    let derived = || g17(crate::stream_defaults::layer_opacity(name));
    let (trans, flag, promo) = match stored {
        // A stored opacity that is not a number is derived again.
        Some(s) if !s.opacity.is_finite() => (derived(), 0, s.promo),
        Some(s) => (g17(s.opacity), s.flag, s.promo),
        None => (derived(), 0, None),
    };
    let name = format!("Layer_{name}");
    solid_xml(constants, row, &name, rgb, &trans, flag, None, promo)
}

/// `promo` is the promo state to write in place of that of `p`.
#[allow(clippy::too_many_arguments)]
fn solid_xml(
    [kind, has_texture, colorize_type]: [&str; 3],
    row: &Row,
    name: &str,
    rgb: [u8; 3],
    trans: &str,
    use_trans: u8,
    p: Option<&PbrMaterial>,
    promo: Option<u32>,
) -> String {
    let (workflow, held, extra, block) = row_extras(row, "1", "1", p, None);
    let promo = match promo {
        Some(n) if !held.is_empty() => format!(" pbrPromoState=\"{n}\""),
        _ => held,
    };
    let [kind, has_texture, colorize_type] = [kind, has_texture, colorize_type].map(esc);
    format!(
        "{MATERIAL_HEAD}  <mat:material name=\"{}\" type=\"{kind}\"{workflow} colorRed=\"{}\" colorGreen=\"{}\" colorBlue=\"{}\" colorizeType=\"{colorize_type}\" trans=\"{trans}\" useTrans=\"{use_trans}\"{promo} hasTexture=\"{has_texture}\"{extra}>\n{block}  </mat:material>\n</materialDocument>\n",
        esc(name),
        rgb[0],
        rgb[1],
        rgb[2],
    )
}

/// A textured material's document. `texture_name` is the texture's name
/// as the model carries it (a stream-container file keeps the path the image was
/// loaded from), `file_name` the archive file name; `image_path` is the archive path of
/// the image, written folder-relative (`./<file>`) when it lives in this
/// material's folder and archive-rooted otherwise (a shared image).
/// `rgb` is written in the material color attributes and `avg_rgba` in
/// `avgColor`: a colorized texture's tint and its image's average, or the
/// material's color and the image's average for any other.
#[allow(clippy::too_many_arguments)]
pub(crate) fn textured_material_xml(
    row: &Row,
    name: &str,
    folder: &str,
    texture_name: &str,
    file_name: &str,
    image_path: &str,
    rgb: [u8; 3],
    avg_rgba: [u8; 4],
    colorized: bool,
    size_in: (f64, f64),
    opacity: f64,
    colorize_type: u32,
    p: Option<&PbrMaterial>,
    stored: Option<Transparency>,
    image_id: &str,
) -> String {
    let kind = if colorized { 2 } else { 1 };
    let (trans, use_trans) = trans_attrs_for(opacity, p, stored);
    let own = format!("materials/{folder}/");
    let path = match image_path.strip_prefix(&own) {
        Some(rest) => format!("./{rest}"),
        None => image_path.to_string(),
    };
    let (x, y) = (g17(size_in.0), g17(size_in.1));
    let base = image_id.parse().unwrap_or(1);
    let image_id = esc(image_id);
    let (workflow, promo, extra, block) = row_extras(row, &x, &y, p, Some(base));
    let file_name = if row.since(WORKFLOW_SINCE) {
        format!(" file_name=\"{}\"", esc(file_name))
    } else {
        String::new()
    };
    format!(
        "{MATERIAL_HEAD}  <mat:material name=\"{}\" type=\"{kind}\"{workflow} colorRed=\"{}\" colorGreen=\"{}\" colorBlue=\"{}\" colorizeType=\"{colorize_type}\" trans=\"{trans}\" useTrans=\"{use_trans}\"{promo} hasTexture=\"1\"{extra}>\n\
         \x20   <mat:texture textureFilename=\"{}\" xScale=\"{x}\" yScale=\"{y}\" avgColor=\"{}\">\n\
         \x20     <mat:images>\n\
         \x20       <mat:image id=\"{image_id}\" path=\"{}\"{file_name}/>\n\
         \x20     </mat:images>\n\
         \x20   </mat:texture>\n{block}  </mat:material>\n</materialDocument>\n",
        esc(name),
        rgb[0],
        rgb[1],
        rgb[2],
        esc(texture_name),
        u32::from_le_bytes(avg_rgba),
        esc(&path),
    )
}

/// The items a 2026 style document holds beyond the rendering-option
/// table, at the values every observed file gives them: (id, variant
/// type, text). Items 4007 and 8100 to 8107 are rendering-option fields
/// too (horizon color, ambient occlusion); the entries here are the
/// values a style written without those settings takes.
pub(crate) const STYLE_CONSTANTS: [(u32, u32, &str); 8] = [
    (1016, 1, "1"),
    (4007, 4, "0"),
    (8100, 1, "0"),
    (8102, 6, "10"),
    (8103, 6, "0"),
    (8105, 1, "0"),
    (8106, 4, "-16777216"),
    (8107, 6, "1"),
];

/// A rendering-option value as a style item: its variant type, which
/// follows the field's kind (a bool setting in a u32 record is item type 4),
/// and its text, as the reader maps them back.
pub(crate) fn ro_item(kind: RoKind, v: RoValue) -> (u32, String) {
    let as_u32 = |v: RoValue| match v {
        RoValue::Bool(b) => b as u32,
        RoValue::U32(x) => x,
        RoValue::Rgba(c) => u32::from_le_bytes(c),
        RoValue::F64(f) => f as u32,
        RoValue::F32(f) => f as u32,
    };
    match kind {
        RoKind::Bool => (1, ((as_u32(v) != 0) as u8).to_string()),
        RoKind::U32 | RoKind::Rgba => (4, (as_u32(v) as i32).to_string()),
        RoKind::F64 => (
            7,
            match v {
                RoValue::F64(f) => g17(f),
                other => g17(as_u32(other) as f64),
            },
        ),
        // A float item prints eight significant digits (`%.8g`).
        RoKind::F32 => (
            6,
            match v {
                RoValue::F32(f) => g_digits(f as f64, 8),
                other => g_digits(as_u32(other) as f64, 8),
            },
        ),
    }
}

/// A kept style item's variant type and text.
pub(crate) fn value_item(v: &crate::StyleValue) -> (u32, String) {
    match v {
        crate::StyleValue::Bool(b) => (1, (*b as u8).to_string()),
        crate::StyleValue::Int(i) => (4, i.to_string()),
        crate::StyleValue::Color(c) => (4, (u32::from_le_bytes(*c) as i32).to_string()),
        crate::StyleValue::Double(f) => (7, g17(*f)),
        crate::StyleValue::Other { kind, text } => (*kind, esc(text)),
    }
}

/// What a written style document takes from the current view rather than
/// from its style.
#[derive(Clone, Copy)]
pub(crate) struct ViewSettings<'a> {
    /// Items 7015 and 7016 of a document whose style has none, at rows of
    /// 26 and later.
    pub(crate) section_fill: bool,
    pub(crate) section_fill_color: [u8; 4],
    /// Items 7019 and 7020, at rows of 27.
    pub(crate) hatch: &'a RenderHatch,
    /// Item 7019 as it is written, in place of `hatch`.
    pub(crate) hatch_item: Option<&'a str>,
    /// `hasTexture` of the item written from `hatch`.
    pub(crate) hatch_texture: &'a str,
    pub(crate) default_fill_style: bool,
}

/// A style document (§16.14, §16.10): one `<sty:item>` per setting in
/// ascending id, the watermark list as item 5001, and the items the 2026
/// document adds beyond the rendering-option table at their constant
/// values. With `view` `None` the document holds the style's own settings
/// alone, as the modified flag compares them. The color items named in
/// `old_colours` take variant type 5. `own` says which items a document read
/// at this row keeps, whatever the row holds.
#[allow(clippy::too_many_arguments)]
pub(crate) fn style_xml(
    row: &Row,
    name: &str,
    desc: &str,
    ro: &RenderingOptions,
    watermarks: &[WatermarkEntry<'_>],
    extra: &[crate::StyleItem],
    strokes: Option<&crate::Strokes>,
    view: Option<ViewSettings<'_>>,
    old_colours: Option<&BTreeSet<u32>>,
    own: OwnItems<'_>,
) -> String {
    let holds = |id: u32| own.holds(id, row.style_item(id) != Held::No);
    // (id, variant type, text)
    let mut items: Vec<(u32, u32, String)> = Vec::new();
    for (field, value) in RO_FIELDS.iter().zip(ro.values()) {
        let (Some(id), Some(v)) = (field.item, value.1) else {
            continue;
        };
        let (ty, text) = ro_item(field.kind, v);
        let text = match (id, ro.edges_mode.filter(|_| ro.edges)) {
            (1000, Some(m)) => (m as i32).to_string(),
            _ => text,
        };
        items.push((id, ty, text));
    }
    // The items the style keeps as they are, then those with no
    // rendering-option field at the values every file holds.
    let mut have: std::collections::HashSet<u32> = items.iter().map(|i| i.0).collect();
    for x in extra {
        if !have.insert(x.id) {
            continue;
        }
        let (ty, text) = value_item(&x.value);
        items.push((x.id, ty, text));
    }
    if let Some(v) = view {
        if row.since((26, 0, 0)) {
            let fill = [
                (7015, RoKind::Bool, RoValue::Bool(v.section_fill)),
                (7016, RoKind::Rgba, RoValue::Rgba(v.section_fill_color)),
            ];
            for (id, kind, value) in fill {
                if have.insert(id) {
                    let (ty, text) = ro_item(kind, value);
                    items.push((id, ty, text));
                }
            }
        }
        // The view's, not the style's (`corpus/2027/j-sec-defaultfill.skp`).
        items.retain(|i| i.0 != 7020);
        have.insert(7020);
        let (ty, text) = ro_item(RoKind::Bool, RoValue::Bool(v.default_fill_style));
        items.push((7020, ty, text));
    }
    for (id, ty, text) in STYLE_CONSTANTS
        .into_iter()
        .chain(crate::builds::STYLE_CONSTANTS_BEFORE_26)
    {
        if own.holds(id, row.style_item(id) == Held::Required) && have.insert(id) {
            items.push((id, ty, text.to_string()));
        }
    }
    // Every style document holds item 7010, off where the style has none:
    // it then shows nothing hidden.
    if have.insert(7010) {
        let (ty, text) = ro_item(RoKind::Bool, RoValue::Bool(false));
        items.push((7010, ty, text));
    }
    items.retain(|i| holds(i.0));
    items.sort_by_key(|i| i.0);
    for (id, ty, _) in &mut items {
        if *ty == 4 && old_colours.is_some_and(|c| c.contains(id)) {
            *ty = 5;
        }
    }
    let mut out = String::new();
    out.push_str("<?xml version=\"1.0\" encoding=\"UTF-8\" standalone=\"no\" ?>\n");
    out.push_str("<styleDocument xmlns=\"http://sketchup.google.com/schemas/sketchup/1.0/style\" xmlns:sty=\"http://sketchup.google.com/schemas/sketchup/1.0/style\">\n");
    out.push_str(&format!(
        "  <sty:style xmlns:t=\"http://sketchup.google.com/schemas/1.0/types\" name=\"{}\" desc=\"{}\">\n",
        esc(name),
        esc(desc)
    ));
    let mut wrote_5001 = watermarks.is_empty() && !own.holds(5001, true);
    let mut wrote_strokes = strokes.is_none();
    let mut hatch = view.filter(|_| holds(7019));
    for (id, ty, text) in &items {
        if *id > crate::stream_file::ITEM_STROKES && !wrote_strokes {
            if let Some(s) = strokes {
                out.push_str(&strokes_item(row, s));
            }
            wrote_strokes = true;
        }
        if *id > 5001 && !wrote_5001 {
            out.push_str(&watermark_item(row, watermarks, own));
            wrote_5001 = true;
        }
        if *id > 7019 {
            if let Some(v) = hatch.take() {
                match v.hatch_item {
                    Some(item) => out.push_str(item),
                    None => out.push_str(&hatch_item(v.hatch, v.hatch_texture)),
                }
            }
        }
        out.push_str(&format!(
            "    <sty:item id=\"{id}\">\n      <t:variant type=\"{ty}\">{text}</t:variant>\n    </sty:item>\n"
        ));
    }
    if !wrote_strokes {
        if let Some(s) = strokes {
            out.push_str(&strokes_item(row, s));
        }
    }
    if !wrote_5001 {
        out.push_str(&watermark_item(row, watermarks, own));
    }
    out.push_str("  </sty:style>\n</styleDocument>\n");
    out
}

/// Item 7019: the hatch of the section fill, the text form of `0x7388`
/// (§16.22; `corpus/2027/n-base.skp`, `corpus/2027/g-render-hatch.skp`).
fn hatch_item(h: &RenderHatch, has_texture: &str) -> String {
    let has_texture = esc(has_texture);
    let pattern = if h.lines.is_empty() {
        " hasPat=\"0\"".to_string()
    } else {
        format!(
            " hasPat=\"1\" patName=\"{}\" patData=\"{}\"",
            esc(&h.pat_name),
            base64(&pattern_bytes(&h.lines))
        )
    };
    format!(
        "    <sty:item id=\"7019\">\n      <t:variant type=\"13\" xmlns:n1=\"http://sketchup.com/schemas/sketchup/1.0/hatchpattern\">\n        <n1:hatch_pattern_settings colorRed=\"{}\" colorGreen=\"{}\" colorBlue=\"{}\" hasTexture=\"{has_texture}\" xScale=\"{}\" yScale=\"{}\" rotationAngle=\"{}\"{pattern}/>\n      </t:variant>\n    </sty:item>\n",
        h.color[0], h.color[1], h.color[2], h.x_scale, h.y_scale, h.rotation,
    )
}

/// The archive file name of a sketchy-edge style's `k`-th stroke image
/// (§16.14): `Stroke_<variant>_<length>.png`, the variants of the first
/// length first.
pub(crate) fn stroke_file(st: &crate::Strokes, k: usize) -> String {
    let variants = st.variants.max(1) as usize;
    let length = st.lengths.get(k / variants).copied().unwrap_or(0);
    format!("Stroke_{}_{length}.png", k % variants)
}

/// The first build whose watermarks hold `fittingType` and `stretchType`
/// and whose stroke images hold `file_name`.
pub(crate) const FITTING_SINCE: (u32, u32, u32) = (25, 0, 634);

/// Item 1013: a sketchy-edge style's strokes, `<nprEdge>` with its
/// lengths and images (§16.14).
fn strokes_item(row: &Row, st: &crate::Strokes) -> String {
    let mut s = String::new();
    s.push_str("    <sty:item id=\"1013\">\n      <t:variant type=\"13\" xmlns:n0=\"http://sketchup.google.com/schemas/sketchup/1.0/npr\">\n");
    s.push_str(&format!(
        "        <n0:nprEdge dropoutLength=\"{}\" fadeFactor=\"{}\" width=\"{}\" useHalo=\"{}\" haloLength=\"{}\" numProtos=\"{}\">\n",
        g17(st.dropout_length),
        g17(st.fade_factor),
        st.width,
        st.halo as u8,
        st.halo_length,
        st.variants
    ));
    s.push_str("          <n0:lengths>\n");
    for l in &st.lengths {
        s.push_str(&format!("            <n0:length>{l}</n0:length>\n"));
    }
    s.push_str("          </n0:lengths>\n          <n0:images>\n");
    for k in 0..st.images.len() {
        let f = stroke_file(st, k);
        let file_name = if row.since(FITTING_SINCE) {
            format!(" file_name=\"{f}\"")
        } else {
            String::new()
        };
        s.push_str(&format!(
            "            <n0:image id=\"{}\" path=\"./{f}\"{file_name}/>\n",
            k + 1
        ));
    }
    s.push_str(
        "          </n0:images>\n        </n0:nprEdge>\n      </t:variant>\n    </sty:item>\n",
    );
    s
}

/// A watermark of a style document with the time to write, its image's archive path, the
/// `file_name` carried for it (without one the entry name is written),
/// its image's `id` and its `info_found`.
pub(crate) type WatermarkEntry<'a> = (Watermark, String, Option<&'a str>, u32, &'a str);

/// Item 5001: the watermark list, backgrounds before the `<MODEL SPACE>`
/// separator and overlays after it.
fn watermark_item(row: &Row, watermarks: &[WatermarkEntry<'_>], own: OwnItems<'_>) -> String {
    let mut s = String::new();
    s.push_str("    <sty:item id=\"5001\">\n      <t:variant type=\"13\" xmlns:n0=\"http://sketchup.google.com/schemas/sketchup/1.0/wmlist\">\n");
    // A style without watermarks holds an empty list, without the
    // `<MODEL SPACE>` separator (`corpus/2027/n-base.skp`).
    if watermarks.is_empty() {
        s.push_str("        <n0:wmlist count=\"0\"/>\n      </t:variant>\n    </sty:item>\n");
        return s;
    }
    s.push_str(&format!(
        "        <n0:wmlist count=\"{}\">\n          <n0:screenimages>\n",
        watermarks.len() + 1
    ));
    let image = |(w, path, file, id, info_found): &WatermarkEntry<'_>| {
        let info_found = esc(info_found);
        let file = file.unwrap_or_else(|| path.rsplit('/').next().unwrap_or(path));
        let (fitting, stretch) = fitting_of(w);
        let types = if own.fitting(row.since(FITTING_SINCE)) {
            format!(" fittingType=\"{fitting}\" stretchType=\"{stretch}\"")
        } else {
            String::new()
        };
        let file = if row.since(WORKFLOW_SINCE) {
            format!(" file_name=\"{}\"", esc(file))
        } else {
            String::new()
        };
        format!(
            "            <n0:screenimage name=\"{}\" info_found=\"{info_found}\" info_filename=\"{}\" info_time=\"{}\" position=\"{}\" tiled=\"{}\" stretched=\"{}\" maintainAR=\"{}\"{types} background=\"{}\" intensForAlpha=\"{}\" alphaScale=\"{}\" scale=\"{}\">\n\
             \x20             <n0:images>\n\
             \x20               <n0:image id=\"{id}\" path=\"{}\"{file}/>\n\
             \x20             </n0:images>\n\
             \x20           </n0:screenimage>\n",
            esc(&w.name),
            esc(&w.source_file),
            w.time,
            w.position,
            w.tiled as u8,
            w.stretched as u8,
            w.keep_aspect_ratio as u8,
            w.background as u8,
            w.mask as u8,
            g17(w.blend),
            g17(w.scale),
            esc(path),
        )
    };
    for entry in watermarks.iter().filter(|e| e.0.background) {
        s.push_str(&image(entry));
    }
    s.push_str("            <n0:screenimage name=\"&lt;MODEL SPACE&gt;\"/>\n");
    for entry in watermarks.iter().filter(|e| !e.0.background) {
        s.push_str(&image(entry));
    }
    s.push_str(
        "          </n0:screenimages>\n        </n0:wmlist>\n      </t:variant>\n    </sty:item>\n",
    );
    s
}

/// The 2026 fitting type (0 tiled, 1 stretched, 2 positioned) and stretch
/// type (1 = stretched with its aspect ratio kept) of a watermark
/// (§16.14).
pub(crate) fn fitting_of(w: &Watermark) -> (u32, u32) {
    let fitting = if w.tiled {
        0
    } else if w.stretched {
        1
    } else {
        2
    };
    (fitting, w.keep_aspect_ratio as u32)
}

pub(crate) fn now_secs() -> u32 {
    crate::env::now_secs()
}

// ---------------------------------------------------------------- PNG

/// A small opaque PNG (`w`×`h`, one flat RGB color): a CRC-32 and a
/// zlib-wrapped DEFLATE stream, both already here. Stands in for the
/// thumbnails SketchUp renders.
pub(crate) fn flat_png(w: u32, h: u32, rgb: [u8; 3]) -> Vec<u8> {
    let mut row = vec![0u8]; // filter: none
    for _ in 0..w {
        row.extend(rgb);
    }
    let mut raw = Vec::with_capacity(row.len() * h as usize);
    for _ in 0..h {
        raw.extend_from_slice(&row);
    }
    let deflate = crate::deflate::compress(&raw, 1);
    let mut idat = vec![0x78, 0x01];
    idat.extend(deflate);
    idat.extend(adler32(&raw).to_be_bytes());
    let mut ihdr = Vec::new();
    ihdr.extend(w.to_be_bytes());
    ihdr.extend(h.to_be_bytes());
    ihdr.extend([8, 2, 0, 0, 0]); // 8-bit RGB, no interlace
    let mut png = b"\x89PNG\r\n\x1a\n".to_vec();
    for (kind, body) in [
        (b"IHDR", &ihdr[..]),
        (b"IDAT", &idat[..]),
        (b"IEND", &[][..]),
    ] {
        png.extend((body.len() as u32).to_be_bytes());
        let mut chunk = kind.to_vec();
        chunk.extend_from_slice(body);
        png.extend_from_slice(&chunk);
        png.extend(crate::zip::crc32(&chunk).to_be_bytes());
    }
    png
}

fn adler32(data: &[u8]) -> u32 {
    let (mut a, mut b) = (1u32, 0u32);
    for &x in data {
        a = (a + x as u32) % 65521;
        b = (b + a) % 65521;
    }
    (b << 16) | a
}

/// The format of an image, as its first bytes tell it: the type a 2017
/// image object and a `0x2329` record carry (§8.2) and the extension of
/// a file of the format. The types are 1 JPEG, 2 BMP, 3 TIFF, 4 PNG,
/// 5 GIF (candidate: one file outside the corpus) and 7 TGA, which has no
/// signature and is known by its header's fields. `None` for bytes that
/// tell no format.
#[cfg_attr(
    not(test),
    deny(
        clippy::indexing_slicing,
        clippy::arithmetic_side_effects,
        clippy::cast_possible_truncation,
        clippy::cast_sign_loss,
        clippy::string_slice
    )
)]
pub(crate) fn known_image_format(bytes: &[u8]) -> Option<(u32, &'static str)> {
    let tga = || {
        // No identifier, no colour map, true colour (plain or packed),
        // 24 or 32 bits a pixel.
        bytes.len() > 18
            && matches!(bytes, [0, 0, 2 | 10, ..])
            && matches!(bytes.get(16), Some(24 | 32))
    };
    Some(if bytes.starts_with(b"\x89PNG") {
        (4, "png")
    } else if bytes.starts_with(b"\xff\xd8\xff") {
        (1, "jpg")
    } else if bytes.starts_with(b"II*\x00") || bytes.starts_with(b"MM\x00*") {
        (3, "tif")
    } else if bytes.starts_with(b"GIF87a") || bytes.starts_with(b"GIF89a") {
        (5, "gif")
    } else if bytes.starts_with(b"BM") {
        (2, "bmp")
    } else if tga() {
        (7, "tga")
    } else {
        return None;
    })
}

/// The format an archive-container file is written with: that of
/// [`known_image_format`], an image of no known format being taken for a
/// JPEG, which a write says ([`unknown_format_note`]). A GIF is written as a
/// JPEG too, as SketchUp writes one (§8.2).
#[cfg_attr(
    not(test),
    deny(
        clippy::indexing_slicing,
        clippy::arithmetic_side_effects,
        clippy::cast_possible_truncation,
        clippy::cast_sign_loss,
        clippy::string_slice
    )
)]
pub(crate) fn image_format(bytes: &[u8]) -> (u32, &'static str) {
    known_image_format(bytes)
        .filter(|f| f.0 != 5)
        .unwrap_or((1, "jpg"))
}

/// The note of a write that took `count` images for JPEGs for want of a
/// format their first bytes tell.
pub(crate) fn unknown_format_note(count: usize) -> crate::Note {
    crate::Note::counted(
        crate::NoteKind::UnknownImageFormat,
        count,
        format!("{count} images whose first bytes tell no known format are written as JPEGs"),
    )
}

#[cfg_attr(
    not(test),
    deny(
        clippy::indexing_slicing,
        clippy::arithmetic_side_effects,
        clippy::cast_possible_truncation,
        clippy::cast_sign_loss,
        clippy::string_slice
    )
)]
pub(crate) fn image_type(bytes: &[u8]) -> u32 {
    image_format(bytes).0
}

#[cfg_attr(
    not(test),
    deny(
        clippy::indexing_slicing,
        clippy::arithmetic_side_effects,
        clippy::cast_possible_truncation,
        clippy::cast_sign_loss,
        clippy::string_slice
    )
)]
pub(crate) fn image_ext(bytes: &[u8]) -> &'static str {
    image_format(bytes).1
}

// ---------------------------------------------------------------- meta.dat

/// `meta/meta.dat` of the build `row`; `previews` are the bytes of the
/// model thumbnail and preview entries, whose kind it declares. An empty `history` writes the
/// history of a model converted from a stream-container file and saved once;
/// otherwise the history is carried and this save is recorded as SketchUp
/// does: the last entry's time is updated when it names the writing
/// application, else an entry is appended. A build the table does not list
/// (`unlisted`: its label) keeps its history as read: a stand-in row's
/// application or build number would record a save that did not happen.
#[allow(clippy::too_many_arguments)]
pub(crate) fn meta_dat(
    guid: &[u8; 16],
    unit_name: &str,
    temp_name: &str,
    when: u32,
    row: &crate::builds::Row,
    unlisted: Option<&str>,
    history: &[crate::SaveEntry],
    carried: &Carried,
    [thumbnail, preview]: [&[u8]; 2],
) -> Vec<u8> {
    use crate::builds::{HISTORY_BUILD, META_79};
    // Type 1 is a JPEG, with its quality; type 4 a PNG.
    let image = |tag: u16, path: &str, bytes: &[u8]| {
        let jpeg = bytes.starts_with(&[0xFF, 0xD8, 0xFF]);
        let mut kids = vec![
            Record::u32(0x2329, if jpeg { 1 } else { 4 }),
            Record::string(0x232A, path),
        ];
        if jpeg {
            // Candidate: the quality held by the five {25.0.634} saves with
            // a JPEG preview, a3237a8d9887, 8e3af22b04c3, 6c67bbbfc922,
            // a1df89629111 and 4911b619fd8e
            // (corpus/saves-2021-2025.sha256).
            let class = format!("constant {tag:#06x}/0x2328/0x232c");
            kids.push(Record::leaf(0x232C, constants::archive_bytes(&class)));
        }
        Record::kids(tag, vec![Record::kids(0x2328, kids)])
    };
    let entry = |app: &str, time: u32, build: u64| crate::SaveEntry {
        app: app.to_string(),
        time,
        build,
    };
    let label = unlisted.unwrap_or(row.label);
    let as_read = unlisted.is_some();
    let app = row.app_of(label);
    let this_save = entry(&app, when, row.build_word.unwrap_or(0));
    let mut entries = history.to_vec();
    // Whether the last entry is this save's own, with its build's number.
    let mut appended = true;
    if as_read {
        appended = false;
    } else if entries.is_empty() {
        entries.push(entry("Pre SU 2021", when, 0));
        entries.push(this_save);
    } else {
        match entries.last_mut() {
            Some(last) if last.app == this_save.app => {
                last.time = when;
                appended = false;
            }
            _ => entries.push(this_save),
        }
    }
    let own = appended.then(|| entries.len() - 1);
    // The two platforms give an application different numbers
    // (`history::number`) and a row does not name one, so a model read from
    // a desktop build keeps those it holds when written at that build.
    let keeps_numbers = as_read || (!row.web && carried.values.at_own_row());
    // A saved path is not known: 2021 to 2025 take it empty.
    let path = if row.major_minor().0 <= 25 {
        String::new()
    } else {
        format!("/tmp/{temp_name}.skp")
    };
    let history = entries
        .iter()
        .enumerate()
        .map(|(i, e)| {
            let mut kids = vec![Record::string(0x00CB, &e.app), Record::u32(0x00CC, e.time)];
            // An entry kept as read has a number where it was read with one.
            let numbered = !as_read || !carried.had_no_number(i);
            if row.has(HISTORY_BUILD) && numbered {
                let kept = keeps_numbers && i < history.len() && !carried.had_no_number(i);
                let number = if own == Some(i) || as_read || kept {
                    e.build
                } else {
                    // The first entry of a converted model is new: it had
                    // no number.
                    let source =
                        (i < history.len() && !carried.had_no_number(i)).then_some(e.build);
                    crate::history::number(&e.app, source, row.web, row.major_minor().0)
                };
                kids.push(Record::leaf(0x00CD, number.to_le_bytes().to_vec()));
            }
            Record::kids(0x00CA, kids)
        })
        .collect();
    let meta_string = |i: usize| {
        const TAGS: [u16; 4] = [0x006A, 0x006B, 0x006C, 0x006E];
        Record::leaf(TAGS[i], carried.meta_strings()[i].clone())
    };
    let mut kids = vec![
        Record::string(0x0075, label),
        Record::u16(0x0076, row.m76),
        Record::u16(0x0077, carried.values.meta_77().unwrap_or(row.m77)),
        Record::leaf(0x0073, constants::archive_bytes("constant 0x0064/0x0073")),
        Record::u16(0x0074, row.revision),
        Record::leaf(0x0066, guid.to_vec()),
        image(0x0067, "meta/model_thumbnail.png", thumbnail),
        image(0x0068, "meta/preview_thumbnail.png", preview),
        Record::leaf(0x0069, constants::archive_bytes("constant 0x0064/0x0069")),
        meta_string(0),
        meta_string(1),
        meta_string(2),
        meta_string(3),
        Record::leaf(0x0071, constants::archive_bytes("constant 0x0064/0x0071")),
    ];
    if row.has(META_79) {
        kids.push(Record::leaf(
            0x0079,
            constants::archive_bytes("constant 0x0064/0x0079"),
        ));
    }
    kids.extend([
        Record::leaf(0x0072, constants::archive_bytes("constant 0x0064/0x0072")),
        Record::string(0x006D, unit_name),
        Record::u8(0x0070, carried.values.meta_70().unwrap_or(row.m70)),
        Record::string(0x006F, &path),
        Record::kids(
            0x0078,
            vec![Record::kids(0x00C8, vec![Record::kids(0x00C9, history)])],
        ),
    ]);
    Record::kids(0x0064, kids).to_bytes()
}

/// An environment's `environment.xml`: the attributes in the order
/// SketchUp writes them, then the `ibl_image` element.
pub(crate) fn environment_xml(e: &crate::Environment) -> String {
    let f32t = |v: f32| g_digits(v as f64, 8);
    let mut a = format!(
        "name=\"{}\" description=\"{}\" ibl_enabled=\"{}\" rotation_angle=\"{}\" skybox_enabled=\"{}\" skybox_gain=\"{}\" reflection_gain=\"{}\" shadow_light_enabled=\"{}\" shadow_light_positionX=\"{}\" shadow_light_positionY=\"{}\" ibl_filename=\"{}\"",
        esc(&e.name),
        esc(&e.description),
        e.ibl_enabled as u8,
        f32t(e.rotation_angle),
        e.skybox_enabled as u8,
        f32t(e.skybox_gain),
        f32t(e.reflection_gain),
        e.shadow_light_enabled as u8,
        f32t(e.shadow_light_position[0]),
        f32t(e.shadow_light_position[1]),
        esc(&e.ibl_filename),
    );
    for (k, v) in &e.other_attrs {
        a.push_str(&format!(" {k}=\"{}\"", esc(v)));
    }
    format!(
        "<?xml version=\"1.0\" encoding=\"UTF-8\" standalone=\"no\" ?>\n<environmentDocument xmlns=\"http://sketchup.com/schemas/sketchup/1.0/environment\" xmlns:env=\"http://sketchup.com/schemas/sketchup/1.0/environment\">\n  <env:environment {a}>\n    <ibl_image id=\"{}\" path=\"{}\" file_name=\"{}\"/>\n  </env:environment>\n</environmentDocument>\n",
        e.image.id,
        esc(&e.image.path),
        esc(&e.image.file_name)
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn g17_matches_c() {
        assert_eq!(g17(0.65), "0.65000000000000002");
        assert_eq!(g17(1.0), "1");
        assert_eq!(g17(0.8), "0.80000000000000004");
        assert_eq!(g17(0.1845), "0.1845");
        assert_eq!(g17(120.0), "120");
        assert_eq!(g17(0.0), "0");
        assert_eq!(g17(-7.0), "-7");
        assert_eq!(g17(1e-5), "1.0000000000000001e-05");
        assert_eq!(g17(f64::NAN), "nan");
        assert_eq!(g17(f64::INFINITY), "inf");
        assert_eq!(g17(f64::NEG_INFINITY), "-inf");
        assert_eq!(g_digits(0.8f32 as f64, 8), "0.80000001");
        assert_eq!(g_digits(2.5, 8), "2.5");
        assert_eq!(g_digits(10.0, 8), "10");
    }

    #[test]
    fn esc_keeps_xml_well_formed() {
        assert_eq!(
            esc("a<b>&\"c\"'d'"),
            "a&lt;b&gt;&amp;&quot;c&quot;&apos;d&apos;"
        );
        // Characters XML 1.0 cannot carry are dropped; the three whitespace
        // controls and U+007F to U+009F stay.
        assert_eq!(esc("x\u{1}y\u{7f}\tz\n"), "xy\u{7f}\tz\n");
        assert_eq!(esc("a\u{fffe}b\u{ffff}c"), "abc");
        assert_eq!(esc_attr("p\nq\tr\rs"), "p&#10;q&#9;r&#13;s");
    }

    #[test]
    fn png_is_well_formed() {
        let p = flat_png(4, 3, [200, 200, 200]);
        assert!(p.starts_with(b"\x89PNG"));
        assert!(p.ends_with(&[0xAE, 0x42, 0x60, 0x82])); // IEND crc
                                                         // The IDAT inflates back to the raw scanlines.
        let idat_at = p.windows(4).position(|w| w == b"IDAT").unwrap();
        let len = u32::from_be_bytes(p[idat_at - 4..idat_at].try_into().unwrap()) as usize;
        let z = &p[idat_at + 4..idat_at + 4 + len];
        let mut out = vec![0u8; 4 * 3 * 3 + 3];
        let n = miniz_oxide::inflate::decompress_slice_iter_to_slice(
            &mut out,
            std::iter::once(&z[2..z.len() - 4]),
            false,
            true,
        )
        .unwrap();
        assert_eq!(n, 3 * (1 + 12));
    }

    #[test]
    fn meta_dat_parses_as_records() {
        let row = crate::Build::of_revision(crate::Revision::R17).row();
        let m = meta_dat(
            &[7u8; 16],
            "Inches",
            "x",
            1,
            row,
            None,
            &[],
            &Carried::default(),
            [&[], &[]],
        );
        let mut notes = Vec::new();
        let r = Record::parse_model_dat(&m, &mut notes).unwrap();
        assert_eq!(r.tag, 0x64);
    }
}

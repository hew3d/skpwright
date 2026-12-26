//! What the reading commands print: `id` and `model`.

use std::io::Write;

/// A line on the command's output. A closed pipe ends the output, not
/// the program.
macro_rules! outln {
    ($out:expr, $($arg:tt)*) => {{
        let _ = writeln!($out, $($arg)*);
    }};
}

/// What `id` prints: the header's identification, which works on any
/// `.skp` file, readable here or not.
pub(crate) fn id(data: &[u8], out: &mut dyn Write) -> Result<(), String> {
    // Header-only identification first: `id` must say WHAT a file is even
    // when the container is one this crate cannot read.
    let Some((version, guid)) = skpwright::unstable::header_info(data) else {
        return Err("malformed .skp header".into());
    };
    outln!(out, "version   {version}");
    if let Some(guid) = guid {
        outln!(out, "model     {guid}");
    }
    match skpwright::detect_container(data) {
        skpwright::Container::Stream => {
            if skpwright::unstable::is_8bit_form(data) {
                // The inventory scan knows the UTF-16 string form only.
                outln!(out, "classes   not counted (8-bit string form)");
            } else {
                let classes = skpwright::unstable::inventory(data)
                    .map(|v| v.len())
                    .unwrap_or(0);
                outln!(out, "classes   {classes}");
            }
            let release = skpwright::Release::of_version(&version)
                .filter(|r| r.container() == skpwright::Container::Stream);
            if let Some(r) = release {
                let held = if r.grammar() {
                    "read and written"
                } else {
                    "not read as a model"
                };
                outln!(out, "release   {} ({held})", r.name());
            }
        }
        skpwright::Container::Archive => {
            outln!(
                out,
                "container SketchUp 2026 (ZIP archive, model.dat record tree)"
            );
            let release = skpwright::Release::of_version(&version)
                .filter(|r| r.container() == skpwright::Container::Archive);
            if let Some(r) = release {
                outln!(out, "release   {} (read and written)", r.name());
            }
        }
        _ => {
            outln!(out, "container unknown — id only; not readable here");
        }
    }
    Ok(())
}

/// The summary `model` prints.
pub(crate) fn summary(
    path: &str,
    m: &skpwright::unstable::raw::RawModel,
    data: &[u8],
    out: &mut dyn Write,
) {
    let name = std::path::Path::new(path)
        .file_name()
        .map(|s| s.to_string_lossy().into_owned())
        .unwrap_or_else(|| path.to_string());
    outln!(out, "== {name} ==  version {}", m.version);
    if skpwright::detect_container(data) == skpwright::Container::Archive {
        // Geometry offsets below are positions in the archive's model.dat.
        outln!(
            out,
            "container: SketchUp 2026 (ZIP archive, model.dat record tree)"
        );
        if let Some(r) = m.revision() {
            outln!(out, "revision: {r}");
        }
    } else {
        outln!(
            out,
            "inventory: {} classes",
            skpwright::unstable::inventory(data)
                .map(|v| v.len())
                .unwrap_or(0)
        );
    }
    // Which walk served the file (SKP_FORMAT §4s) — never silent.
    for d in &m.diagnostics {
        match d {
            skpwright::Diagnostic::WholeFile => {
                outln!(out, "read: whole file, record by record");
            }
            skpwright::Diagnostic::WholeFileRefused { detail } => {
                outln!(out, "read: not by the grammar ({detail})");
            }
            skpwright::Diagnostic::ContinuousWalk { base } => {
                outln!(
                    out,
                    "walk: continuous single-archive (base {base} pre-model slots)"
                );
            }
            skpwright::Diagnostic::ContinuousFallback { stage, at, detail } => {
                outln!(
                    out,
                    "walk: byte-scan fallback (continuous attempt died in {stage} @0x{at:x}: {detail})"
                );
            }
            skpwright::Diagnostic::PadSlotBound { slot, class } => {
                outln!(out, "  pad slot {slot} bound -> {class}");
            }
            skpwright::Diagnostic::NewerRevision {
                revision,
                read_as,
                unknown_records,
            } => {
                // Everything known was read; only the records this crate
                // does not know are skipped, so this is a note, and a
                // warning only when something was skipped.
                let level = if *unknown_records == 0 {
                    "note"
                } else {
                    "warning"
                };
                outln!(out, "{level}: revision {revision} is newer than any known; read as {read_as} ({unknown_records} unknown records skipped)");
            }
            skpwright::Diagnostic::SlackAfterLastRecord { at, len } => {
                outln!(
                    out,
                    "note: {len} bytes after the last record, from 0x{at:x}, are kept as read"
                );
            }
            skpwright::Diagnostic::UnknownCodePage { at, bytes } => {
                outln!(
                    out,
                    "note: {bytes} string bytes of 0x80 and above, the first at 0x{at:x}, have an unknown code page and are kept as read"
                );
            }
            skpwright::Diagnostic::UnreadValue { at, bytes } => {
                outln!(
                    out,
                    "note: an attribute value of {bytes} bytes at 0x{at:x} is, or holds, a value of a type that is not read; it reads as nil, and a rebuilt 2026 write holds nil"
                );
            }
            skpwright::Diagnostic::UnusualValue { class, at, count } => {
                let (values, are, they) = match count {
                    1 => ("value", "is", "it is"),
                    _ => ("values", "are", "they are"),
                };
                // One of an XML document or of `meta.dat` has no offset.
                let place = match (at, count) {
                    (0, _) => String::new(),
                    (_, 1) => format!(" at 0x{at:x}"),
                    _ => format!(", the first at 0x{at:x},"),
                };
                outln!(
                    out,
                    "note: {count} {values} of {class}{place} {are} not the one a file commonly holds; {they} kept as read"
                );
            }
            skpwright::Diagnostic::MalformedMeta { detail } => {
                outln!(out, "note: {detail}");
            }
            skpwright::Diagnostic::RevisionMismatch { meta, header } => {
                outln!(
                    out,
                    "note: the header's revision byte is {header}, meta.dat's revision {meta}"
                );
            }
            skpwright::Diagnostic::EarlierCopy { len } => {
                outln!(
                    out,
                    "note: the file holds an earlier copy of itself ({len} bytes), which is ignored"
                );
            }
            skpwright::Diagnostic::MaterialLinkFallback {
                declared,
                extracted,
            } => {
                outln!(out, "  material slot arithmetic fell back to suffix alignment (declared {declared}, extracted {extracted})");
            }
            _ => {}
        }
    }
    // Phase 0.4: anomalies are never silent. Desync diagnostics are loud;
    // informational run-filtering is summarized in one line.
    let desync: Vec<_> = m.diagnostics.iter().filter(|d| d.is_desync()).collect();
    if !desync.is_empty() {
        outln!(out, "DIAGNOSTICS: {} desync event(s):", desync.len());
        for d in desync.iter().take(8) {
            outln!(out, "  {d:?}");
        }
        if desync.len() > 8 {
            outln!(out, "  … {} more", desync.len() - 8);
        }
    }
    let filtered = m
        .diagnostics
        .iter()
        .filter(|d| matches!(d, skpwright::Diagnostic::RunFiltered { .. }))
        .count();
    if filtered > 0 {
        outln!(
            out,
            "note: {filtered} candidate run(s) filtered (degenerate/low-confidence)"
        );
    }
    if !m.definitions.is_empty() {
        let names: Vec<_> = m
            .definitions
            .iter()
            .map(|d| format!("{:?}", d.name))
            .collect();
        outln!(out, "definitions: {}", names.join(", "));
    }
    for i in &m.instances {
        let kind = match i.is_group {
            Some(true) => "group",
            Some(false) => "component",
            None => "instance",
        };
        match i.name.as_deref() {
            Some(n) if !n.is_empty() => outln!(
                out,
                "  {kind}: {n:?} places {:?} @ T={:?} m",
                i.definition,
                i.translation_m
            ),
            _ => outln!(
                out,
                "  {kind}: {:?} @ T={:?} m",
                i.definition,
                i.translation_m
            ),
        }
    }
    for r in &m.geometry {
        let t = &r.topology;
        outln!(
            out,
            "  geometry @0x{:x}: {}V {}E {}F {}L {}EU {}C  (back-refs {}/{})",
            r.start,
            t.vertices,
            t.edges,
            t.faces,
            t.loops,
            t.edge_uses,
            t.curves,
            r.resolved.0,
            r.resolved.1
        );
    }
    if !m.materials.is_empty() {
        outln!(out, "materials: {}", m.materials.len());
        for mat in &m.materials {
            match mat {
                skpwright::unstable::raw::Material::Solid {
                    name,
                    rgba,
                    opacity,
                    ..
                } => {
                    outln!(out, "  {name:?} solid rgba={rgba:?} opacity={opacity}");
                }
                skpwright::unstable::raw::Material::Textured {
                    name,
                    texture,
                    image_bytes: _,
                    avg_rgba: _,
                    jpeg_quality: _,
                    applied_size_in,
                    opacity,
                    ..
                } => {
                    outln!(
                        out,
                        "  {name:?} textured texture={texture:?} size={applied_size_in:?} \
                         opacity={opacity}"
                    );
                }
            }
        }
    }
    if !m.layers.is_empty() {
        let names: Vec<_> = m.layers.iter().map(|l| l.name.clone()).collect();
        outln!(out, "layers: {names:?}");
    }
    if let Some(c) = &m.camera {
        outln!(
            out,
            "camera: eye {:?} target {:?} {} fov {:.1}",
            round3(c.eye_m),
            round3(c.target_m),
            if c.perspective {
                "perspective"
            } else {
                "parallel"
            },
            c.fov_deg
        );
    }
    if let Some(r) = &m.rendering {
        outln!(
            out,
            "rendering: face style {} edges {} profiles {} sky {} ground {} shadows {}",
            r.face_style,
            r.edges,
            r.profiles,
            r.sky,
            r.ground,
            m.shadows.as_ref().is_some_and(|s| s.displayed)
        );
    }
    if let Some(s) = &m.shadows {
        outln!(
            out,
            "shadows: {} {} ({:.4}, {:.4}) UTC{:+} light {} dark {}",
            s.city,
            s.country,
            s.latitude,
            s.longitude,
            s.tz_offset_h,
            s.light,
            s.dark
        );
    }
    outln!(
        out,
        "units: format {} unit {} precision {} snap {}",
        m.units.length_format,
        m.units.length_unit,
        m.units.length_precision,
        m.units.length_snap
    );
    if !m.styles.is_empty() {
        for (i, st) in m.styles.iter().enumerate() {
            outln!(
                out,
                "style {i}{}: {:?} watermarks {}",
                if Some(i) == m.active_style {
                    " (active)"
                } else {
                    ""
                },
                st.name,
                st.watermarks.len()
            );
        }
    }
    for sc in &m.scenes {
        outln!(
            out,
            "scene: {:?} saved {:#x}{}{}{}{}",
            sc.name,
            sc.saved.0,
            if sc.camera.is_some() { " camera" } else { "" },
            if sc.rendering.is_some() { " style" } else { "" },
            if sc.shadows.is_some() { " shadows" } else { "" },
            if sc.axes.is_some() { " axes" } else { "" },
        );
    }
    if !m.fonts.is_empty() || !m.texts.is_empty() || !m.dimensions.is_empty() {
        outln!(
            out,
            "annotations: {} fonts, {} texts, {} dimensions, {} radial dimensions",
            m.fonts.len(),
            m.texts.len(),
            m.dimensions.len(),
            m.radial_dimensions.len()
        );
    }
    if !m.guides.is_empty() {
        outln!(out, "guides: {}", m.guides.len());
    }
    let polylines: usize = m.geometry.iter().map(|r| r.polylines.len()).sum();
    if polylines > 0 {
        outln!(out, "3D polylines: {polylines}");
    }
    if !m.attributes.is_empty() {
        outln!(out, "attributes: {} key/values", m.attributes.len());
    }
    let kinds: Vec<_> = m.images.iter().map(|i| i.kind.clone()).collect();
    outln!(
        out,
        "images: {} embedded ({})",
        m.images.len(),
        kinds.join(", ")
    );
}

fn round3(v: [f64; 3]) -> [f64; 3] {
    v.map(|x| (x * 1e3).round() / 1e3)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A file that opens in the 8-bit string form: the document tag, a
    /// release 3 label and a model id, and nothing more.
    fn eight_bit_header() -> Vec<u8> {
        let mut d = b"\x0eSketchUp Model\x08{3.1.33}".to_vec();
        d.extend([0xAB; 16]);
        // An empty document name, the document id and the first class tag.
        d.extend([0, 0, 0, 0, 0, 0xFF, 0xFF]);
        d
    }

    fn text(f: impl FnOnce(&mut dyn Write)) -> String {
        let mut out = Vec::new();
        f(&mut out);
        String::from_utf8(out).unwrap()
    }

    #[test]
    fn id_does_not_count_the_classes_of_an_8_bit_file() {
        let d = eight_bit_header();
        let out = text(|o| id(&d, o).unwrap());
        assert!(
            out.contains("classes   not counted (8-bit string form)"),
            "{out}"
        );
    }

    #[test]
    fn model_prints_the_note_of_an_unknown_code_page() {
        let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../corpus/3/box.skp");
        let data = std::fs::read(dir).unwrap();
        let mut m = skpwright::unstable::raw::RawModel::parse(&data).unwrap();
        m.diagnostics
            .push(skpwright::Diagnostic::UnknownCodePage { at: 0x40, bytes: 3 });
        let out = text(|o| summary("x.skp", &m, &data, o));
        assert!(
            out.contains(
                "note: 3 string bytes of 0x80 and above, the first at 0x40, have an unknown code page"
            ),
            "{out}"
        );
        m.diagnostics
            .push(skpwright::Diagnostic::UnreadValue { at: 0x50, bytes: 9 });
        let out = text(|o| summary("x.skp", &m, &data, o));
        assert!(
            out.contains("note: an attribute value of 9 bytes at 0x50"),
            "{out}"
        );
        m.diagnostics.push(skpwright::Diagnostic::UnusualValue {
            class: "constant 0x01f4/0x0063".into(),
            at: 0x60,
            count: 2,
        });
        let out = text(|o| summary("x.skp", &m, &data, o));
        assert!(
            out.contains("note: 2 values of constant 0x01f4/0x0063, the first at 0x60"),
            "{out}"
        );
        // A value of an XML document or of `meta.dat` has no offset.
        m.diagnostics.push(skpwright::Diagnostic::UnusualValue {
            class: "constant material@type".into(),
            at: 0,
            count: 1,
        });
        let out = text(|o| summary("x.skp", &m, &data, o));
        assert!(
            out.contains("note: 1 value of constant material@type is not the one a file commonly holds; it is kept as read"),
            "{out}"
        );
    }
}

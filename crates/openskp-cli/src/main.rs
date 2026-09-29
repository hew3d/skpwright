//! `openskp` — command-line reader for SketchUp `.skp` files.
//!
//!   openskp id    <file>   header (version + model GUID) and class count
//!   openskp model <file>   human-readable decode summary
//!   openskp json  <file>   full model as JSON (stdout)
//!   openskp mesh  <file>   concrete mesh + composed scene as JSON (stdout)
//!   openskp convert <in> [<out>] [--to 2017|2026]
//!   openskp write <in> <out> [--2017]
//!   openskp verify <file.skp> [--records]
//!                          write the model as a 2026 file (a 2017 input
//!                          is converted)
//!   openskp copy  <in> <out> [--repack]
//!                          lossless 2026 round trip: the same bytes back;
//!                          --repack re-encodes every archive entry

use std::process::ExitCode;

fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().collect();
    if args.len() < 3 {
        eprintln!("usage: openskp <id|model|json|mesh> <file.skp> | openskp convert <in> [<out>] [--to 2017|2026] | openskp write <in> <out> [--2017] | openskp copy <in> <out> [--repack] | openskp verify <file.skp> [--records]");
        return ExitCode::FAILURE;
    }
    let (cmd, path) = (args[1].as_str(), args[2].as_str());
    if cmd == "copy" {
        return copy(path, &args[3..]);
    }
    if cmd == "convert" {
        return convert(path, &args[3..]);
    }
    if cmd == "verify" {
        return verify(path, &args[3..]);
    }
    if cmd == "write" {
        return write(path, &args[3..]);
    }
    let data = match std::fs::read(path) {
        Ok(d) => d,
        Err(e) => {
            eprintln!("openskp: cannot read {path}: {e}");
            return ExitCode::FAILURE;
        }
    };

    match cmd {
        "id" => id(&data),
        "json" => match openskp::Model::parse(&data) {
            Ok(m) => {
                println!("{}", m.to_json());
                ExitCode::SUCCESS
            }
            Err(e) => {
                eprintln!("openskp: {e}");
                ExitCode::FAILURE
            }
        },
        "mesh" => match openskp::Model::parse(&data) {
            Ok(m) => {
                println!("{}", m.mesh_json());
                ExitCode::SUCCESS
            }
            Err(e) => {
                eprintln!("openskp: {e}");
                ExitCode::FAILURE
            }
        },
        "model" => match openskp::Model::parse(&data) {
            Ok(m) => {
                summary(path, &m, &data);
                ExitCode::SUCCESS
            }
            Err(e) => {
                eprintln!("openskp: {e}");
                ExitCode::FAILURE
            }
        },
        other => {
            eprintln!("openskp: unknown command {other:?} (id|model|json|mesh|convert|write|copy|verify)");
            ExitCode::FAILURE
        }
    }
}

/// `convert <in> [<out>] [--to 2017|2026]`: write the file in the other
/// container — a 2026 file as a 2017 file, which SketchUp 2017 and later
/// open, and a 2017 file as a 2026 file — or in the one `--to` names.
/// Without `<out>` the result goes next to the input as
/// `<name>-2017.skp` or `<name>-2026.skp`.
fn convert(input: &str, rest: &[String]) -> ExitCode {
    const USAGE: &str = "usage: openskp convert <in.skp> [<out.skp>] [--to 2017|2026]";
    let (mut to, mut output) = (None, None);
    let mut args = rest.iter().map(String::as_str);
    while let Some(a) = args.next() {
        let value = match a.strip_prefix("--to") {
            Some("") => args.next(),
            Some(v) => v.strip_prefix('='),
            None if a.starts_with("--") => None,
            None if output.is_none() => {
                output = Some(a.to_string());
                continue;
            }
            None => None,
        };
        match value {
            Some("2017") if to.is_none() => to = Some(true),
            Some("2026") if to.is_none() => to = Some(false),
            _ => {
                eprintln!("{USAGE}");
                return ExitCode::FAILURE;
            }
        }
    }
    let model = match openskp::Model::read(input) {
        Ok(m) => m,
        Err(e) => {
            eprintln!("openskp: {input}: {e}");
            return ExitCode::FAILURE;
        }
    };
    let from = match model.container {
        openskp::Container::Zip => "2026",
        openskp::Container::Carchive2017 => "2017",
        openskp::Container::Unknown => "unknown",
    };
    let to_2017 = to.unwrap_or(model.container == openskp::Container::Zip);
    let target = if to_2017 { "2017" } else { "2026" };
    let output = output.unwrap_or_else(|| {
        let p = std::path::Path::new(input);
        let stem = p.file_stem().and_then(|s| s.to_str()).unwrap_or("model");
        p.with_file_name(format!("{stem}-{target}.skp"))
            .to_string_lossy()
            .into_owned()
    });
    let same = |a: &str, b: &str| match (std::fs::canonicalize(a), std::fs::canonicalize(b)) {
        (Ok(a), Ok(b)) => a == b,
        _ => false,
    };
    if same(input, &output) {
        eprintln!("openskp: {output} is the input; name another output");
        return ExitCode::FAILURE;
    }
    let written = if to_2017 {
        openskp::Document17::from_model(&model).and_then(|doc| {
            for n in doc.notes() {
                eprintln!("openskp: note: {n}");
            }
            doc.write_to(&output)
                .map_err(|e| openskp::Error(e.to_string()))
        })
    } else {
        model.write(&output)
    };
    match written {
        Ok(()) => {
            eprintln!("openskp: {input} ({from}) written as {output} ({target})");
            ExitCode::SUCCESS
        }
        Err(e) => {
            eprintln!("openskp: cannot write {output}: {e}");
            ExitCode::FAILURE
        }
    }
}

/// The one path and the flags among `rest`, in any order; `None` when a
/// flag is not one of `known`, or the path is missing or given twice.
fn arguments<'a>(rest: &'a [String], known: &[&str]) -> Option<(&'a str, Vec<&'a str>)> {
    let (flags, paths): (Vec<&str>, Vec<&str>) =
        rest.iter().map(String::as_str).partition(|a| a.starts_with("--"));
    if flags.iter().any(|f| !known.contains(f)) || paths.len() != 1 {
        return None;
    }
    Some((paths[0], flags))
}

/// `verify <file> [--records]`: hold a 2017 file to the whole grammar —
/// every record from the header to the last byte, reproduced through a
/// store map assigned anew — and, with `--records`, print the records.
fn verify(input: &str, rest: &[String]) -> ExitCode {
    let doc = match openskp::Document17::read(input) {
        Ok(d) => d,
        Err(e) => {
            eprintln!("openskp: {input}: {e}");
            return ExitCode::FAILURE;
        }
    };
    if rest.iter().any(|a| a != "--records") {
        eprintln!("usage: openskp verify <file.skp> [--records]");
        return ExitCode::FAILURE;
    }
    if !rest.is_empty() {
        match doc.records() {
            Ok(text) => print!("{text}"),
            Err(e) => {
                eprintln!("openskp: {input}: {e}");
                return ExitCode::FAILURE;
            }
        }
    }
    match doc.verify() {
        Ok(()) => {
            eprintln!("openskp: {input}: every record reads and reproduces");
            ExitCode::SUCCESS
        }
        Err(e) => {
            eprintln!("openskp: {input}: {e}");
            ExitCode::FAILURE
        }
    }
}

/// `write <in> <out> [--2017]`: read any supported file and write it
/// from its Model, as a 2026 file or, with `--2017`, as a 2017 file.
fn write(input: &str, rest: &[String]) -> ExitCode {
    let Some((output, flags)) = arguments(rest, &["--2017"]) else {
        eprintln!("usage: openskp write <in.skp> <out.skp> [--2017]");
        return ExitCode::FAILURE;
    };
    let as_2017 = !flags.is_empty();
    let model = match openskp::Model::read(input) {
        Ok(m) => m,
        Err(e) => {
            eprintln!("openskp: {input}: {e}");
            return ExitCode::FAILURE;
        }
    };
    let written = if as_2017 {
        openskp::Document17::from_model(&model).and_then(|doc| {
            for n in doc.notes() {
                eprintln!("openskp: note: {n}");
            }
            doc.write_to(output)
                .map_err(|e| openskp::Error(e.to_string()))
        })
    } else {
        model.write(output)
    };
    match written {
        Ok(()) => ExitCode::SUCCESS,
        Err(e) => {
            eprintln!("openskp: cannot write {output}: {e}");
            ExitCode::FAILURE
        }
    }
}

/// `copy <in> <out> [--repack]`: open the 2026 document losslessly and
/// write it back — byte-identical, with every entry re-encoded from its
/// content under `--repack`.
fn copy(input: &str, rest: &[String]) -> ExitCode {
    let Some((output, flags)) = arguments(rest, &["--repack"]) else {
        eprintln!("usage: openskp copy <in.skp> <out.skp> [--repack]");
        return ExitCode::FAILURE;
    };
    let repack = !flags.is_empty();
    let mut doc = match openskp::Document::read(input) {
        Ok(d) => d,
        Err(e) => {
            eprintln!("openskp: {input}: {e}");
            return ExitCode::FAILURE;
        }
    };
    if repack {
        doc.repack();
    }
    for n in doc.notes() {
        eprintln!("openskp: note: {n}");
    }
    match doc.write_to(output) {
        Ok(()) => ExitCode::SUCCESS,
        Err(e) => {
            eprintln!("openskp: cannot write {output}: {e}");
            ExitCode::FAILURE
        }
    }
}

fn id(data: &[u8]) -> ExitCode {
    // Header-only identification first: `id` must say WHAT a file is even
    // when the container is one this crate cannot read.
    let Some((version, guid)) = openskp::header_info(data) else {
        eprintln!("openskp: malformed .skp header");
        return ExitCode::FAILURE;
    };
    println!("version   {version}");
    if let Some(guid) = guid {
        println!("model     {guid}");
    }
    match openskp::detect_container(data) {
        openskp::Container::Carchive2017 => {
            let classes = openskp::inventory(data).map(|v| v.len()).unwrap_or(0);
            println!("classes   {classes}");
        }
        openskp::Container::Zip => {
            println!("container SketchUp 2026 (ZIP archive, model.dat record tree)");
        }
        openskp::Container::Unknown => {
            println!("container unknown — id only; not readable here");
        }
    }
    ExitCode::SUCCESS
}

fn summary(path: &str, m: &openskp::Model, data: &[u8]) {
    let name = std::path::Path::new(path)
        .file_name()
        .map(|s| s.to_string_lossy().into_owned())
        .unwrap_or_else(|| path.to_string());
    println!("== {name} ==  version {}", m.version);
    if openskp::detect_container(data) == openskp::Container::Zip {
        // Geometry offsets below are positions in the archive's model.dat.
        println!("container: SketchUp 2026 (ZIP archive, model.dat record tree)");
    } else {
        println!(
            "inventory: {} classes",
            openskp::inventory(data).map(|v| v.len()).unwrap_or(0)
        );
    }
    // Which walk served the file (SKP_FORMAT §4s) — never silent.
    for d in &m.diagnostics {
        match d {
            openskp::Diagnostic::ContinuousWalk { base } => {
                println!("walk: continuous single-archive (base {base} pre-model slots)");
            }
            openskp::Diagnostic::ContinuousFallback { stage, at, detail } => {
                println!(
                    "walk: legacy runs (continuous attempt died in {stage} @0x{at:x}: {detail})"
                );
            }
            openskp::Diagnostic::PadSlotBound { slot, class } => {
                println!("  pad slot {slot} bound -> {class}");
            }
            openskp::Diagnostic::MaterialLinkFallback {
                declared,
                extracted,
            } => {
                println!("  material slot arithmetic fell back to suffix alignment (declared {declared}, extracted {extracted})");
            }
            _ => {}
        }
    }
    // Phase 0.4: anomalies are never silent. Desync diagnostics are loud;
    // informational run-filtering is summarized in one line.
    let desync: Vec<_> = m.diagnostics.iter().filter(|d| d.is_desync()).collect();
    if !desync.is_empty() {
        println!("DIAGNOSTICS: {} desync event(s):", desync.len());
        for d in desync.iter().take(8) {
            println!("  {d:?}");
        }
        if desync.len() > 8 {
            println!("  … {} more", desync.len() - 8);
        }
    }
    let filtered = m
        .diagnostics
        .iter()
        .filter(|d| matches!(d, openskp::Diagnostic::RunFiltered { .. }))
        .count();
    if filtered > 0 {
        println!("note: {filtered} candidate run(s) filtered (degenerate/low-confidence)");
    }
    if !m.definitions.is_empty() {
        let names: Vec<_> = m
            .definitions
            .iter()
            .map(|d| format!("{:?}", d.name))
            .collect();
        println!("definitions: {}", names.join(", "));
    }
    for i in &m.instances {
        let kind = match i.is_group {
            Some(true) => "group",
            Some(false) => "component",
            None => "instance",
        };
        match i.name.as_deref() {
            Some(n) if !n.is_empty() => println!(
                "  {kind}: {n:?} places {:?} @ T={:?} m",
                i.definition, i.translation_m
            ),
            _ => println!("  {kind}: {:?} @ T={:?} m", i.definition, i.translation_m),
        }
    }
    for r in &m.geometry {
        let t = &r.topology;
        println!(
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
        println!("materials: {}", m.materials.len());
        for mat in &m.materials {
            match mat {
                openskp::Material::Solid {
                    name,
                    rgba,
                    opacity,
                } => {
                    println!("  {name:?} solid rgba={rgba:?} opacity={opacity}");
                }
                openskp::Material::Textured {
                    name,
                    texture,
                    image_bytes: _,
                    avg_rgba: _,
                    jpeg_quality: _,
                    applied_size_in,
                    opacity,
                    ..
                } => {
                    println!(
                        "  {name:?} textured texture={texture:?} size={applied_size_in:?} \
                         opacity={opacity}"
                    );
                }
            }
        }
    }
    if !m.layers.is_empty() {
        let names: Vec<_> = m.layers.iter().map(|l| l.name.clone()).collect();
        println!("layers: {names:?}");
    }
    if let Some(c) = &m.camera {
        println!(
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
        println!(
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
        println!(
            "shadows: {} {} ({:.4}, {:.4}) UTC{:+} light {} dark {}",
            s.city, s.country, s.latitude, s.longitude, s.tz_offset_h, s.light, s.dark
        );
    }
    println!(
        "units: format {} unit {} precision {} snap {}",
        m.units.length_format, m.units.length_unit, m.units.length_precision, m.units.length_snap
    );
    if !m.styles.is_empty() {
        for (i, st) in m.styles.iter().enumerate() {
            println!(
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
        println!(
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
        println!(
            "annotations: {} fonts, {} texts, {} dimensions",
            m.fonts.len(),
            m.texts.len(),
            m.dimensions.len()
        );
    }
    if !m.guides.is_empty() {
        println!("guides: {}", m.guides.len());
    }
    if !m.attributes.is_empty() {
        println!("attributes: {} key/values", m.attributes.len());
    }
    let kinds: Vec<_> = m.images.iter().map(|i| i.kind.clone()).collect();
    println!("images: {} embedded ({})", m.images.len(), kinds.join(", "));
}

fn round3(v: [f64; 3]) -> [f64; 3] {
    v.map(|x| (x * 1e3).round() / 1e3)
}

//! The classes of [`Diagnostic::Skipped`](crate::Diagnostic::Skipped), and
//! which of them stand for content the model draws.

/// Every class a read can give, with whether it stands for content the model
/// draws: entities, definitions and placements, or the materials, layers and
/// texture placement they use. A `*` stands for the part of a class made at run time. Where
/// several rows match a class, the one with the most other characters counts,
/// so the class `*` takes what no other row names.
pub(crate) const SKIPPED_CLASSES: &[(&str, bool)] = &[
    // A class that no other row names may be anything. Some classes are the
    // path of an archive entry as the file spells it, so an entry with no row
    // of its own is taken here whatever its folder.
    ("*", true),
    // Geometry and structure.
    ("geometry with no owner, placed by the reader", true),
    ("face", true),
    ("edge", true),
    ("entity container", true),
    ("damaged entity container", true),
    ("damaged definition", true),
    ("damaged top-level records", true),
    ("root entity container", true),
    ("root entity container missing", true),
    // Includes `damaged pool 0x1770`, a list of definitions.
    ("damaged pool *", true),
    ("unknown * record *", true),
    ("procedure", true),
    ("procedure result definition", true),
    ("procedure result without a procedure", true),
    // Unknown records of the places that hold settings.
    ("unknown meta.dat record *", false),
    ("unknown hatch list record *", false),
    ("unknown hatch pattern record *", false),
    ("unknown hatch thumbnail record *", false),
    ("unknown layer folders record *", false),
    ("unknown layer folder record *", false),
    ("unknown crs section record *", false),
    ("unknown rendering hatch record *", false),
    ("unknown environments record *", false),
    ("unknown environment record *", false),
    ("unknown environment list record *", false),
    ("unknown environment thumbnail record *", false),
    ("unknown procedure registry record *", false),
    ("unknown procedure kind record *", false),
    // Unknown records among the settings (scenes, styles, camera, line
    // styles, environments, layer folders, previews and the like): settings
    // records, not drawn.
    ("unknown 0x0203 child record *", false),
    ("unknown 0x0205 child record *", false),
    ("unknown 0x0206 child record *", false),
    ("unknown 0x0207 child record *", false),
    ("unknown 0x0208 child record *", false),
    ("unknown 0x0209 child record *", false),
    ("unknown 0x0210 child record *", false),
    ("unknown 0x0215 child record *", false),
    ("unknown 0x01fe child record *", false),
    ("unknown 0x01ff child record *", false),
    ("unknown 0x1585 child record *", false),
    ("unknown 0x2328 child record *", false),
    ("unknown 0x251c child record *", false),
    ("unknown 0x251d child record *", false),
    ("unknown 0x251e child record *", false),
    ("unknown 0x2cec child record *", false),
    ("unknown 0x2ced child record *", false),
    ("unknown 0x2ee0 child record *", false),
    ("unknown 0x2ee6 child record *", false),
    ("unknown 0x34bc child record *", false),
    ("unknown 0x3a9b child record *", false),
    ("unknown 0x3e80 child record *", false),
    ("unknown 0x4074 child record *", false),
    ("unknown 0x4075 child record *", false),
    ("unknown 0x4076 child record *", false),
    ("unknown 0x4650 child record *", false),
    ("unknown 0x57e4 child record *", false),
    ("unknown 0x5fb4 child record *", false),
    ("unknown 0x61a8 child record *", false),
    ("unknown 0x61a9 child record *", false),
    ("unknown 0x61aa child record *", false),
    ("unknown 0x61ac child record *", false),
    ("unknown 0x6590 child record *", false),
    ("unknown 0x6784 child record *", false),
    ("unknown 0x6978 child record *", false),
    ("unknown 0x6979 child record *", false),
    ("unknown 0x697b child record *", false),
    ("unknown 0x6b6c child record *", false),
    ("unknown 0x6d60 child record *", false),
    ("unknown 0x6d61 child record *", false),
    ("unknown 0x6f54 child record *", false),
    ("unknown 0x7148 child record *", false),
    ("unknown 0x714a child record *", false),
    ("unknown 0x714d child record *", false),
    ("unknown 0x714e child record *", false),
    ("unknown 0x714f child record *", false),
    ("unknown 0x7158 child record *", false),
    ("unknown 0x715b child record *", false),
    ("unknown 0x733c child record *", false),
    ("unknown 0x7918 child record *", false),
    ("unknown 0x7919 child record *", false),
    ("unknown 0x7b0c child record *", false),
    ("unknown 0x7b0e child record *", false),
    ("unknown 0x7d82 child record *", false),
    // Damaged pools of the other sections and their lists (§16): those of
    // materials and layers are drawn.
    ("damaged pool 0x01f7", true),
    ("damaged pool 0x01f8", true),
    ("damaged pool 0x0207", false),
    ("damaged pool 0x0208", false),
    ("damaged pool 0x0210", false),
    ("damaged pool 0x0211", false),
    ("damaged pool 0x0215", false),
    ("damaged pool 0x0218", false),
    ("damaged pool 0x30d4", true),
    ("damaged pool 0x30d5", true),
    ("damaged pool 0x3a98", true),
    ("damaged pool 0x3a99", true),
    ("damaged pool 0x3a9b", false),
    ("damaged pool 0x4074", false),
    ("damaged pool 0x4075", false),
    ("damaged pool 0x6d60", false),
    ("damaged pool 0x6d61", false),
    ("damaged pool 0x7918", false),
    ("damaged pool 0x7919", false),
    ("damaged pool 0x7d00", false),
    ("damaged pool 0x7d01", false),
    // Settings and the rest, with the few among them that are drawn.
    ("document camera", false),
    ("display settings", false),
    ("shadow settings", false),
    ("styles", false),
    ("style settings", false),
    ("scenes", false),
    ("scene hidden entities", false),
    ("scene hidden layers", false),
    ("scene active section planes", false),
    ("scene style", false),
    ("scene shadow settings", false),
    ("* section", false),
    ("fonts section", true),
    ("material", true),
    ("layer", true),
    ("material beyond the 65,535 slots a face can name", true),
    ("layer beyond the 65,535 slots an entity can name", true),
    ("material preview", false),
    (
        "material record dictionary *, named as one of its document block",
        true,
    ),
    ("material.xml bytes that are not UTF-8", true),
    ("material.xml attribute *", true),
    ("material.xml element *", true),
    ("material.xml *", true),
    ("materials/*/material.xml", true),
    ("materials/*", true),
    ("environments/*", false),
    ("environments/*/environment.xml", false),
    ("environment.xml *", false),
    ("hatchpatterns/*", false),
    ("hatchpatterns/*/hatchpattern.xml", false),
    ("hatch pattern", false),
    ("hatch pattern data does not tile as lines", false),
    ("hatch pattern names differ", false),
    ("hatchpattern.xml without a pattern", false),
    ("material hatch reference", true),
    ("instance hatch reference", false),
    ("rendering hatch", false),
    ("face texture", true),
    ("edge texture", true),
    ("undecoded placement", true),
    ("definition behavior", true),
    ("dictionary flag record longer than four bytes", false),
    ("layer folder", false),
    ("layer folder member", false),
    ("layer folder member list", false),
    ("layer folder root", false),
    ("layer folders", false),
    ("layer folders nested too deep", false),
    ("layer folders and their dictionaries past * places", false),
    ("layer line style", false),
    ("line style", false),
    ("page environment", false),
    ("page environment flags", false),
    (
        "page environment flags out of step with the saved properties",
        false,
    ),
    ("page layer folder", false),
    ("page layer folder list", false),
    ("environment", false),
    ("current environment", false),
    ("crs", false),
    ("crs record *", false),
    ("procedure kind", false),
    ("* holds another value", false),
    ("unknown 0x7158 child record 0x2135", false),
    ("unknown archive entry *", false),
    ("unreadable archive entry *: *", true),
    // An entry of the materials folder is a material's, except its preview
    // thumbnail, which is not content.
    ("unknown archive entry materials/*", true),
    ("unknown archive entry materials/*/thumbnail.png", false),
    ("unknown archive entry materials/*/thumbnail.jpg", false),
    // The constants of materials and layers. A textured layer's material
    // reads as black, and this is its only report.
    ("constant material* holds another value", true),
    ("constant layer material* holds another value", true),
    ("constant Material17* holds another value", true),
    ("constant Texture17* holds another value", true),
    ("constant 0x32c8/* holds another value", true),
    ("constant 0x3c8f/* holds another value", true),
    ("constant Layer17* holds another value", true),
];

/// Whether a skipped record of `class` stands for content the model draws.
pub(crate) fn is_geometry(class: &str) -> bool {
    SKIPPED_CLASSES
        .iter()
        .filter(|(pattern, _)| matches(pattern, class))
        .max_by_key(|(pattern, _)| {
            let stars = pattern.matches('*').count();
            (pattern.len().saturating_sub(stars), stars == 0)
        })
        .is_none_or(|&(_, geometry)| geometry)
}

/// Whether `class` is `pattern`, each `*` of which stands for any text.
fn matches(pattern: &str, class: &str) -> bool {
    let Some((head, rest)) = pattern.split_once('*') else {
        return pattern == class;
    };
    let Some(mut left) = class.strip_prefix(head) else {
        return false;
    };
    let (middle, tail) = rest.rsplit_once('*').unwrap_or(("", rest));
    for part in middle.split('*') {
        let Some((_, after)) = left.split_once(part) else {
            return false;
        };
        left = after;
    }
    left.ends_with(tail)
}

#[cfg(test)]
mod tests {
    use super::{is_geometry, SKIPPED_CLASSES};
    use std::collections::BTreeMap;
    use std::path::{Path, PathBuf};

    /// The sites that give a class that is no literal: the file, the
    /// expression without white space, and the classes it can give. A helper
    /// that passes its caller's class on gives none of its own: its calls
    /// are scanned. The number is how many sites of the file give the
    /// expression, so that a new one is looked at.
    const COMPUTED: &[(&str, &str, usize, &[&str])] = &[
        ("archive_catalogue.rs", "class", 1, &[]),
        ("archive_read_features.rs", "class.into()", 1, &[]),
        ("stream_settings.rs", "class.into()", 1, &[]),
        ("walk.rs", "s.class.clone()", 1, &["*"]),
        (
            "tables.rs",
            "PLACED_BY_READER.into()",
            1,
            &["geometry with no owner, placed by the reader"],
        ),
        ("archive_read.rs", "entry", 1, &["materials/*/material.xml"]),
        (
            "archive_read.rs",
            "path.unwrap_or_else(||\"materialpreview\".into())",
            1,
            &["material preview", "materials/*"],
        ),
        (
            "archive_read.rs",
            "class.into()",
            1,
            &["edge texture", "face texture"],
        ),
        ("archive_read_features.rs", "path", 1, &["hatchpatterns/*"]),
        (
            "archive_read_features.rs",
            "path.clone()",
            1,
            &["environments/*"],
        ),
        (
            "archive_read_features.rs",
            "entry",
            5,
            &["hatchpatterns/*", "materials/*", "environments/*"],
        ),
        (
            "archive_read_features.rs",
            "xml_entry(&name)",
            1,
            &["hatchpatterns/*/hatchpattern.xml"],
        ),
        (
            "archive_read_features.rs",
            "environment_entry(&name)",
            1,
            &["environments/*/environment.xml"],
        ),
        (
            "stream_settings.rs",
            "class",
            1,
            &[
                "scene hidden entities",
                "scene hidden layers",
                "scene active section planes",
                "scene style",
                "scene shadow settings",
            ],
        ),
    ];

    /// The helpers that take a class: the file, the call, and which argument
    /// is the class.
    const HELPERS: &[(&str, &str, usize)] = &[
        ("archive_catalogue.rs", "skipped_as(", 0),
        ("archive_read_features.rs", "skipped(", 1),
        ("stream_settings.rs", "unread(", 0),
    ];

    fn sources(dir: &Path, out: &mut Vec<PathBuf>) {
        for entry in std::fs::read_dir(dir).unwrap() {
            let path = entry.unwrap().path();
            let name = path.file_name().unwrap().to_string_lossy().into_owned();
            if path.is_dir() {
                sources(&path, out);
            } else if name.ends_with(".rs")
                && !name.ends_with("tests.rs")
                && name != "skipped_classes.rs"
            {
                out.push(path);
            }
        }
    }

    /// The source without its comment lines and its inline test modules.
    fn code(text: &str) -> String {
        let lines: Vec<&str> = text.lines().collect();
        let mut out = String::new();
        for (i, line) in lines.iter().enumerate() {
            let module = |l: &&str| l.starts_with("mod ") || l.starts_with("pub(crate) mod ");
            let next = lines[i + 1..].iter().find(|l| !l.starts_with("#["));
            if *line == "#[cfg(test)]" && next.is_some_and(|l| module(l) && l.ends_with('{')) {
                break;
            }
            if !line.trim_start().starts_with("//") {
                out.push_str(line);
                out.push('\n');
            }
        }
        out
    }

    /// The comma-separated parts of what follows an opening bracket, up to
    /// the bracket that closes it.
    fn parts(after: &str) -> Vec<String> {
        let mut out = vec![String::new()];
        let (mut depth, mut quoted, mut escaped) = (0usize, false, false);
        for c in after.chars() {
            if quoted {
                quoted = escaped || c != '"';
                escaped = !escaped && c == '\\';
            } else {
                match c {
                    '"' => quoted = true,
                    '(' | '[' | '{' => depth += 1,
                    ')' | ']' | '}' if depth == 0 => break,
                    ')' | ']' | '}' => depth -= 1,
                    ',' if depth == 0 => {
                        out.push(String::new());
                        continue;
                    }
                    _ => {}
                }
            }
            out.last_mut().unwrap().push(c);
        }
        out.iter()
            .map(|p| p.trim().to_string())
            .filter(|p| !p.is_empty())
            .collect()
    }

    /// The class a literal or a `format!` gives, each placeholder a `*`.
    fn literal(expr: &str) -> Option<String> {
        let inner = expr.strip_prefix("format!(").map_or(expr, str::trim_start);
        let text = inner.strip_prefix('"')?;
        let mut out = String::new();
        let mut chars = text.chars().peekable();
        while let Some(c) = chars.next() {
            match c {
                '"' => return Some(out),
                '\\' => match chars.next()? {
                    '\n' => while chars.next_if(|c| c.is_whitespace()).is_some() {},
                    c => out.push(c),
                },
                '{' => {
                    chars.by_ref().find(|&c| c == '}')?;
                    out.push('*');
                }
                c => out.push(c),
            }
        }
        None
    }

    /// Every class the sources can give, with one place that gives it, and
    /// every computed class that `COMPUTED` does not list.
    fn scan() -> (BTreeMap<String, String>, Vec<String>) {
        let src = Path::new(env!("CARGO_MANIFEST_DIR")).join("src");
        let mut files = Vec::new();
        sources(&src, &mut files);
        let (mut found, mut unlisted) = (BTreeMap::new(), Vec::new());
        let mut sites = [0usize; COMPUTED.len()];
        for path in files {
            let file = path
                .strip_prefix(&src)
                .unwrap()
                .to_string_lossy()
                .into_owned();
            let code = code(&std::fs::read_to_string(&path).unwrap());
            let mut exprs = Vec::new();
            for (at, start) in code.match_indices("Diagnostic::Skipped {") {
                let fields = parts(&code[at + start.len()..]);
                // A pattern, not a value.
                let inside = &code[at + start.len()..];
                let close = inside.find('}').map_or("", |i| &inside[i + 1..]);
                let matched = close.trim_start().starts_with("=>");
                if matched || fields.iter().any(|f| f == "..") {
                    continue;
                }
                let class = fields.iter().find_map(|f| match f.strip_prefix("class") {
                    Some("") => Some("class".to_string()),
                    Some(rest) => rest.strip_prefix(':').map(|r| r.trim().to_string()),
                    None => None,
                });
                exprs.extend(class);
            }
            for &(_, call, argument) in HELPERS.iter().filter(|h| h.0 == file) {
                for (at, _) in code.match_indices(call) {
                    let before = &code[..at];
                    let whole_name =
                        !before.ends_with(|c: char| c.is_alphanumeric() || c == '_' || c == '.');
                    if whole_name && !before.ends_with("fn ") {
                        let arguments = parts(&code[at + call.len()..]);
                        exprs.extend(arguments.get(argument).cloned());
                    }
                }
            }
            for expr in exprs {
                if let Some(class) = literal(&expr) {
                    found.entry(class).or_insert_with(|| file.clone());
                    continue;
                }
                let short: String = expr.chars().filter(|c| !c.is_whitespace()).collect();
                match COMPUTED.iter().position(|c| c.0 == file && c.1 == short) {
                    Some(row) => {
                        sites[row] += 1;
                        for class in COMPUTED[row].3 {
                            found
                                .entry(class.to_string())
                                .or_insert_with(|| file.clone());
                        }
                    }
                    None => unlisted.push(format!("{file}: {short}")),
                }
            }
        }
        for (&(file, expr, listed, _), seen) in COMPUTED.iter().zip(sites) {
            if seen != listed {
                unlisted.push(format!("{file}: {expr}: {seen} sites, {listed} listed"));
            }
        }
        (found, unlisted)
    }

    #[test]
    fn the_scan_finds_the_classes_of_each_kind_of_site() {
        let (found, unlisted) = scan();
        assert_eq!(
            unlisted,
            Vec::<String>::new(),
            "a computed class is not listed"
        );
        for class in [
            "face",
            "edge",
            "damaged pool *",
            "unknown * record *",
            "* section",
            "* holds another value",
            "scene style",
            "display settings",
            "layer folders",
            "material.xml attribute *",
        ] {
            assert!(found.contains_key(class), "{class} not found: {found:#?}");
        }
    }

    /// A class added without a row fails here.
    #[test]
    fn every_class_of_a_skipped_is_in_the_table() {
        let (found, _) = scan();
        let missing: Vec<String> = found
            .iter()
            .filter(|(class, _)| !SKIPPED_CLASSES.iter().any(|row| row.0 == class.as_str()))
            .map(|(class, file)| format!("{class:?} ({file})"))
            .collect();
        assert!(
            missing.is_empty(),
            "{} classes are not in SKIPPED_CLASSES:\n{}",
            missing.len(),
            missing.join("\n")
        );
    }

    /// Every row with its flag, so that a flipped one fails.
    const EXPECTED: &[(&str, bool)] = &[
        ("*", true),
        ("geometry with no owner, placed by the reader", true),
        ("face", true),
        ("edge", true),
        ("entity container", true),
        ("damaged entity container", true),
        ("damaged definition", true),
        ("damaged top-level records", true),
        ("root entity container", true),
        ("root entity container missing", true),
        ("damaged pool *", true),
        ("unknown * record *", true),
        ("procedure", true),
        ("procedure result definition", true),
        ("procedure result without a procedure", true),
        ("unknown meta.dat record *", false),
        ("unknown hatch list record *", false),
        ("unknown hatch pattern record *", false),
        ("unknown hatch thumbnail record *", false),
        ("unknown layer folders record *", false),
        ("unknown layer folder record *", false),
        ("unknown crs section record *", false),
        ("unknown rendering hatch record *", false),
        ("unknown environments record *", false),
        ("unknown environment record *", false),
        ("unknown environment list record *", false),
        ("unknown environment thumbnail record *", false),
        ("unknown procedure registry record *", false),
        ("unknown procedure kind record *", false),
        ("damaged pool 0x01f7", true),
        ("damaged pool 0x01f8", true),
        ("damaged pool 0x0207", false),
        ("damaged pool 0x0208", false),
        ("damaged pool 0x0210", false),
        ("damaged pool 0x0211", false),
        ("damaged pool 0x0215", false),
        ("damaged pool 0x0218", false),
        ("damaged pool 0x30d4", true),
        ("damaged pool 0x30d5", true),
        ("damaged pool 0x3a98", true),
        ("damaged pool 0x3a99", true),
        ("damaged pool 0x3a9b", false),
        ("damaged pool 0x4074", false),
        ("damaged pool 0x4075", false),
        ("damaged pool 0x6d60", false),
        ("damaged pool 0x6d61", false),
        ("damaged pool 0x7918", false),
        ("damaged pool 0x7919", false),
        ("damaged pool 0x7d00", false),
        ("damaged pool 0x7d01", false),
        ("document camera", false),
        ("display settings", false),
        ("shadow settings", false),
        ("styles", false),
        ("style settings", false),
        ("scenes", false),
        ("scene hidden entities", false),
        ("scene hidden layers", false),
        ("scene active section planes", false),
        ("scene style", false),
        ("scene shadow settings", false),
        ("* section", false),
        ("fonts section", true),
        ("material", true),
        ("layer", true),
        ("material beyond the 65,535 slots a face can name", true),
        ("layer beyond the 65,535 slots an entity can name", true),
        ("material preview", false),
        (
            "material record dictionary *, named as one of its document block",
            true,
        ),
        ("material.xml bytes that are not UTF-8", true),
        ("material.xml attribute *", true),
        ("material.xml element *", true),
        ("material.xml *", true),
        ("materials/*/material.xml", true),
        ("materials/*", true),
        ("environments/*", false),
        ("environments/*/environment.xml", false),
        ("environment.xml *", false),
        ("hatchpatterns/*", false),
        ("hatchpatterns/*/hatchpattern.xml", false),
        ("hatch pattern", false),
        ("hatch pattern data does not tile as lines", false),
        ("hatch pattern names differ", false),
        ("hatchpattern.xml without a pattern", false),
        ("material hatch reference", true),
        ("instance hatch reference", false),
        ("rendering hatch", false),
        ("face texture", true),
        ("edge texture", true),
        ("undecoded placement", true),
        ("definition behavior", true),
        ("dictionary flag record longer than four bytes", false),
        ("layer folder", false),
        ("layer folder member", false),
        ("layer folder member list", false),
        ("layer folder root", false),
        ("layer folders", false),
        ("layer folders nested too deep", false),
        ("layer folders and their dictionaries past * places", false),
        ("layer line style", false),
        ("line style", false),
        ("page environment", false),
        ("page environment flags", false),
        (
            "page environment flags out of step with the saved properties",
            false,
        ),
        ("page layer folder", false),
        ("page layer folder list", false),
        ("environment", false),
        ("current environment", false),
        ("crs", false),
        ("crs record *", false),
        ("procedure kind", false),
        ("* holds another value", false),
        ("unknown 0x7158 child record 0x2135", false),
        ("unknown 0x0203 child record *", false),
        ("unknown 0x0205 child record *", false),
        ("unknown 0x0206 child record *", false),
        ("unknown 0x0207 child record *", false),
        ("unknown 0x0208 child record *", false),
        ("unknown 0x0209 child record *", false),
        ("unknown 0x0210 child record *", false),
        ("unknown 0x0215 child record *", false),
        ("unknown 0x01fe child record *", false),
        ("unknown 0x01ff child record *", false),
        ("unknown 0x1585 child record *", false),
        ("unknown 0x2328 child record *", false),
        ("unknown 0x251c child record *", false),
        ("unknown 0x251d child record *", false),
        ("unknown 0x251e child record *", false),
        ("unknown 0x2cec child record *", false),
        ("unknown 0x2ced child record *", false),
        ("unknown 0x2ee0 child record *", false),
        ("unknown 0x2ee6 child record *", false),
        ("unknown 0x34bc child record *", false),
        ("unknown 0x3a9b child record *", false),
        ("unknown 0x3e80 child record *", false),
        ("unknown 0x4074 child record *", false),
        ("unknown 0x4075 child record *", false),
        ("unknown 0x4076 child record *", false),
        ("unknown 0x4650 child record *", false),
        ("unknown 0x57e4 child record *", false),
        ("unknown 0x5fb4 child record *", false),
        ("unknown 0x61a8 child record *", false),
        ("unknown 0x61a9 child record *", false),
        ("unknown 0x61aa child record *", false),
        ("unknown 0x61ac child record *", false),
        ("unknown 0x6590 child record *", false),
        ("unknown 0x6784 child record *", false),
        ("unknown 0x6978 child record *", false),
        ("unknown 0x6979 child record *", false),
        ("unknown 0x697b child record *", false),
        ("unknown 0x6b6c child record *", false),
        ("unknown 0x6d60 child record *", false),
        ("unknown 0x6d61 child record *", false),
        ("unknown 0x6f54 child record *", false),
        ("unknown 0x7148 child record *", false),
        ("unknown 0x714a child record *", false),
        ("unknown 0x714d child record *", false),
        ("unknown 0x714e child record *", false),
        ("unknown 0x714f child record *", false),
        ("unknown 0x7158 child record *", false),
        ("unknown 0x715b child record *", false),
        ("unknown 0x733c child record *", false),
        ("unknown 0x7918 child record *", false),
        ("unknown 0x7919 child record *", false),
        ("unknown 0x7b0c child record *", false),
        ("unknown 0x7b0e child record *", false),
        ("unknown 0x7d82 child record *", false),
        ("unknown archive entry *", false),
        ("unreadable archive entry *: *", true),
        ("", true),
        ("*/*", true),
        ("*.png", true),
        ("*.jpg", true),
        ("*.jpeg", true),
        ("*.hdr", true),
        ("unknown archive entry materials/*", true),
        ("unknown archive entry materials/*/thumbnail.png", false),
        ("unknown archive entry materials/*/thumbnail.jpg", false),
        // The class of a texture slot's missing image too.
        ("materials/*/thumbnail.png", true),
        ("materials/*/thumbnail.jpg", true),
        ("constant material* holds another value", true),
        ("constant layer material* holds another value", true),
        ("constant Material17* holds another value", true),
        ("constant Texture17* holds another value", true),
        ("constant 0x32c8/* holds another value", true),
        ("constant 0x3c8f/* holds another value", true),
        ("constant Layer17* holds another value", true),
    ];

    /// A row of the table that is not listed here fails too. A listed row
    /// need not be in the table, where its classes get the flag without it.
    #[test]
    fn each_row_of_the_table_has_the_listed_flag() {
        let unlisted: Vec<_> = SKIPPED_CLASSES
            .iter()
            .filter(|row| !EXPECTED.contains(row))
            .collect();
        assert!(unlisted.is_empty(), "not as listed: {unlisted:#?}");
        let wrong: Vec<_> = EXPECTED
            .iter()
            .filter(|(pattern, flag)| is_geometry(&pattern.replace('*', "x")) != *flag)
            .collect();
        assert!(wrong.is_empty(), "classed otherwise: {wrong:#?}");
    }
}

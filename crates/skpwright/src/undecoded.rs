//! The ledger of undecoded content: every value that is carried or dropped
//! without being understood, counted by file and written as the table of
//! `docs/UNDECODED.md`.

use std::collections::{BTreeMap, BTreeSet};

use crate::archive_tree::{Body, Record};
use crate::carried::OpaqueField;
use crate::settings::Camera;
use crate::{Container, Diagnostic, Dictionary, Error, RawModel};

const TABLE_HEAD: &str = "| Row | Files | Occurrences | Distinct values | Examples | Remark |\n\
                          |---|---|---|---|---|---|\n";

/// The standing row: what no count over files can find.
const STANDING: &str = "fixed-length record lengths";

/// The records the archive writer writes as a constant and no reader takes,
/// as the end of the path that leads to each (its own tag last, its parents
/// before it) and the bytes written. A change of a literal in the writer is a
/// change here.
const CONSTANTS: &[(&[u16], &[u8])] = &[
    // The top record and the definition lists.
    (&[0x01F4, 0x0063], &[0; 4]),
    (&[0x01F4, 0x020A], b"meta/meta.dat"),
    (&[0x01F4, 0x020F], &[0; 4]),
    (&[0x01F4, 0x0214], &[0]),
    (&[0x01F9, 0x0063], &[0; 4]),
    (&[0x1770, 0x0063], &[0; 4]),
    (&[0x1771, 0x0063], &[0; 4]),
    // Entity containers and procedure results.
    (&[0x1388, 0x139E], &[]),
    (&[0x01F6, 0x1388, 0x07D0, 0x07D3], &[0x06]),
    (&[0x13EC, 0x1388, 0x07D0, 0x07D3], &[0x06]),
    (&[0x13EC, 0x1388, 0x139F], &[1]),
    (&[0x4650, 0x07D0, 0x07D3], &[0x06]),
    // Cameras.
    (&[0x34BC, 0x34C6], &[1]),
    (&[0x34BC, 0x34C7], &[0]),
    (&[0x34BC, 0x34C8], &[]),
    // Texts, curves, line styles.
    (&[0x55F0, 0x55F6], &[1]),
    (&[0x55F0, 0x55F8], &[0]),
    (&[0x55F0, 0x55FB], &[1, 0, 0, 0]),
    (&[0x4A38, 0x4A3A], &[0]),
    (&[0x4076, 0x4079], &1.0f64.to_le_bytes()),
    (&[0x4076, 0x407A], &1.0f64.to_le_bytes()),
    (&[0x4076, 0x407C], &[0]),
    // Materials, layers and the root layer folder.
    // `0x32ca` of a layer's colour; a material's says whether it is an
    // image's own.
    (&[0x3C8F, 0x32C8, 0x32CA], &[1]),
    (&[0x32C8, 0x32CB], &[]),
    (&[0x3A9B, 0x3E80, 0x3E81], &[]),
    (&[0x3A9B, 0x3E80, 0x3E82], &[0]),
    (&[0x3A9B, 0x3E80, 0x3E84], &[]),
    (&[0x3A9B, 0x3E80, 0x3E85], &[0]),
    // Text and dimension defaults.
    (&[0x57E4, 0x57E8], &[1, 0, 0, 0]),
    (&[0x57E4, 0x57E9], &[0]),
    (&[0x57E4, 0x57EB], &[1]),
    (&[0x5FB4, 0x5FB7], &[1]),
    (&[0x5FB4, 0x5FB8], &[5, 0, 0, 0]),
    (&[0x5FB4, 0x5FB9], &[10, 0, 0, 0]),
    (&[0x5FB4, 0x5FBA], &[1, 0, 0, 0]),
    (&[0x5FB4, 0x5FBC], &[10, 0, 0, 0]),
    (&[0x5FB4, 0x5FBE], &[0xFF, 0, 0, 0xFF]),
    (&[0x5FB4, 0x5FC1], &0.6f64.to_le_bytes()),
    (&[0x5FB4, 0x5FC3], &10.0f64.to_le_bytes()),
    // Watermarks and matched photos.
    (&[0x2EE0, 0x2EE2], &[0]),
    (&[0x2AF8, 0x2AFA], &[0; 4]),
    (&[0x2AF8, 0x2AFE], &[0; 4]),
    (&[0x2904, 0x2906], &[1]),
    (&[0x2904, 0x2909], &[0; 24]),
    (&[0x2904, 0x290A], &[0; 8]),
    (&[0x2904, 0x290B], &[0; 4]),
    // Scenes.
    (&[0x715B, 0x7B11], &[0; 4]),
    (&[0x715B, 0x7B12], &1.0f32.to_le_bytes()),
    (&[0x715B, 0x7B13], &1.0f32.to_le_bytes()),
    (&[0x715B, 0x7B14], &[0]),
    (&[0x715B, 0x7B15], &[0; 4]),
    (&[0x715B, 0x7B16], &[0; 4]),
    (&[0x7148, 0x715C], &[]),
    // The list behind `0x0213`, and the behavior under `0x020e`.
    (&[0x7D64, 0x7D65], &[]),
    (&[0x020E, 0x1B58, 0x1B59], &[0; 4]),
    (&[0x020E, 0x1B58, 0x1B5A], &[0; 4]),
    (&[0x020E, 0x1B58, 0x1B5B], &[0]),
    (&[0x020E, 0x1B58, 0x1B5C], &[0]),
    (&[0x020E, 0x1B58, 0x1B5D], &[0]),
    (&[0x020E, 0x1B58, 0x1B5E], &[0]),
    // `meta/meta.dat`.
    (&[0x0064, 0x0069], &[1]),
    (&[0x0064, 0x0071], &[0]),
    (&[0x0064, 0x0072], &[0]),
    (&[0x0064, 0x0073], &[1, 0]),
    (&[0x0064, 0x0079], &[0]),
    (&[0x0067, 0x2328, 0x232C], &[90, 0, 0, 0]),
    (&[0x0068, 0x2328, 0x232C], &[90, 0, 0, 0]),
];

/// The row of the constants of the rendering record.
const RENDERING_ROW: &str = "constant 0x733c rendering record";

/// `constant`, the parent's tag and the record's.
fn constant_row(path: &[u16]) -> String {
    match *path {
        [.., parent, tag] => format!("constant {parent:#06x}/{tag:#06x}"),
        _ => String::new(),
    }
}

fn hex(bytes: &[u8]) -> String {
    if bytes.is_empty() {
        return "empty".into();
    }
    bytes.iter().map(|b| format!("{b:02x}")).collect()
}

/// The rows the whole ledger lists, found or not, in its order; the skipped
/// classes met come before the first `field` row.
fn rows() -> Vec<String> {
    let opaque = OpaqueField::ALL.iter().map(|f| format!("opaque {f:?}"));
    let carried = [
        "CameraByte",
        "MetaString",
        "DisplayRecord",
        "FileLevelRecord",
        "ArchiveEntry",
    ];
    let held = [
        "scene thumbnail flag",
        "record 0x5fc5",
        "record 0x55fe",
        "record 0x55ff",
        "face bit 0x40",
        "unread value",
    ];
    let fields = [
        "field Definition::flag",
        "field GuidePoint::flag",
        "field Dimension::undecoded",
        "field PageEnvironment::flags",
        "field Camera::undecoded",
        "field Behavior::extra",
        "field Definition::point_m",
        "field Dictionary::flag",
    ];
    let mut constants: Vec<String> = Vec::new();
    for (path, _) in CONSTANTS {
        let row = constant_row(path);
        if !constants.contains(&row) {
            constants.push(row);
        }
    }
    constants.push(RENDERING_ROW.into());
    constants.extend(stream_constants().map(|(off17, _)| stream_row(off17)));
    opaque
        .chain(carried.iter().map(|f| format!("carried {f}")))
        .chain(held.iter().chain(&fields).map(|n| n.to_string()))
        .chain(constants)
        .collect()
}

fn stream_row(off17: usize) -> String {
    format!("constant stream rendering +{off17}")
}

/// The undecoded fields of the stream rendering block and the tail after
/// the view's, each with its remark.
fn stream_constants() -> impl Iterator<Item = (usize, String)> {
    use crate::stream_build::{RENDERING, RENDERING_TAIL, RENDERING_UNDECODED};
    let fields = RENDERING_UNDECODED.into_iter().map(|(off17, len, tag)| {
        let tag = tag.map_or(String::new(), |t| format!(", pairs with {t:#06x}"));
        let written = hex(&RENDERING[off17..off17 + len]);
        (
            off17,
            format!("`{written}`{tag}; another value is reported"),
        )
    });
    let tail = format!(
        "`{}` after the view's block, its first four bytes before release 6; another value is reported",
        hex(&RENDERING_TAIL)
    );
    fields.chain([(RENDERING.len(), tail)])
}

/// The values of those fields in a stream file the grammar reads.
fn scan_stream_constants(bytes: &[u8], add: &mut dyn FnMut(&str, String)) {
    let Ok((_, collected)) = crate::stream_file::File17::collect(bytes) else {
        return;
    };
    for field in collected.constants {
        if let Some(held) = bytes.get(field.at..field.at + field.len) {
            add(&stream_row(field.off17), hex(held));
        }
    }
}

/// The remark of the row `row`.
fn remark(row: &str) -> String {
    if let Some((_, remark)) = stream_constants().find(|(off17, _)| stream_row(*off17) == row) {
        return remark;
    }
    if row == RENDERING_ROW {
        let entries: Vec<String> = crate::archive_catalogue::RENDERING_CONSTANTS
            .iter()
            .map(|(tag, bytes)| format!("{tag:#06x} `{}`", hex(bytes)))
            .collect();
        return format!("{}; another value is reported", entries.join(", "));
    }
    let constant = CONSTANTS.iter().find(|c| constant_row(c.0) == row);
    match constant {
        Some((_, bytes)) => format!(
            "`{}` written as a constant; another value is lost with no note",
            hex(bytes)
        ),
        None => described(row).to_string(),
    }
}

fn described(row: &str) -> &'static str {
    match row {
        "opaque DefinitionLayer" => {
            "a definition's own layer record: known content, unused by SketchUp, \
             dropped by its own conversion"
        }
        "opaque DefinitionMiddle" => "the bytes of `Def17.mid` not as written (§7.1)",
        "opaque GuideTail" => "the bytes after a guide line's bounds (§10.3)",
        "opaque LoopConvex" => "a loop's convexity byte, where not as written (§6.3)",
        "opaque StyleItems" => "a saved style's items, where not as written (§10.8)",
        "carried CameraByte" => "`0x34ce` of a camera (§16.9)",
        "carried MetaString" => "meta `0x6a`, `0x6b`, `0x6c`, `0x6e` (§16.1)",
        "carried DisplayRecord" => {
            "display records `0x7384`, `0x7387` with a byte other than 0 (candidate)"
        }
        "carried FileLevelRecord" => "a file-level record the catalogue does not hold",
        "carried ArchiveEntry" => "an archive entry the catalogue does not hold",
        "field Definition::flag" => "a definition with its flag clear",
        "field GuidePoint::flag" => "a guide point's byte other than 1",
        "field Dimension::undecoded" => "a linear dimension's f64 other than 0",
        "field PageEnvironment::flags" => "a scene's `flag_a` or `flag_b` set",
        "face bit 0x40" => "bit `0x40` of a face's `0x07d3` in the 2021+ container",
        "record 0x55fe" => "a text's `0x55fe` other than `0x55fc` implies (§16.13)",
        "record 0x55ff" => "a text without the empty record `0x55ff` (§16.13)",
        "record 0x5fc5" => "a dimension-defaults word other than the written one (§16.13)",
        "scene thumbnail flag" => {
            "the flag other than 1 of a scene without a thumbnail (§10.10, §16.15, candidate)"
        }
        "unread value" => "an attribute value of a type not taken, read as nil and dropped",
        "field Camera::undecoded" => {
            "two f64 other than 1 and 1000, or than 0 and 0 in a thumbnail camera (§16.9)"
        }
        "field Behavior::extra" => "a definition's word after its behavior, other than 0 (§16.5)",
        "field Definition::point_m" => "a definition's point other than zero (§7.1)",
        "field Dictionary::flag" => "a dictionary's flag other than 0",
        STANDING => {
            "records of fixed length are read with no check of their length; \
             the catalogue holds pairs, not lengths"
        }
        _ => "a record or object passed over by the reader",
    }
}

#[derive(Debug, Default)]
struct Tally {
    files: usize,
    occurrences: usize,
    values: BTreeSet<String>,
    examples: Vec<String>,
}

/// What files hold of each row, added file by file.
#[derive(Debug, Default)]
pub struct Ledger(BTreeMap<String, Tally>);

impl Ledger {
    /// Add the file `name`, whose bytes are `bytes`. A file that does not
    /// parse adds nothing; one whose record tree does not read adds what its
    /// model shows. Both are errors.
    pub fn add(&mut self, name: &str, bytes: &[u8]) -> Result<(), Error> {
        let mut found = Vec::new();
        let scanned = scan(bytes, &mut |row, value| {
            found.push((row.to_string(), value))
        });
        let mut met = BTreeSet::new();
        for (row, value) in found {
            let tally = self.0.entry(row.clone()).or_default();
            tally.occurrences += 1;
            tally.values.insert(value);
            if met.insert(row) {
                tally.files += 1;
                if tally.examples.len() < 2 {
                    tally.examples.push(name.to_string());
                }
            }
        }
        scanned
    }

    /// The table of the rows found, and of no other.
    pub fn table(&self) -> String {
        self.render(false)
    }

    /// The whole document: every row, found or not.
    pub fn document(&self) -> String {
        format!("# Undecoded ledger\n\n{}", self.render(true))
    }

    fn render(&self, whole: bool) -> String {
        let mut names = rows();
        let skipped = self.0.keys().filter(|k| k.starts_with("skipped "));
        let at = names.iter().position(|n| n.starts_with("field "));
        let at = at.unwrap_or(names.len());
        names.splice(at..at, skipped.cloned());
        let mut out = TABLE_HEAD.to_string();
        for name in &names {
            let empty = Tally::default();
            let tally = self.0.get(name).unwrap_or(&empty);
            if tally.files == 0 && !whole {
                continue;
            }
            let examples = if tally.examples.is_empty() {
                "-".to_string()
            } else {
                tally.examples.join(", ")
            };
            out.push_str(&format!(
                "| {} | {} | {} | {} | {} | {} |\n",
                cell(name),
                tally.files,
                tally.occurrences,
                tally.values.len(),
                cell(&examples),
                remark(name)
            ));
        }
        if whole {
            out.push_str(&format!(
                "| {STANDING} | - | - | - | - | {} |\n",
                remark(STANDING)
            ));
        }
        out
    }
}

/// `text` as a table cell, which holds no `|` and no line break.
fn cell(text: &str) -> String {
    text.replace('|', "/").replace(char::is_control, " ")
}

/// The row and value of everything undecoded in one file.
fn scan(bytes: &[u8], add: &mut dyn FnMut(&str, String)) -> Result<(), Error> {
    let model = RawModel::parse(bytes)?;
    model.carried.undecoded(add);
    for d in &model.definitions {
        if !d.flag {
            add("field Definition::flag", "false".into());
        }
    }
    for point in model.geometry.iter().flat_map(|run| &run.guide_points) {
        if point.flag != 1 {
            add("field GuidePoint::flag", point.flag.to_string());
        }
    }
    for d in &model.dimensions {
        if d.undecoded.to_bits() != 0 {
            let value = d.undecoded.to_bits().to_string();
            add("field Dimension::undecoded", value);
        }
    }
    for (_, e) in &model.features.scene_environment {
        if e.flag_a || e.flag_b {
            let value = format!("{} {}", e.flag_a, e.flag_b);
            add("field PageEnvironment::flags", value);
        }
    }
    scan_fields(&model, add);
    for d in &model.diagnostics {
        match d {
            Diagnostic::Skipped { class, .. } => {
                add(&format!("skipped {class}"), format!("{d:?}"));
            }
            Diagnostic::UnreadValue { bytes, .. } => add("unread value", format!("{bytes:?}")),
            _ => {}
        }
    }
    if crate::detect_container(bytes) == Container::Stream {
        scan_stream_constants(bytes, add);
    } else {
        let doc = crate::ArchiveDocument::open(bytes)?;
        let dat = doc
            .entry("model.dat")
            .ok_or_else(|| Error::damaged("2026 container without model.dat".into()))?;
        // Every top-level record: the reader takes the first and does not
        // refuse a file for the others, so neither does the ledger.
        for tree in Record::parse_model_dat_all(dat)? {
            scan_records(&tree, add);
            scan_constants(&tree, &mut Vec::new(), add);
        }
        if let Some(meta) = doc.entry("meta/meta.dat") {
            scan_meta_constants(meta, &mut Vec::new(), add);
        }
    }
    Ok(())
}

/// The public fields of undecoded meaning, where not as a new owner takes
/// them.
fn scan_fields(model: &RawModel, add: &mut dyn FnMut(&str, String)) {
    let held = model.scenes.iter().filter_map(|s| s.camera.as_ref());
    for camera in model.camera.iter().chain(held) {
        if camera.undecoded != Camera::default().undecoded {
            add("field Camera::undecoded", format!("{:?}", camera.undecoded));
        }
    }
    for d in &model.definitions {
        // A thumbnail camera holds zeros where the definition has none of
        // its own (§16.9).
        let thumbnail = d.thumbnail_camera.as_ref().map(|c| c.undecoded);
        let written = [[0.0; 2], Camera::default().undecoded];
        if let Some(pair) = thumbnail.filter(|pair| !written.contains(pair)) {
            add("field Camera::undecoded", format!("{pair:?}"));
        }
        if d.behavior.extra != 0 {
            add("field Behavior::extra", d.behavior.extra.to_string());
        }
        if d.point_m != [0.0; 3] {
            add("field Definition::point_m", format!("{:?}", d.point_m));
        }
    }
    for owner in &model.dictionaries {
        scan_dictionaries(&owner.dictionaries, add);
    }
}

/// The flags of `dictionaries` and of those they hold.
fn scan_dictionaries(dictionaries: &[Dictionary], add: &mut dyn FnMut(&str, String)) {
    for d in dictionaries {
        if d.flag != 0 {
            add("field Dictionary::flag", d.flag.to_string());
        }
        scan_dictionaries(&d.children, add);
    }
}

/// The unsigned value of the leaf at `path` under `record`.
fn leaf(record: &Record, path: &[u16]) -> Option<u64> {
    record.path(path).and_then(Record::uint)
}

/// The values only the record tree of an archive file shows.
fn scan_records(record: &Record, add: &mut dyn FnMut(&str, String)) {
    match record.tag {
        0x0dac => {
            if leaf(record, &[0x07d0, 0x07d3]).unwrap_or(0) & 0x40 != 0 {
                add("face bit 0x40", "0x40".into());
            }
        }
        0x55f0 => {
            let implied = u64::from(leaf(record, &[0x55fc]) == Some(0));
            if let Some(word) = leaf(record, &[0x55fe]).filter(|&w| w != implied) {
                add("record 0x55fe", word.to_string());
            }
            if record.path(&[0x55ff]).is_none() {
                add("record 0x55ff", "absent".into());
            }
        }
        _ => {}
    }
    if let Body::Kids(kids) = &record.body {
        for kid in kids {
            scan_records(kid, add);
        }
    }
}

/// Add the value of the record at `path` where it is one of [`CONSTANTS`].
fn constant(path: &[u16], bytes: &[u8], add: &mut dyn FnMut(&str, String)) {
    for (suffix, _) in CONSTANTS {
        if path.ends_with(suffix) {
            add(&constant_row(suffix), hex(bytes));
        }
    }
}

/// The constant records under `record`, `path` leading to it.
fn scan_constants(record: &Record, path: &mut Vec<u16>, add: &mut dyn FnMut(&str, String)) {
    path.push(record.tag);
    if record.tag == 0x733c {
        let entries: Vec<String> = crate::archive_catalogue::RENDERING_CONSTANTS
            .iter()
            .filter_map(|&(tag, _)| match record.path(&[tag]).map(|r| &r.body) {
                Some(Body::Leaf(b)) => Some(format!("{tag:#06x} {}", hex(b))),
                _ => None,
            })
            .collect();
        if !entries.is_empty() {
            add(RENDERING_ROW, entries.join(" "));
        }
    }
    match &record.body {
        Body::Leaf(b) => constant(path, b, add),
        Body::Kids(kids) => {
            for kid in kids {
                scan_constants(kid, path, add);
            }
        }
    }
    path.pop();
}

/// The constant records of `meta/meta.dat`, whose records carry no mark of
/// which hold others: those that lead to a constant are named.
fn scan_meta_constants(bytes: &[u8], path: &mut Vec<u16>, add: &mut dyn FnMut(&str, String)) {
    let mut rest = bytes;
    while let [a, b, c, d, e, f, tail @ ..] = rest {
        let tag = u16::from_le_bytes([*a, *b]);
        let length = u32::from_le_bytes([*c, *d, *e, *f]) as usize;
        let Some((body, after)) = tail.split_at_checked(length) else {
            break;
        };
        path.push(tag);
        // As deep as the record tree reads ([`Record::parse`]), so that
        // nesting in a hostile file costs no stack.
        if matches!(tag, 0x0064 | 0x0067 | 0x0068 | 0x2328) && path.len() <= 64 {
            scan_meta_constants(body, path, add);
        } else {
            constant(path, body, add);
        }
        path.pop();
        rest = after;
    }
}

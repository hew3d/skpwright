//! The ledger of undecoded content: every value that is carried or dropped
//! without being understood, counted by file and written as the table of
//! `docs/UNDECODED.md`.

use std::collections::{BTreeMap, BTreeSet};

use crate::archive_tree::{Body, Record};
use crate::carried::OpaqueField;
use crate::constants::{Handling, Literal, StreamField, Written, ARCHIVE, STREAM, XML};
use crate::settings::Camera;
use crate::{Container, Diagnostic, Dictionary, Error, RawModel, Release};

const TABLE_HEAD: &str = "| Row | Files | Occurrences | Distinct values | Examples | Remark |\n\
                          |---|---|---|---|---|---|\n";

/// The standing row: what no count over files can find.
const STANDING: &str = "fixed-length record lengths";

/// The header of the whole document, between its title and its table.
const HEADER: &str = "\
This ledger lists every value Skpwright reads from a `.skp` file without knowing what it means. It is generated from the tables the readers and writers use, so a row exists for each value the code handles this way and for no other. Files, occurrences and distinct values are counted over the corpus.

The first word of a row and the words of its remark say what happens to the value. A row marked \"opaque\", \"carried\" or \"field\" is a value the model holds for the file and writes back. A row marked \"constant\" or \"flag bits\" is a value the writers write as a constant, and its remark gives one of two outcomes. \"Kept while its owner is as read\": a file that holds another value keeps it through a write to the same container while its owner is unchanged, and a write that cannot keep it says so in a note (`docs/WRITING.md`). \"Reported as lost\": the value is one the writer does not keep (`docs/WRITING.md`), so another value there is reported when the file is read. \"Another value in N files\" counts the corpus files that differ from the constant.

The ledger leaves out the bytes that neither the model nor the file decides:

- the fields of the ZIP local and central headers, and the order of the archive entries;
- the header's magic and version strings;
- meta `0x6f`, `0x70`, `0x76` and `0x77`, and every other value the build table sets for the target release;
- the prefix and indentation of a dictionary's XML;
- the style items written for every style, and item 7010;
- a value the writer adds where a file has none;
- a stream field whose value follows from the release;
- the persistent ids of the stream container's ancillary objects, written as 0;
- the saved path a stream file stores as its document name.

A row whose counts are all 0 is a value the code handles and no corpus file holds.
";

/// The classes of the three tables of [`crate::constants`], each once, in
/// the order of the tables.
fn constant_classes() -> Vec<&'static str> {
    let mut out: Vec<&'static str> = Vec::new();
    let all = (ARCHIVE.iter().map(|r| r.class))
        .chain(XML.iter().map(|r| r.class))
        .chain(STREAM.iter().map(|r| r.class));
    for class in all {
        if !out.contains(&class) {
            out.push(class);
        }
    }
    out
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
    opaque
        .chain(carried.iter().map(|f| format!("carried {f}")))
        .chain(held.iter().chain(&fields).map(|n| n.to_string()))
        .chain(constant_classes().into_iter().map(str::to_string))
        .collect()
}

/// What the writer writes at a site of `class`, as a remark opens with it.
fn literal(class: &str) -> String {
    if let Some(row) = ARCHIVE.iter().find(|r| r.class == class) {
        return match row.written {
            Written::Bytes(b) | Written::HatchBlock(b) => format!("`{}`", hex(b)),
            Written::PerOrdinal(_) => "by position".into(),
            Written::FlagBits { .. } => "bits clear".into(),
            Written::Absent => "no record".into(),
            Written::Derived => "derived by the writer".into(),
        };
    }
    if let Some(row) = XML.iter().find(|r| r.class == class) {
        return match row.value {
            Some(_) if row.attribute.is_empty() => "the default hatch item".into(),
            Some(value) => format!("`{value}`"),
            None => "derived by the writer".into(),
        };
    }
    let Some(row) = STREAM.iter().find(|r| r.class == class) else {
        return String::new();
    };
    match row.literal {
        Literal::PerOrdinal(_) => "by position".into(),
        Literal::Derived => "derived by the writer".into(),
        // The releases differ in the length they store; the longest first.
        Literal::At(at) => {
            let mut held: Vec<&[u8]> = Vec::new();
            let stream = |r: &Release| r.container() == Container::Stream;
            for release in Release::ALL.into_iter().filter(stream) {
                if let Some(b) = at(release).filter(|b| !held.contains(b)) {
                    held.push(b);
                }
            }
            held.sort_by_key(|b| std::cmp::Reverse(b.len()));
            let Some(longest) = held.first() else {
                return String::new();
            };
            let shorter = if held.len() > 1 {
                ", shorter in some releases"
            } else {
                ""
            };
            let own = match row.field {
                StreamField::LayerZero | StreamField::LineStyleZero => {
                    " or a reference to its owner's own attribute container, written as 0"
                }
                _ => "",
            };
            format!("`{}`{shorter}{own}", hex(longest))
        }
    }
}

fn handling(class: &str) -> &'static str {
    let carried = (ARCHIVE.iter().map(|r| (r.class, r.handling)))
        .chain(XML.iter().map(|r| (r.class, r.handling)))
        .chain(STREAM.iter().map(|r| (r.class, r.handling)))
        .any(|(c, h)| c == class && h == Handling::Carry);
    if carried {
        "kept while its owner is as read"
    } else {
        "another value is reported as lost"
    }
}

/// The remark of the row `row`, which `other` files hold another value of.
/// `unheld` says that no committed file holds the row at all.
fn remark(row: &str, other: usize, unheld: bool) -> String {
    if !constant_classes().contains(&row) {
        return described(row).to_string();
    }
    let mut out = literal(row);
    let off17 = row
        .strip_prefix("constant stream rendering +")
        .and_then(|n| n.parse::<usize>().ok());
    if let Some(off17) = off17 {
        if let Some(tag) = crate::constants::rendering_pair(off17) {
            out.push_str(&format!(", pairs with {tag:#06x}"));
        }
        if off17 == crate::stream_file::RENDERING_LEN {
            let at = out.find(", shorter").unwrap_or(out.len());
            out.insert_str(at, " after the view's block");
        }
    }
    out.push_str(&format!(
        "; {}; another value in {other} files",
        handling(row)
    ));
    if unheld {
        out.push_str("; no committed file; synthetic test only");
    }
    out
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
    /// Files that hold another value than the one written, as reading
    /// them reports.
    other: usize,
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
        let mut other = BTreeSet::new();
        let scanned = scan(
            bytes,
            &mut |row, value| found.push((row.to_string(), value)),
            &mut other,
        );
        for class in other {
            self.0.entry(class).or_default().other += 1;
        }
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
        format!("# Undecoded ledger\n\n{HEADER}\n{}", self.render(true))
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
                remark(name, tally.other, whole && tally.files == 0)
            ));
        }
        if whole {
            out.push_str(&format!(
                "| {STANDING} | - | - | - | - | {} |\n",
                remark(STANDING, 0, false)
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
fn scan(
    bytes: &[u8],
    add: &mut dyn FnMut(&str, String),
    other: &mut BTreeSet<String>,
) -> Result<(), Error> {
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
                if let Some(constant) = class.strip_suffix(" holds another value") {
                    other.insert(constant.to_string());
                }
            }
            Diagnostic::UnusualValue { class, .. } => {
                other.insert(class.clone());
            }
            Diagnostic::UnreadValue { bytes, .. } => add("unread value", format!("{bytes:?}")),
            _ => {}
        }
    }
    for (class, value) in crate::patch::site_values(bytes)? {
        add(class, hex(&value));
    }
    if crate::detect_container(bytes) == Container::Archive {
        let doc = crate::ArchiveDocument::open(bytes)?;
        let dat = doc
            .entry("model.dat")
            .ok_or_else(|| Error::damaged("2026 container without model.dat".into()))?;
        // Every top-level record, as `site_values` reads them.
        for tree in Record::parse_model_dat_all(dat)? {
            scan_records(&tree, add);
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

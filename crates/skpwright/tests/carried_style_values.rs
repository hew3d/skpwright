//! Three values of a 2026-container file's styles that are written back
//! while their owner is as read (§16.14): the `file_name` of a watermark's
//! image, the variant type 5 of a color item, and the text of a style
//! record's `0x6b6e`. Everything here is read from written bytes.
//!
//! Witnesses: `2026/box.skp` holds the web app's watermark, whose image is
//! the entry `watermarks/SketchUp.png` with another `file_name`;
//! `2021/Clip2040_v1.skp`, `2024/startup_seed.skp`, `2025/SU_File.skp` and
//! `pairs/webapp/box-sty-airbrush.skp` hold color items of type 5. No
//! committed file holds a `0x6b6e` text, so it is added through `Document`,
//! as are a second watermark and a `file_name` of the current-settings
//! document's own.

#[path = "common/build_table.rs"]
mod build_table;
mod common;
#[path = "common/conformance.rs"]
mod conformance;
mod written;

use common::{corpus_bytes, model};
use skpwright::unstable::raw::RawModel as Model;
use skpwright::unstable::{
    ArchiveDocument as Document, ArchiveTarget, Build, Record, Revision, StreamDocument,
};
use skpwright::{Release, Watermark};
use written::*;

const BOX: &str = "2026/box.skp";
const CLIP: &str = "2021/Clip2040_v1.skp";
const SEED: &str = "2024/startup_seed.skp";
const SU_FILE: &str = "2025/SU_File.skp";
/// Many saved styles, each with the web app's watermark and type-5 items.
const MANY: &str = "pairs/webapp/box-sty-airbrush.skp";

const RELEASES: [Release; 7] = [
    Release::R2021,
    Release::R2022,
    Release::R2023,
    Release::R2024,
    Release::R2025,
    Release::R2026,
    Release::R2027,
];

fn parse(file: &[u8]) -> Model {
    Model::parse(file).unwrap()
}

fn to(m: &Model, target: ArchiveTarget) -> Vec<u8> {
    m.to_archive_with(target, env())
        .unwrap_or_else(|e| panic!("{target:?}: {e}"))
        .0
}

fn release(m: &Model, r: Release) -> Vec<u8> {
    to(m, ArchiveTarget::Release(r))
}

fn own_row(m: &Model) -> ArchiveTarget {
    ArchiveTarget::Build(Build::of_model(m).expect("a row"))
}

/// Own row, by content, revision 18.
fn other_targets(m: &Model) -> [ArchiveTarget; 3] {
    [
        own_row(m),
        ArchiveTarget::ByContent,
        ArchiveTarget::Revision(Revision::R18),
    ]
}

fn conforms(input: &Model, bytes: &[u8], what: &str) {
    let back = parse(bytes);
    let row = conformance::row_of(&back).unwrap_or_else(|| panic!("{what}: no row"));
    let found = conformance::violations(bytes, row, conformance::Mode::Written { input });
    assert!(found.is_empty(), "{what}: {found:?}");
}

fn document(bytes: &[u8], folder: &str) -> String {
    styles(bytes)
        .into_iter()
        .find(|s| s.0 == folder)
        .unwrap_or_else(|| panic!("no document {folder}"))
        .1
}

fn set_document(file: &[u8], folder: &str, f: impl FnOnce(String) -> String) -> Vec<u8> {
    let mut d = Document::open(file).unwrap();
    let path = format!("styles/{folder}/style.xml");
    let xml = String::from_utf8(d.entry(&path).unwrap().to_vec()).unwrap();
    d.set_entry(&path, f(xml).into_bytes());
    d.write().unwrap()
}

fn attr<'a>(tag: &'a str, name: &str) -> Option<&'a str> {
    let key = format!(" {name}=\"");
    let i = tag.find(&key)? + key.len();
    Some(&tag[i..i + tag[i..].find('"')?])
}

// ------------------------------------------------------ watermark file_name

/// A watermark image of a style document: the watermark's name, the last
/// component of the entry it names and its `file_name`.
#[derive(Debug, Clone, PartialEq, Eq)]
struct Image {
    name: String,
    entry: String,
    file_name: Option<String>,
}

fn images(xml: &str) -> Vec<Image> {
    let mut out = Vec::new();
    // Matched without the namespace prefix, which is numbered by order of
    // appearance: a document with stroke images has another one first.
    for part in xml.split(":screenimage ").skip(1) {
        // A space before the first attribute, as before the others.
        let head = &format!(" {}", &part[..part.find('>').expect("a tag")]);
        // The separator is self-closing and holds no image.
        if head.ends_with('/') {
            continue;
        }
        let at = part.find(":image ").expect("an image");
        let image = &part[at..at + part[at..].find('>').unwrap()];
        let path = attr(image, "path").expect("a path");
        out.push(Image {
            name: attr(head, "name").expect("a name").to_string(),
            entry: path.rsplit('/').next().unwrap().to_string(),
            file_name: attr(image, "file_name").map(str::to_string),
        });
    }
    out
}

/// The `file_name` of each image of each document, by folder.
fn file_names(bytes: &[u8]) -> Vec<(String, Vec<String>)> {
    styles(bytes)
        .into_iter()
        .map(|(folder, xml)| {
            let names = images(&xml)
                .into_iter()
                .map(|i| i.file_name.expect("a file_name"))
                .collect();
            (folder, names)
        })
        .collect()
}

fn names_of(bytes: &[u8], folder: &str) -> Vec<String> {
    file_names(bytes)
        .into_iter()
        .find(|s| s.0 == folder)
        .unwrap_or_else(|| panic!("no document {folder}"))
        .1
}

/// The entry names of the images of `folder`, which the writer puts where
/// it carries no `file_name`.
fn entries_of(bytes: &[u8], folder: &str) -> Vec<String> {
    images(&document(bytes, folder))
        .into_iter()
        .map(|i| i.entry)
        .collect()
}

fn assert_default_names(bytes: &[u8], folder: &str, what: &str) {
    assert_eq!(
        names_of(bytes, folder),
        entries_of(bytes, folder),
        "{what}: {folder}"
    );
}

const WEB_NAME: &str = "my_sketchup_watermark.png";

/// The folder of the active style's document.
fn active_folder(m: &Model) -> String {
    m.styles[m.active_style.expect("an active style")]
        .name
        .clone()
}

/// Passes before the change.
#[test]
fn the_witness_holds_a_file_name_apart_from_the_entry() {
    let data = corpus_bytes(BOX);
    let all = styles(&data);
    assert_eq!(all.len(), 2);
    for (folder, xml) in all {
        let got = images(&xml);
        assert_eq!(got.len(), 1, "{folder}");
        assert_eq!(got[0].entry, "SketchUp.png");
        assert_eq!(got[0].file_name.as_deref(), Some(WEB_NAME));
    }
}

#[test]
fn a_watermark_keeps_its_file_name_from_2023_on() {
    for file in [BOX, MANY] {
        let data = corpus_bytes(file);
        let m = parse(&data);
        let want = file_names(&data);
        assert!(want.iter().any(|s| s.1.iter().any(|n| n == WEB_NAME)));
        let mut targets = other_targets(&m).to_vec();
        targets.extend(RELEASES[2..].iter().map(|&r| ArchiveTarget::Release(r)));
        for target in targets {
            let out = to(&m, target);
            assert_eq!(file_names(&out), want, "{file} {target:?}");
            conforms(&m, &out, &format!("{file} {target:?}"));
        }
        assert_eq!(file_names(&written_at_24_web(&m)), want, "{file} 24 web");
    }
}

/// Passes before the change: 2021 and 2022 write no `file_name`.
#[test]
fn releases_without_the_attribute_write_no_file_name() {
    let m = model(BOX);
    for r in [Release::R2021, Release::R2022] {
        for (folder, xml) in styles(&release(&m, r)) {
            for i in images(&xml) {
                assert_eq!(i.file_name, None, "{r:?} {folder}");
            }
        }
    }
}

/// `box.skp` with a `file_name` of the current-settings document's own.
fn two_names_fixture() -> Vec<u8> {
    let data = corpus_bytes(BOX);
    let folder = format!("{}_1", active_folder(&parse(&data)));
    let file = set_document(&data, &folder, |xml| {
        assert!(xml.contains(WEB_NAME));
        xml.replace(WEB_NAME, "view_source.png")
    });
    assert_eq!(names_of(&file, &folder), ["view_source.png"]);
    file
}

#[test]
fn the_style_and_the_view_each_keep_their_own_file_name() {
    let file = two_names_fixture();
    let m = parse(&file);
    assert_eq!(file_names(&release(&m, Release::R2027)), file_names(&file));
}

#[test]
fn an_edited_watermark_of_the_view_loses_only_its_own_file_name() {
    let file = two_names_fixture();
    let style = active_folder(&parse(&file));
    let view = format!("{style}_1");
    type Edit = fn(&mut Watermark);
    let edits: [(&str, Edit); 2] = [
        ("name", |w| w.name.push('2')),
        // The same length: the bytes tell them apart, not the count.
        ("image", |w| {
            *w.image_bytes.as_mut().unwrap().last_mut().unwrap() ^= 1
        }),
    ];
    for (what, edit) in edits {
        let mut m = parse(&file);
        edit(&mut m.watermarks[0]);
        let out = release(&m, Release::R2027);
        assert_default_names(&out, &view, what);
        assert_eq!(names_of(&out, &style), [WEB_NAME], "{what}: the style");

        let mut m = parse(&file);
        let i = m.active_style.unwrap();
        edit(&mut m.styles[i].watermarks[0]);
        let out = release(&m, Release::R2027);
        assert_default_names(&out, &style, what);
        assert_eq!(
            names_of(&out, &view),
            ["view_source.png"],
            "{what}: the view"
        );
    }
}

#[test]
fn an_edit_beside_the_name_and_image_keeps_the_file_name() {
    let data = corpus_bytes(BOX);
    let mut m = parse(&data);
    let i = m.active_style.unwrap();
    for w in m.styles[i].watermarks.iter_mut().chain(&mut m.watermarks) {
        w.blend = 0.125;
        w.tiled = !w.tiled;
    }
    m.layers[0].visible = !m.layers[0].visible;
    let out = release(&m, Release::R2027);
    assert_eq!(file_names(&out), file_names(&data));
}

/// `box.skp` with a second watermark in the active style's document, after
/// the first, with its own name and `file_name`.
fn two_watermarks_fixture() -> Vec<u8> {
    let data = corpus_bytes(BOX);
    let folder = active_folder(&parse(&data));
    let file = set_document(&data, &folder, |xml| {
        let close = "</n0:screenimage>";
        let end = xml.find(close).expect("an entry") + close.len();
        let start = xml[..end].rfind("<n0:screenimage name=").unwrap();
        let entry = &xml[start..end];
        let name = format!("name=\"{}\"", attr(entry, "name").unwrap());
        let second = entry
            .replacen(&name, "name=\"Second\"", 1)
            .replace(WEB_NAME, "second_source.png");
        let count = xml.find(" count=\"").unwrap() + 8;
        let quote = count + xml[count..].find('"').unwrap();
        let n: usize = xml[count..quote].parse().unwrap();
        format!(
            "{}{}{}\n{second}{}",
            &xml[..count],
            n + 1,
            &xml[quote..end],
            &xml[end..]
        )
    });
    let m = parse(&file);
    let i = m.active_style.unwrap();
    assert_eq!(m.styles[i].watermarks.len(), 2);
    assert_eq!(names_of(&file, &folder), [WEB_NAME, "second_source.png"]);
    file
}

#[test]
fn two_watermarks_of_a_style_keep_their_own_file_names() {
    let file = two_watermarks_fixture();
    let m = parse(&file);
    assert_eq!(file_names(&release(&m, Release::R2027)), file_names(&file));
}

#[test]
fn reordered_or_removed_watermarks_lose_their_file_names() {
    let file = two_watermarks_fixture();
    let folder = active_folder(&parse(&file));
    let view = format!("{folder}_1");

    let mut m = parse(&file);
    let i = m.active_style.unwrap();
    m.styles[i].watermarks.swap(0, 1);
    let out = release(&m, Release::R2027);
    assert_default_names(&out, &folder, "swapped");
    assert_eq!(names_of(&out, &view), [WEB_NAME], "the view is as read");

    let mut m = parse(&file);
    m.styles[i].watermarks.truncate(1);
    let out = release(&m, Release::R2027);
    assert_eq!(names_of(&out, &folder), [WEB_NAME], "the one after removed");
}

/// A watermark keeps its `file_name` when one before it goes or comes.
#[test]
fn inserting_or_removing_a_watermark_keeps_the_others_file_names() {
    let file = two_watermarks_fixture();
    let folder = active_folder(&parse(&file));

    let mut m = parse(&file);
    let i = m.active_style.unwrap();
    m.styles[i].watermarks.remove(0);
    let out = release(&m, Release::R2027);
    assert_eq!(names_of(&out, &folder), ["second_source.png"], "removed");

    let mut m = parse(&file);
    let mut new = m.styles[i].watermarks[0].clone();
    new.name = "New".to_string();
    m.styles[i].watermarks.insert(0, new);
    let out = release(&m, Release::R2027);
    assert_eq!(
        names_of(&out, &folder)[1..],
        [WEB_NAME, "second_source.png"],
        "inserted"
    );
}

/// Keys are places in the style list.
#[test]
fn reordered_styles_lose_their_file_names() {
    let data = corpus_bytes(MANY);
    let mut m = parse(&data);
    let active = m.active_style.unwrap();
    let others: Vec<usize> = (0..m.styles.len()).filter(|&i| i != active).collect();
    let (a, b, c) = (others[0], others[1], others[2]);
    let folder = |i: usize| m.styles[i].name.clone();
    let (fa, fb, fc) = (folder(a), folder(b), folder(c));
    for i in [a, b, c] {
        assert!(!m.styles[i].watermarks.is_empty(), "a watermark");
    }
    m.styles.swap(a, b);
    let out = release(&m, Release::R2027);
    assert_default_names(&out, &fa, "swapped");
    assert_default_names(&out, &fb, "swapped");
    assert_eq!(names_of(&out, &fc), [WEB_NAME], "not moved");
}

/// Passes before the change.
#[test]
fn a_watermark_that_was_not_read_takes_the_entry_name() {
    let read = model(BOX);
    let built = Model {
        watermarks: read.watermarks.clone(),
        ..Default::default()
    };
    let out = release(&built, Release::R2027);
    let (current, _) = current_and_named(&out);
    for i in images(&current) {
        assert_eq!(i.file_name.as_deref(), Some(i.entry.as_str()), "built");
    }

    let stream = StreamDocument::from_model(&read, Release::R2017)
        .unwrap()
        .write();
    assert!(!stream
        .windows(WEB_NAME.len())
        .any(|w| w == WEB_NAME.as_bytes()));
    let out = release(&parse(&stream), Release::R2027);
    for (folder, _) in styles(&out) {
        assert_default_names(&out, &folder, "from a stream");
    }
}

#[test]
fn a_clone_carries_the_file_name() {
    let data = corpus_bytes(BOX);
    let m = parse(&data);
    let out = release(&m.clone(), Release::R2027);
    assert_eq!(file_names(&out), file_names(&data));
}

// ------------------------------------------------------- colour items type 5

/// The twelve ids that some files hold as type 5.
const TYPE_5: [u32; 12] = [
    1014, 2002, 2003, 4000, 4001, 4003, 7000, 7001, 7002, 7003, 7004, 7005,
];

/// The items of [`TYPE_5`] a document holds.
fn colours(xml: &str) -> Colours {
    TYPE_5
        .iter()
        .filter_map(|&id| value(xml, id).map(|(t, v)| (id, t, v)))
        .collect()
}

/// `(id, type, text)` of color items.
type Colours = Vec<(u32, u32, String)>;

fn all_colours(bytes: &[u8]) -> Vec<(String, Colours)> {
    styles(bytes)
        .into_iter()
        .map(|(folder, xml)| (folder, colours(&xml)))
        .collect()
}

fn types(bytes: &[u8], folder: &str) -> Vec<u32> {
    colours(&document(bytes, folder))
        .into_iter()
        .map(|c| c.1)
        .collect()
}

fn all_of(bytes: &[u8], folder: &str, kind: u32, what: &str) {
    let got = types(bytes, folder);
    assert!(!got.is_empty(), "{what}: {folder}");
    assert!(got.iter().all(|&t| t == kind), "{what}: {folder} {got:?}");
}

/// Passes before the change.
#[test]
fn the_witnesses_hold_type_5() {
    for file in [CLIP, SEED, SU_FILE, MANY] {
        let data = corpus_bytes(file);
        let got = all_colours(&data);
        for id in [2002, 2003, 1014, 7000] {
            assert!(
                got.iter()
                    .any(|s| s.1.iter().any(|c| c.0 == id && c.1 == 5)),
                "{file} {id}"
            );
        }
    }
}

/// Every release has these items, so each keeps the type and the value of
/// those it writes.
#[test]
fn colour_items_keep_type_5() {
    for file in [CLIP, SEED, SU_FILE, MANY] {
        let data = corpus_bytes(file);
        let m = parse(&data);
        let source = all_colours(&data);
        let check = |out: Vec<u8>, what: String| {
            for (folder, got) in all_colours(&out) {
                let want = &source
                    .iter()
                    .find(|s| s.0 == folder)
                    .unwrap_or_else(|| panic!("{what}: {folder}"))
                    .1;
                assert!(!got.is_empty(), "{what}: {folder}");
                for c in got {
                    let held = want.iter().find(|w| w.0 == c.0);
                    if let Some(held) = held {
                        assert_eq!(&c, held, "{what}: {folder}");
                    }
                }
            }
            conforms(&m, &out, &what);
        };
        for target in other_targets(&m) {
            let out = to(&m, target);
            assert_eq!(all_colours(&out), source, "{file} {target:?}");
            check(out, format!("{file} {target:?}"));
        }
        for r in RELEASES {
            check(release(&m, r), format!("{file} {r:?}"));
        }
    }
}

/// The type belongs to the style, not to the value it was read with.
#[test]
fn an_edited_colour_keeps_its_type() {
    let data = corpus_bytes(CLIP);
    let mut m = parse(&data);
    let folder = active_folder(&m);
    let i = m.active_style.unwrap();
    m.styles[i].settings.ground_color = [1, 2, 3, 255];
    m.layers[0].visible = !m.layers[0].visible;
    let out = release(&m, Release::R2027);
    all_of(&out, &folder, 5, "edited");
    all_of(&out, &format!("{folder}_1"), 5, "the current document");
}

#[test]
fn the_current_document_keeps_type_5_through_a_settings_edit() {
    let mut m = model(CLIP);
    let folder = format!("{}_1", active_folder(&m));
    let ro = m.rendering.as_mut().unwrap();
    ro.background[0] ^= 0xFF;
    all_of(&release(&m, Release::R2027), &folder, 5, "view edited");
}

/// The documents of the named styles and of the current settings hold what
/// each held.
#[test]
fn each_document_keeps_its_own_types() {
    let data = corpus_bytes(CLIP);
    let folder = active_folder(&parse(&data));
    let view = format!("{folder}_1");
    let fours = |xml: String| xml.replace("variant type=\"5\"", "variant type=\"4\"");
    for (four, five) in [(&folder, &view), (&view, &folder)] {
        let file = set_document(&data, four, fours);
        let out = release(&parse(&file), Release::R2027);
        all_of(&out, four, 4, "read as 4");
        all_of(&out, five, 5, "read as 5");
    }
}

#[test]
fn a_style_with_another_guid_takes_type_4() {
    let mut m = model(CLIP);
    let folder = active_folder(&m);
    let i = m.active_style.unwrap();
    m.styles[i].guid = "00112233445566778899aabbccddeeff".to_string();
    let out = release(&m, Release::R2027);
    all_of(&out, &folder, 4, "guid");
    all_of(&out, &format!("{folder}_1"), 4, "guid");
}

/// Passes before the change in part: the moved styles hold 4.
#[test]
fn reordered_styles_take_type_4() {
    let mut m = model(MANY);
    let active = m.active_style.unwrap();
    let others: Vec<usize> = (0..m.styles.len()).filter(|&i| i != active).collect();
    let (a, b, c) = (others[0], others[1], others[2]);
    let folder = |i: usize| m.styles[i].name.clone();
    let (fa, fb, fc) = (folder(a), folder(b), folder(c));
    m.styles.swap(a, b);
    let out = release(&m, Release::R2027);
    all_of(&out, &fa, 4, "swapped");
    all_of(&out, &fb, 4, "swapped");
    all_of(&out, &fc, 5, "not moved");
}

/// Passes before the change.
#[test]
fn a_model_without_read_types_takes_type_4() {
    let read = model(CLIP);
    let built = Model {
        styles: read.styles.clone(),
        active_style: read.active_style,
        ..Default::default()
    };
    let stream = StreamDocument::from_model(&read, Release::R2017)
        .unwrap()
        .write();
    for (what, m) in [("built", built), ("from a stream", parse(&stream))] {
        for (folder, got) in all_colours(&release(&m, Release::R2027)) {
            for c in got {
                assert_eq!(c.1, 4, "{what}: {folder} {}", c.0);
            }
        }
    }
}

#[test]
fn a_clone_carries_the_types() {
    let m = model(CLIP);
    let folder = active_folder(&m);
    all_of(&release(&m.clone(), Release::R2027), &folder, 5, "clone");
}

// --------------------------------------------------------- the 0x6b6e text

/// The `0x6b6e` of each saved style record, in list order.
fn saved_texts(bytes: &[u8]) -> Vec<String> {
    let w = root(bytes);
    let lists = all_below(&w, 0x6979);
    assert_eq!(lists.len(), 1);
    all_below(lists[0], 0x6B6E)
        .iter()
        .map(|r| r.text())
        .collect()
}

/// The `0x6b6e` of the current-settings record (`0x697b`).
fn current_text(bytes: &[u8]) -> String {
    let w = root(bytes);
    let found = all_below(&w, 0x697B);
    assert_eq!(found.len(), 1);
    let texts = all_below(found[0], 0x6B6E);
    assert_eq!(texts.len(), 1);
    texts[0].text()
}

const CURRENT: &str = "kept text of the current settings";

fn kept(i: usize) -> String {
    format!("kept text of style {i}")
}

/// `file` with a text of its own in the `0x6b6e` of every saved style
/// record, and in the current-settings record when `current` is given.
fn with_texts(file: &[u8], saved: bool, current: Option<&str>) -> Vec<u8> {
    fn visit(r: &mut Record, under: u16, f: &mut dyn FnMut(&mut Record, u16)) {
        let under = if matches!(r.tag, 0x6979 | 0x697B) {
            r.tag
        } else {
            under
        };
        if r.tag == 0x6B6E {
            f(r, under);
        } else if let Some(kids) = r.children_mut() {
            for k in kids {
                visit(k, under, f);
            }
        }
    }
    let mut d = Document::open(file).unwrap();
    let mut tree = d.tree().unwrap();
    let mut n = 0;
    visit(&mut tree, 0, &mut |r, under| match (under, current) {
        (0x6979, _) if saved => {
            *r = Record::string(0x6B6E, &kept(n));
            n += 1;
        }
        (0x697B, Some(text)) => *r = Record::string(0x6B6E, text),
        _ => {}
    });
    d.set_tree(&tree);
    d.write().unwrap()
}

/// `box-sty-airbrush.skp`, a text in every style record.
fn text_fixture() -> Vec<u8> {
    let data = corpus_bytes(MANY);
    let file = with_texts(&data, true, Some(CURRENT));
    let m = parse(&file);
    assert!(m.styles.len() > 3);
    assert_eq!(saved_texts(&file).len(), m.styles.len());
    assert_eq!(saved_texts(&file)[1], kept(1));
    assert_eq!(current_text(&file), CURRENT);
    // The documents' descriptions are the ones read.
    assert_eq!(m.styles, parse(&data).styles);
    file
}

#[test]
fn each_style_record_keeps_its_text() {
    let file = text_fixture();
    let m = parse(&file);
    let want = saved_texts(&file);
    let mut targets = other_targets(&m).to_vec();
    targets.extend(RELEASES.iter().map(|&r| ArchiveTarget::Release(r)));
    for target in targets {
        let out = to(&m, target);
        assert_eq!(saved_texts(&out), want, "{target:?}");
        assert_eq!(current_text(&out), CURRENT, "{target:?}");
        conforms(&m, &out, &format!("{target:?}"));
    }
}

/// The two that hold a text of their own are kept apart.
#[test]
fn the_current_record_and_the_saved_ones_are_kept_apart() {
    let data = corpus_bytes(BOX);
    let file = with_texts(&data, false, Some(CURRENT));
    let out = release(&parse(&file), Release::R2027);
    assert_eq!(current_text(&out), CURRENT);
    assert_eq!(saved_texts(&out), saved_texts(&data));

    let file = with_texts(&data, true, None);
    let out = release(&parse(&file), Release::R2027);
    assert_eq!(current_text(&out), "");
    assert_eq!(saved_texts(&out), [kept(0)]);
}

#[test]
fn a_clone_carries_the_texts() {
    let file = text_fixture();
    let m = parse(&file);
    let out = release(&m.clone(), Release::R2027);
    assert_eq!(saved_texts(&out), saved_texts(&file));
    assert_eq!(current_text(&out), CURRENT);
}

/// Two styles that are not the active one.
fn two_others(m: &Model) -> (usize, usize) {
    let active = m.active_style.unwrap();
    let mut others = (0..m.styles.len()).filter(|&i| i != active);
    (others.next().unwrap(), others.next().unwrap())
}

#[test]
fn a_style_with_another_guid_loses_only_its_own_text() {
    let file = text_fixture();
    let mut m = parse(&file);
    let (a, _) = two_others(&m);
    m.styles[a].guid = "00112233445566778899aabbccddeeff".to_string();
    let out = release(&m, Release::R2027);
    let mut want = saved_texts(&file);
    want[a].clear();
    assert_eq!(saved_texts(&out), want);
    assert_eq!(current_text(&out), CURRENT, "the active style is as read");

    let mut m = parse(&file);
    let active = m.active_style.unwrap();
    m.styles[active].guid = "00112233445566778899aabbccddeeff".to_string();
    let out = release(&m, Release::R2027);
    let mut want = saved_texts(&file);
    want[active].clear();
    assert_eq!(saved_texts(&out), want);
    assert_eq!(current_text(&out), "", "the current settings' style");
}

/// A reader takes the record's text where the document has no description,
/// so a text kept beside an emptied description would bring the old one
/// back.
#[test]
fn a_style_with_an_edited_description_loses_only_its_own_text() {
    let file = text_fixture();
    for text in ["", "Edited"] {
        let mut m = parse(&file);
        let (a, _) = two_others(&m);
        m.styles[a].description = text.to_string();
        let out = release(&m, Release::R2027);
        let mut want = saved_texts(&file);
        want[a].clear();
        assert_eq!(saved_texts(&out), want, "{text:?}");
        assert_eq!(parse(&out).styles[a].description, text);
    }
}

#[test]
fn reordered_styles_lose_their_texts() {
    let file = text_fixture();
    let mut m = parse(&file);
    let (a, b) = two_others(&m);
    m.styles.swap(a, b);
    let out = release(&m, Release::R2027);
    let mut want = saved_texts(&file);
    want[a].clear();
    want[b].clear();
    assert_eq!(saved_texts(&out), want);
    assert_eq!(current_text(&out), CURRENT, "the active style is in place");
}

#[test]
fn another_active_style_drops_the_current_text() {
    let file = text_fixture();
    let mut m = parse(&file);
    let (a, _) = two_others(&m);
    m.active_style = Some(a);
    let out = release(&m, Release::R2027);
    assert_eq!(current_text(&out), "");
    assert_eq!(saved_texts(&out), saved_texts(&file));
}

/// Passes before the change.
#[test]
fn a_model_without_read_texts_writes_none() {
    let read = parse(&text_fixture());
    let built = Model {
        styles: read.styles.clone(),
        active_style: read.active_style,
        ..Default::default()
    };
    let stream = StreamDocument::from_model(&read, Release::R2017)
        .unwrap()
        .write();
    assert!(!stream
        .windows(CURRENT.len())
        .any(|w| w == CURRENT.as_bytes()));
    for (what, m) in [("built", built), ("from a stream", parse(&stream))] {
        let out = release(&m, Release::R2027);
        assert!(saved_texts(&out).iter().all(String::is_empty), "{what}");
        assert_eq!(current_text(&out), "", "{what}");
    }
}

// ----------------------------------------------------- watermark image ids

/// Three overlay watermarks, their images numbered 1, 2 and 3 in the named
/// document and in that of the current settings.
const OVERLAYS: &str = "pairs/make2017-web/d17-wm-two-overlay.skp";

/// The `id` of each image of each document, by folder.
fn image_ids(bytes: &[u8]) -> Vec<(String, Vec<String>)> {
    styles(bytes)
        .into_iter()
        .map(|(folder, xml)| {
            let ids = xml
                .split("<n0:image ")
                .skip(1)
                .map(|t| {
                    let tag = format!(" {}", &t[..t.find('>').expect("a tag")]);
                    attr(&tag, "id").expect("an id").to_string()
                })
                .collect();
            (folder, ids)
        })
        .collect()
}

fn assert_ids(bytes: &[u8], want: [[&str; 3]; 2], what: &str) {
    let got = image_ids(bytes);
    assert_eq!(got.len(), 2, "{what}: {got:?}");
    for (folder, ids) in got {
        let at = folder.ends_with("_1") as usize;
        assert_eq!(ids, want[at], "{what}: {folder}");
    }
}

/// `file` with the images of each document numbered `want`, the named one
/// first.
fn renumbered(file: &[u8], want: [[&str; 3]; 2]) -> Vec<u8> {
    let mut out = file.to_vec();
    for (folder, _) in styles(file) {
        let ids = want[folder.ends_with("_1") as usize];
        out = set_document(&out, &folder, |mut xml| {
            // By way of a placeholder, so that no number is replaced twice.
            for i in 0..ids.len() {
                let old = format!("<n0:image id=\"{}\"", i + 1);
                assert_eq!(xml.matches(&old).count(), 1, "{old}");
                xml = xml.replace(&old, &format!("<n0:image id=\"#{i}\""));
            }
            for (i, id) in ids.iter().enumerate() {
                let new = format!("<n0:image id=\"{id}\"");
                xml = xml.replace(&format!("<n0:image id=\"#{i}\""), &new);
            }
            xml
        });
    }
    assert_ids(&out, want, "the fixture");
    out
}

const POSITIONS: [[&str; 3]; 2] = [["1", "2", "3"], ["1", "2", "3"]];
/// No number at its image's position, and the two documents apart.
const OTHER: [[&str; 3]; 2] = [["16", "6", "9"], ["21", "7", "12"]];

#[test]
fn watermark_images_keep_their_ids() {
    let data = corpus_bytes(OVERLAYS);
    assert_ids(&data, POSITIONS, "the witness");
    for (file, want) in [(data.clone(), POSITIONS), (renumbered(&data, OTHER), OTHER)] {
        let m = parse(&file);
        for target in [own_row(&m), ArchiveTarget::Release(Release::R2027)] {
            let out = to(&m, target);
            assert_ids(&out, want, &format!("{target:?}"));
            let again = parse(&out);
            assert_ids(&to(&again, own_row(&again)), want, "twice");
        }
    }
}

/// The fingerprint takes the watermark's name and its image: one that is no
/// longer as read takes its position, the others keep their ids.
#[test]
fn an_edited_watermark_takes_its_position_as_its_id() {
    let file = renumbered(&corpus_bytes(OVERLAYS), OTHER);
    type Edit = fn(&mut Watermark);
    let edits: [(&str, Edit); 2] = [
        ("name", |w| w.name.push('x')),
        ("image", |w| {
            *w.image_bytes.as_mut().unwrap().last_mut().unwrap() ^= 1
        }),
    ];
    for (what, edit) in edits {
        let mut m = parse(&file);
        let style = m.active_style.expect("an active style");
        edit(&mut m.styles[style].watermarks[1]);
        edit(&mut m.watermarks[1]);
        let out = to(&m, own_row(&m));
        assert_ids(&out, [["16", "2", "9"], ["21", "2", "12"]], what);
    }
}

/// An edited watermark's position can be the id another one keeps: the
/// kept id stays, and the edited one takes a number no other image of the
/// document has.
#[test]
fn an_edited_watermark_never_repeats_a_kept_id() {
    type Case = (&'static str, [&'static str; 3], &'static [usize]);
    let cases: [Case; 4] = [
        ("an earlier id", ["2", "3", "4"], &[1]),
        ("a later id", ["16", "1", "9"], &[0]),
        ("two edited", ["3", "8", "9"], &[1, 2]),
        ("the next number too", ["2", "7", "1"], &[1]),
    ];
    for (what, ids, edited) in cases {
        let file = renumbered(&corpus_bytes(OVERLAYS), [ids, ids]);
        let mut m = parse(&file);
        let style = m.active_style.expect("an active style");
        for &i in edited {
            m.styles[style].watermarks[i].name.push('x');
            m.watermarks[i].name.push('x');
        }
        let got = image_ids(&to(&m, own_row(&m)));
        assert_eq!(got.len(), 2, "{what}: {got:?}");
        for (folder, out) in got {
            assert_eq!(out.len(), 3, "{what}: {folder}");
            for i in (0..3).filter(|i| !edited.contains(i)) {
                assert_eq!(out[i], ids[i], "{what}: {folder}: image {i} of {out:?}");
            }
            let mut unique = out.clone();
            unique.sort();
            unique.dedup();
            assert_eq!(unique.len(), 3, "{what}: {folder}: {out:?}");
        }
    }
}

/// A watermark keeps its image's id when one before it goes or comes.
#[test]
fn inserting_or_removing_a_watermark_keeps_the_others_ids() {
    let file = renumbered(&corpus_bytes(OVERLAYS), OTHER);

    let mut m = parse(&file);
    let style = m.active_style.expect("an active style");
    m.styles[style].watermarks.remove(0);
    m.watermarks.remove(0);
    for (folder, ids) in image_ids(&to(&m, own_row(&m))) {
        let at = folder.ends_with("_1") as usize;
        assert_eq!(ids, OTHER[at][1..], "removed: {folder}");
    }

    let mut m = parse(&file);
    let mut new = m.watermarks[0].clone();
    new.name = "New".to_string();
    m.styles[style].watermarks.insert(0, new.clone());
    m.watermarks.insert(0, new);
    for (folder, ids) in image_ids(&to(&m, own_row(&m))) {
        let at = folder.ends_with("_1") as usize;
        assert_eq!(ids[1..], OTHER[at], "inserted: {folder}");
        assert!(!ids[1..].contains(&ids[0]), "inserted: {folder}: {ids:?}");
    }
}

#[test]
fn a_watermark_that_was_not_read_takes_its_position_as_its_id() {
    let read = model(OVERLAYS);
    let built = Model {
        watermarks: read.watermarks.clone(),
        ..Default::default()
    };
    let stream = StreamDocument::from_model(&read, Release::R2017)
        .unwrap()
        .write();
    for (what, m) in [("built", built), ("from a stream", parse(&stream))] {
        let out = release(&m, Release::R2027);
        let (current, _) = current_and_named(&out);
        let ids: Vec<&str> = current
            .split("<n0:image ")
            .skip(1)
            .map(|t| {
                let at = t.find("id=\"").expect("an id") + 4;
                &t[at..at + t[at..].find('"').unwrap()]
            })
            .collect();
        assert_eq!(ids, ["1", "2", "3"], "{what}");
    }
}

/// The (watermark name, image `id`, `file_name`) of each image of `folder`.
fn identities(bytes: &[u8], folder: &str) -> Vec<(String, String, String)> {
    document(bytes, folder)
        .split(":screenimage ")
        .skip(1)
        .filter_map(|part| {
            let head = format!(" {}", &part[..part.find('>')?]);
            let at = part.find(":image ").filter(|_| !head.ends_with('/'))?;
            let image = &part[at..at + part[at..].find('>')?];
            Some((
                attr(&head, "name")?.to_string(),
                attr(image, "id")?.to_string(),
                attr(image, "file_name")?.to_string(),
            ))
        })
        .collect()
}

/// `box.skp` whose active style holds the watermarks P, B, A, B, Q, the two
/// B alike in name and image, each with an `id` and a `file_name` of its
/// own.
fn five_watermarks_fixture() -> Vec<u8> {
    let data = corpus_bytes(BOX);
    let folder = active_folder(&parse(&data));
    set_document(&data, &folder, |xml| {
        let close = "</n0:screenimage>";
        let end = xml.find(close).expect("an entry") + close.len();
        let start = xml[..end].rfind("<n0:screenimage name=").unwrap();
        let entry = &xml[start..end];
        let name = format!("name=\"{}\"", attr(entry, "name").unwrap());
        let image = &entry[entry.find(":image ").unwrap()..];
        let id = format!("id=\"{}\"", attr(image, "id").unwrap());
        let five: Vec<String> = ["P", "B", "A", "B", "Q"]
            .iter()
            .enumerate()
            .map(|(i, n)| {
                entry
                    .replacen(&name, &format!("name=\"{n}\""), 1)
                    .replacen(&id, &format!("id=\"{}\"", i + 11), 1)
                    .replace(WEB_NAME, &format!("source{}.png", i + 11))
            })
            .collect();
        let count = xml.find(" count=\"").unwrap() + 8;
        let quote = count + xml[count..].find('"').unwrap();
        let n: usize = xml[count..quote].parse().unwrap();
        format!(
            "{}{}{}{}{}",
            &xml[..count],
            n + 4,
            &xml[quote..start],
            five.join("\n"),
            &xml[end..]
        )
    })
}

#[test]
fn removals_around_two_identical_watermarks_keep_the_survivors_values() {
    let file = five_watermarks_fixture();
    let mut m = parse(&file);
    let i = m.active_style.unwrap();
    let folder = active_folder(&m);
    let expected = |ids: &[(&str, u32)]| -> Vec<(String, String, String)> {
        ids.iter()
            .map(|&(n, id)| (n.to_string(), id.to_string(), format!("source{id}.png")))
            .collect()
    };
    let all = [("P", 11), ("B", 12), ("A", 13), ("B", 14), ("Q", 15)];
    assert_eq!(identities(&file, &folder), expected(&all));

    // P, the first B and Q go; A and the second B keep their order.
    let list = &mut m.styles[i].watermarks;
    assert_eq!(list.len(), 5);
    list.remove(4);
    list.remove(1);
    list.remove(0);
    let out = release(&m, Release::R2027);
    assert_eq!(identities(&out, &folder), expected(&[("A", 13), ("B", 14)]));
}

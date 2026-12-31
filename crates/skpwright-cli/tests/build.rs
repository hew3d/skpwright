//! `skpwright build`, which writes a `.skp` file from a JSON document, and
//! the options of `skpwright json` that leave parts of the document out.

use std::path::{Path, PathBuf};

use skpwright::{JsonOptions, Model, NoteKind, Release, WriteOptions};
use skpwright_cli::{run, FAILED, OK, USAGE};

struct Ran {
    code: i32,
    out: String,
    err: String,
}

fn skpwright(args: &[&str]) -> Ran {
    let (mut out, mut err) = (Vec::new(), Vec::new());
    let code = run(args, &mut out, &mut err);
    Ran {
        code,
        out: String::from_utf8_lossy(&out).into_owned(),
        err: String::from_utf8_lossy(&err).into_owned(),
    }
}

fn house() -> String {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../corpus/2017/house.skp")
        .to_string_lossy()
        .into_owned()
}

/// A directory of this test's own, removed when the test ends.
struct Scratch(PathBuf);

impl Scratch {
    fn new(name: &str) -> Scratch {
        let dir =
            std::env::temp_dir().join(format!("skpwright-build-{}-{name}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        Scratch(dir)
    }
    fn path(&self, name: &str) -> String {
        self.0.join(name).to_string_lossy().into_owned()
    }
    /// The path of a new file `name` holding `text`.
    fn file(&self, name: &str, text: impl AsRef<[u8]>) -> String {
        let path = self.path(name);
        std::fs::write(&path, text).unwrap();
        path
    }
}

impl Drop for Scratch {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

/// What `skpwright json` prints for `file` under `options`.
fn json_of(options: &[&str], file: &str) -> String {
    let mut args = vec!["json"];
    args.extend_from_slice(options);
    args.push(file);
    let r = skpwright(&args);
    assert_eq!(r.code, OK, "{args:?}: {}", r.err);
    assert!(r.err.is_empty(), "{args:?}: {}", r.err);
    r.out
}

fn model_of(file: &str) -> Model {
    Model::parse(&std::fs::read(file).unwrap()).unwrap_or_else(|e| panic!("{file}: {e}"))
}

/// The note lines of a run, in order.
fn notes(err: &str) -> Vec<&str> {
    err.lines()
        .filter_map(|l| l.strip_prefix("skpwright: note: "))
        .collect()
}

/// `text` with the first `from` replaced, which must be there.
fn edited(text: &str, from: &str, to: &str) -> String {
    assert!(text.contains(from), "the document holds no {from}");
    text.replacen(from, to, 1)
}

/// The signatures base64 gives a JPEG and a PNG.
fn holds_an_encoded_image(text: &str) -> bool {
    text.contains("\"/9j/") || text.contains("\"iVBORw0KGgo")
}

fn options(binary: bool, carried: bool) -> JsonOptions {
    let mut o = JsonOptions::default();
    o.binary = binary;
    o.carried = carried;
    o
}

// ---- json --no-binary, --no-carried

#[test]
fn json_without_options_holds_bytes_and_the_carried_section() {
    let text = json_of(&[], &house());
    assert!(holds_an_encoded_image(&text));
    assert!(text.contains("\"carried\":"));
    assert!(!text.contains("{\"omitted\":"));
}

#[test]
fn json_no_binary_omits_every_byte_value() {
    let text = json_of(&["--no-binary"], &house());
    assert!(!holds_an_encoded_image(&text));
    assert!(text.contains("{\"omitted\":"));
    let want = model_of(&house()).to_json_with(&options(false, true));
    assert!(text == format!("{want}\n"), "not the library's document");
}

#[test]
fn json_no_carried_leaves_the_carried_section_out() {
    let text = json_of(&["--no-carried"], &house());
    assert!(!text.contains("\"carried\":"));
    assert!(holds_an_encoded_image(&text));
    let want = model_of(&house()).to_json_with(&options(true, false));
    assert!(text == format!("{want}\n"), "not the library's document");
}

#[test]
fn json_takes_both_options_together_in_either_order() {
    let want = model_of(&house()).to_json_with(&options(false, false));
    for flags in [
        ["--no-binary", "--no-carried"],
        ["--no-carried", "--no-binary"],
    ] {
        let text = json_of(&flags, &house());
        assert!(!text.contains("\"carried\":"), "{flags:?}");
        assert!(!holds_an_encoded_image(&text), "{flags:?}");
        assert!(text == format!("{want}\n"), "{flags:?}");
    }
}

#[test]
fn json_help_lists_its_options() {
    let r = skpwright(&["json", "--help"]);
    assert_eq!(r.code, OK);
    for flag in ["--no-binary", "--no-carried"] {
        assert!(r.out.contains(flag), "{flag}: {}", r.out);
    }
}

// ---- build

#[test]
fn build_is_listed_and_has_its_own_page() {
    let top = skpwright(&["--help"]);
    assert!(
        top.out
            .lines()
            .any(|l| l.trim_start().starts_with("build ")),
        "{}",
        top.out
    );
    for args in [["build", "--help"], ["build", "-h"], ["help", "build"]] {
        let r = skpwright(&args);
        assert_eq!(r.code, OK, "{args:?}: {}", r.err);
        assert!(r.out.starts_with("skpwright build "), "{args:?}: {}", r.out);
        for word in ["USAGE", "EXAMPLE", "--to", "-f, --force", "-h, --help"] {
            assert!(r.out.contains(word), "{args:?} lacks {word}: {}", r.out);
        }
        assert!(r.err.is_empty(), "{args:?}");
    }
}

#[test]
fn build_to_2017_holds_what_convert_to_2017_writes() {
    let dir = Scratch::new("round-trip");
    let input = dir.file("h.json", json_of(&[], &house()));
    let (built, direct) = (dir.path("h.skp"), dir.path("d.skp"));
    let r = skpwright(&["build", "--to", "2017", &input, &built]);
    assert_eq!(r.code, OK, "{}", r.err);
    assert!(r.out.is_empty(), "{}", r.out);
    assert!(r.err.contains("written as"), "{}", r.err);
    assert!(r.err.contains("(2017)"), "{}", r.err);
    let c = skpwright(&["convert", "--to", "2017", &house(), &direct]);
    assert_eq!(c.code, OK, "{}", c.err);

    assert_eq!(model_of(&built).release(), Some(Release::R2017));
    assert_eq!(notes(&r.err), notes(&c.err));
    // The two files differ in the header's save time and seed only, which
    // no value of the document shows.
    assert!(
        json_of(&[], &built) == json_of(&[], &direct),
        "the built file differs from the converted one"
    );
}

#[test]
fn build_without_to_writes_the_latest_release_and_prints_its_notes() {
    let dir = Scratch::new("latest");
    let input = dir.file("h.json", json_of(&[], &house()));
    let (built, direct) = (dir.path("h.skp"), dir.path("d.skp"));
    let r = skpwright(&["build", &input, &built]);
    assert_eq!(r.code, OK, "{}", r.err);
    let c = skpwright(&["convert", &house(), &direct]);
    assert_eq!(c.code, OK, "{}", c.err);

    assert_eq!(model_of(&built).release(), Some(Release::LATEST));
    // house.skp has points the 2026 container does not store.
    assert!(!notes(&c.err).is_empty());
    assert_eq!(notes(&r.err), notes(&c.err));
    let mesh = |file: &str| skpwright(&["mesh", file]).out;
    assert!(mesh(&built) == mesh(&direct), "the geometry differs");
}

#[test]
fn build_quiet_prints_nothing() {
    let dir = Scratch::new("quiet");
    let input = dir.file("h.json", json_of(&[], &house()));
    let built = dir.path("h.skp");
    let r = skpwright(&["--quiet", "build", "--to", "5", &input, &built]);
    assert_eq!(r.code, OK, "{}", r.err);
    assert!(r.out.is_empty() && r.err.is_empty(), "{}{}", r.out, r.err);
    assert_eq!(model_of(&built).release().map(|r| r.number()), Some(5));
}

#[test]
fn build_writes_a_renamed_material_and_notes_only_what_it_replaces() {
    const OLD: &str = "[Translucent Glass Tinted]";
    const NEW: &str = "Renamed by hand";
    let dir = Scratch::new("rename");
    let text = json_of(&[], &house());
    let plain = dir.file("h.json", &text);
    let renamed = edited(
        &text,
        &format!("\"name\":\"{OLD}\""),
        &format!("\"name\":\"{NEW}\""),
    );
    let input = dir.file("renamed.json", &renamed);
    let base = skpwright(&["build", "--to", "2017", &plain, &dir.path("p.skp")]);
    assert_eq!(base.code, OK, "{}", base.err);
    let built = dir.path("renamed.skp");
    let r = skpwright(&["build", "--to", "2017", &input, &built]);
    assert_eq!(r.code, OK, "{}", r.err);

    let model = model_of(&built);
    let names: Vec<String> = model
        .materials()
        .map(|id| model.material(id).unwrap().name().to_string())
        .collect();
    assert!(names.iter().any(|n| n == NEW), "{names:?}");
    assert!(!names.iter().any(|n| n == OLD), "{names:?}");
    assert!(json_of(&[], &built).contains(&format!("\"name\":\"{NEW}\"")));

    // What the write says of the document, from the library.
    let loaded = Model::from_json(&renamed).unwrap();
    let written = loaded
        .model
        .to_bytes(&WriteOptions::new().release(Release::R2017))
        .unwrap();
    let want: Vec<String> = loaded
        .notes
        .iter()
        .chain(&written.notes)
        .map(|n| n.to_string())
        .collect();
    assert_eq!(notes(&r.err), want);
    let plain_notes = notes(&base.err);
    for note in loaded.notes.iter().chain(&written.notes) {
        assert!(
            plain_notes.contains(&note.to_string().as_str())
                || matches!(note.kind(), NoteKind::CarriedValueReplaced(_)),
            "{note}"
        );
    }
}

#[test]
fn build_prints_the_notes_of_the_load() {
    let dir = Scratch::new("load-note");
    let text = edited(
        &json_of(&[], &house()),
        "\"carried\":\"",
        "\"carried\":\"AAAA",
    );
    let loaded = Model::from_json(&text).unwrap();
    assert_eq!(loaded.notes.len(), 1, "{:?}", loaded.notes);
    assert_eq!(loaded.notes[0].kind(), NoteKind::CarriedSectionIgnored);
    let input = dir.file("damaged.json", &text);
    let r = skpwright(&["build", "--to", "2017", &input, &dir.path("o.skp")]);
    assert_eq!(r.code, OK, "{}", r.err);
    let want = loaded.notes[0].to_string();
    assert!(notes(&r.err).contains(&want.as_str()), "{}", r.err);
}

#[test]
fn build_takes_a_document_without_the_carried_section() {
    let dir = Scratch::new("no-carried");
    let input = dir.file("h.json", json_of(&["--no-carried"], &house()));
    let built = dir.path("h.skp");
    let r = skpwright(&["build", "--to", "2017", &input, &built]);
    assert_eq!(r.code, OK, "{}", r.err);
    let count = |m: &Model| (m.materials().count(), m.definitions().count());
    assert_eq!(count(&model_of(&built)), count(&model_of(&house())));
}

/// `build` of `text` fails, naming the input and saying what the library
/// says of it, and writes nothing. Returns stderr.
fn refused(name: &str, text: &str) -> String {
    let dir = Scratch::new(name);
    let input = dir.file("in.json", text);
    let output = dir.path("out.skp");
    let r = skpwright(&["build", "--to", "2017", &input, &output]);
    assert_eq!(r.code, FAILED, "{}", r.err);
    assert!(r.out.is_empty(), "{}", r.out);
    let why = Model::from_json(text).unwrap_err().to_string();
    assert!(
        r.err.starts_with(&format!("skpwright: {input}: ")),
        "{}",
        r.err
    );
    assert!(r.err.contains(&why), "{why} is not in {}", r.err);
    assert!(!Path::new(&output).exists(), "a file was written");
    r.err
}

#[test]
fn build_refuses_a_misspelled_key_by_its_path() {
    let text = edited(&json_of(&[], &house()), "\"opacity\":", "\"opactiy\":");
    let err = refused("misspelled", &text);
    assert!(err.contains("/materials/0/opactiy"), "{err}");
}

#[test]
fn build_refuses_a_document_without_its_bytes_naming_an_omitted_value() {
    let err = refused("no-binary", &json_of(&["--no-binary"], &house()));
    // The path of the value, then what is wrong with it.
    assert!(err.contains(": /"), "{err}");
    assert!(err.contains("left out"), "{err}");
}

#[test]
fn build_refuses_what_is_no_json() {
    refused("junk", "not a document");
}

#[test]
fn build_refuses_an_input_that_cannot_be_read() {
    let dir = Scratch::new("absent");
    let output = dir.path("out.skp");
    let binary = dir.file("binary.json", [0xff, 0xfe, 0x00]);
    for input in [dir.path("absent.json"), binary] {
        let r = skpwright(&["build", &input, &output]);
        assert_eq!(r.code, FAILED, "{input}: {}", r.err);
        assert!(r.err.starts_with("skpwright: "), "{}", r.err);
        assert!(r.err.contains(&input), "{}", r.err);
        assert!(!r.err.contains("USAGE"), "{}", r.err);
        assert!(!Path::new(&output).exists());
    }
}

#[test]
fn build_refuses_to_replace_a_file_without_force() {
    let dir = Scratch::new("force");
    let input = dir.file("h.json", json_of(&[], &house()));
    let output = dir.file("out.skp", "mine");
    let r = skpwright(&["build", &input, &output]);
    assert_eq!(r.code, FAILED, "{}", r.err);
    assert!(r.err.contains("--force"), "{}", r.err);
    assert_eq!(std::fs::read(&output).unwrap(), b"mine");
    for flag in ["--force", "-f"] {
        std::fs::write(&output, "mine").unwrap();
        let r = skpwright(&["build", flag, &input, &output]);
        assert_eq!(r.code, OK, "{flag}: {}", r.err);
        assert_eq!(model_of(&output).release(), Some(Release::LATEST));
    }
    // The input is never the output, forced or not.
    let before = std::fs::read(&input).unwrap();
    let r = skpwright(&["build", "--force", &input, &input]);
    assert_eq!(r.code, FAILED, "{}", r.err);
    assert!(r.err.contains("is the input"), "{}", r.err);
    assert!(std::fs::read(&input).unwrap() == before);
}

#[test]
fn build_takes_the_releases_convert_takes() {
    let out = Scratch::new("bad-to");
    let output = out.path("o.skp");
    for to in ["21", "2028", ""] {
        let r = skpwright(&["build", "--to", to, "h.json", &output]);
        assert_eq!(r.code, USAGE, "{to}: {}", r.err);
        let c = skpwright(&["convert", "--to", to, "h.skp"]);
        let said = |err: &str, name: &str| {
            let line = err.lines().next().unwrap_or_default().to_string();
            line.replacen(&format!("skpwright: {name}: "), "", 1)
        };
        assert_eq!(said(&r.err, "build"), said(&c.err, "convert"), "{to}");
        assert!(r.err.contains("skpwright build "), "{}", r.err);
    }
}

#[test]
fn build_needs_an_input_and_an_output() {
    for args in [
        &["build"][..],
        &["build", "h.json"],
        &["build", "h.json", "o.skp", "extra"],
        &["build", "h.json", "o.skp", "--to", "2017"],
    ] {
        let r = skpwright(args);
        assert_eq!(r.code, USAGE, "{args:?}: {}", r.err);
        assert!(r.err.starts_with("skpwright: build: "), "{}", r.err);
        assert!(r.out.is_empty(), "{args:?}");
    }
}

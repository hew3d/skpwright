//! The command line as a user meets it: help pages, the order of global
//! options, command options and files, exit statuses, and each command
//! on corpus files.

use std::path::{Path, PathBuf};

#[path = "../../skpwright/tests/common/other_zip.rs"]
#[allow(dead_code)] // shared with the library's tests, which use the rest
mod other_zip;

use skpwright_cli::{run, FAILED, OK, USAGE};

struct Ran {
    code: i32,
    out: String,
    err: String,
}

fn skpwright(args: &[&str]) -> Ran {
    let args: Vec<String> = args.iter().map(|s| s.to_string()).collect();
    let (mut out, mut err) = (Vec::new(), Vec::new());
    let code = run(&args, &mut out, &mut err);
    Ran {
        code,
        out: String::from_utf8_lossy(&out).into_owned(),
        err: String::from_utf8_lossy(&err).into_owned(),
    }
}

fn corpus(rel: &str) -> String {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../../corpus")
        .join(rel)
        .to_string_lossy()
        .into_owned()
}

/// A directory of this test's own under the system's temporary one,
/// removed when the test ends, passed or failed.
struct Scratch(PathBuf);

impl Scratch {
    fn join(&self, name: impl AsRef<std::path::Path>) -> PathBuf {
        self.0.join(name)
    }
}

impl Drop for Scratch {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

fn scratch(name: &str) -> Scratch {
    let dir = std::env::temp_dir().join(format!("skpwright-cli-{}-{name}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    Scratch(dir)
}

fn path(p: impl AsRef<std::path::Path>) -> String {
    let p = p.as_ref();
    p.to_string_lossy().into_owned()
}

/// What `convert` says of a `--to` that names no release, up to the name.
const NOT_A_TARGET: &str = "convert: --to takes one of 3, 4, 5, 6, 7, 8, 2013, 2014, \
                            2015, 2016, 2017, 2018, 2019, 2020, 2021, 2022, 2023, 2024, 2025, \
                            2026, 2027, not";

/// The years of the archive container that `--to` writes by the release's
/// row, with the label and revision of each.
const ROWS: [(&str, &str, u16); 7] = [
    ("2021", "{21.1.332}", 11),
    ("2022", "{22.0.354}", 13),
    ("2023", "{23.1.315}", 13),
    ("2024", "{24.0.594}", 14),
    ("2025", "{25.0.634}", 17),
    ("2026", "{26.2.0}", 17),
    ("2027", "{27.0.267}", 18),
];

#[test]
fn help_is_output_and_exits_0() {
    for args in [&["--help"][..], &["-h"], &["help"]] {
        let r = skpwright(args);
        assert_eq!(r.code, OK, "{args:?}");
        assert!(r.out.starts_with("skpwright "), "{args:?}");
        assert!(r.out.contains("COMMANDS") && r.err.is_empty(), "{args:?}");
    }
}

#[test]
fn every_command_answers_help_with_its_own_page() {
    for c in [
        "convert", "model", "id", "json", "mesh", "verify", "copy", "build",
    ] {
        for args in [vec![c, "--help"], vec![c, "-h"], vec!["help", c]] {
            let r = skpwright(&args);
            assert_eq!(r.code, OK, "{args:?}");
            assert!(
                r.out.starts_with(&format!("skpwright {c} ")),
                "{args:?}: {}",
                r.out
            );
            assert!(r.err.is_empty(), "{args:?}");
        }
        // Help wins over the files that follow it.
        let r = skpwright(&[c, "--help", "no-such-file.skp"]);
        assert_eq!(r.code, OK);
        assert!(r.out.starts_with(&format!("skpwright {c} ")));
        // After a file it is an option out of place.
        let r = skpwright(&[c, "no-such-file.skp", "--help"]);
        assert_eq!(r.code, USAGE, "{c}");
        assert!(r.err.contains("options go before the files"), "{c}");
    }
    // As the value of an option it is a value.
    let r = skpwright(&["convert", "--to", "-h", "a.skp"]);
    assert_eq!(r.code, USAGE);
    assert!(
        r.err.contains(&format!("{NOT_A_TARGET} \"-h\"")),
        "{}",
        r.err
    );
}

#[test]
fn help_takes_one_command() {
    for flag in ["-h", "--help"] {
        let r = skpwright(&["help", flag]);
        assert_eq!(r.code, OK);
        assert!(r.out.contains("COMMANDS"));
    }
    let r = skpwright(&["help", "convert", "extra"]);
    assert_eq!(r.code, USAGE);
    assert!(r.err.contains("help takes one command"), "{}", r.err);
}

#[cfg(unix)]
#[test]
fn a_file_name_need_not_be_text() {
    use std::os::unix::ffi::OsStrExt;
    let dir = scratch("bytes");
    let name = std::ffi::OsStr::from_bytes(b"caf\xe9.skp");
    let input = dir.join(name);
    // Some file systems refuse such a name. There the command can only
    // fail on it; that the name is kept as given is checked where the
    // arguments are parsed.
    if std::fs::copy(corpus("2026/box.skp"), &input).is_err() {
        let args: Vec<std::ffi::OsString> = vec!["model".into(), input.into()];
        let (mut out, mut err) = (Vec::new(), Vec::new());
        assert_eq!(run(&args, &mut out, &mut err), FAILED);
        return;
    }
    let args: Vec<std::ffi::OsString> = vec!["model".into(), input.clone().into()];
    let (mut out, mut err) = (Vec::new(), Vec::new());
    assert_eq!(
        run(&args, &mut out, &mut err),
        OK,
        "{}",
        String::from_utf8_lossy(&err)
    );
    let args: Vec<std::ffi::OsString> = vec!["convert".into(), input.into()];
    let (mut out, mut err) = (Vec::new(), Vec::new());
    assert_eq!(
        run(&args, &mut out, &mut err),
        OK,
        "{}",
        String::from_utf8_lossy(&err)
    );
    assert!(dir
        .join(std::ffi::OsStr::from_bytes(b"caf\xe9-2027.skp"))
        .exists());
}

#[cfg(unix)]
#[test]
fn a_link_is_replaced_and_never_written_through() {
    let dir = scratch("links");
    let original = std::fs::read(corpus("2026/box.skp")).unwrap();
    let input = dir.join("in.skp");
    std::fs::write(&input, &original).unwrap();

    // Another name of the input is the input.
    let hard = dir.join("hard.skp");
    std::fs::hard_link(&input, &hard).unwrap();
    let r = skpwright(&["convert", "--force", &path(&input), &path(&hard)]);
    assert_eq!(r.code, FAILED);
    assert!(r.err.contains("is the input"), "{}", r.err);
    assert!(std::fs::read(&input).unwrap() == original);

    // A link to a file that is not there is still something in the way.
    let victim = dir.join("victim.skp");
    let dangling = dir.join("dangling.skp");
    std::os::unix::fs::symlink(&victim, &dangling).unwrap();
    let r = skpwright(&["convert", &path(&input), &path(&dangling)]);
    assert_eq!(r.code, FAILED);
    assert!(r.err.contains("--force") && !victim.exists(), "{}", r.err);

    // Forced, the link is replaced by the file; what it pointed at is not
    // written.
    let other = dir.join("other.skp");
    std::fs::write(&other, b"someone else's").unwrap();
    let link = dir.join("link.skp");
    std::os::unix::fs::symlink(&other, &link).unwrap();
    let r = skpwright(&["convert", "--force", &path(&input), &path(&link)]);
    assert_eq!(r.code, OK, "{}", r.err);
    assert_eq!(std::fs::read(&other).unwrap(), b"someone else's");
    assert!(!std::fs::symlink_metadata(&link)
        .unwrap()
        .file_type()
        .is_symlink());
}

#[test]
fn a_failed_conversion_leaves_nothing_behind() {
    let dir = scratch("nothing");
    let junk = dir.join("junk.skp");
    std::fs::write(&junk, b"not a model").unwrap();
    assert_eq!(skpwright(&["convert", &path(&junk)]).code, FAILED);
    let left: Vec<_> = std::fs::read_dir(&dir.0)
        .unwrap()
        .map(|e| e.unwrap().file_name())
        .collect();
    assert_eq!(left, vec![std::ffi::OsString::from("junk.skp")]);
}

#[test]
fn version_prints_the_version() {
    for flag in ["--version", "-V"] {
        let r = skpwright(&[flag]);
        assert_eq!(r.code, OK);
        assert_eq!(
            r.out.trim(),
            format!("skpwright {}", env!("CARGO_PKG_VERSION"))
        );
    }
}

#[test]
fn a_command_line_that_is_not_understood_exits_2_on_stderr() {
    let cases: &[(&[&str], &str)] = &[
        (&[], "missing command"),
        (&["convrt", "x.skp"], "Did you mean \"convert\""),
        (
            &["--verbose", "model", "x.skp"],
            "unrecognized global option",
        ),
        (&["model"], "missing <file.skp>"),
        (
            &["model", "a.skp", "b.skp"],
            "unexpected argument \"b.skp\"",
        ),
        (
            &["model", "--fast", "a.skp"],
            "unrecognized option \"--fast\"",
        ),
        (&["convert", "--to"], "--to needs a value"),
        (
            &["convert", "--force=yes", "a.skp"],
            "--force takes no value",
        ),
        (&["convert", "--force", "-f", "a.skp"], "given twice"),
        (&["copy", "a.skp"], "missing <in.skp> <out.skp>"),
    ];
    for (args, want) in cases {
        let r = skpwright(args);
        assert_eq!(r.code, USAGE, "{args:?}");
        assert!(r.err.contains(want), "{args:?}: {}", r.err);
        assert!(
            r.err.contains("USAGE"),
            "{args:?}: the page follows the message"
        );
        assert!(r.out.is_empty(), "{args:?}");
    }
}

#[test]
fn a_usage_error_in_a_command_shows_that_commands_page() {
    let r = skpwright(&["verify", "--fast", "a.skp"]);
    assert_eq!(r.code, USAGE);
    assert!(r.err.contains("skpwright verify "), "{}", r.err);
    assert!(!r.err.contains("COMMANDS"), "not the top-level page");
}

#[test]
fn options_go_before_the_files() {
    let r = skpwright(&["convert", &corpus("2017/box.skp"), "--to", "2026"]);
    assert_eq!(r.code, USAGE);
    assert!(r.err.contains("options go before the files"), "{}", r.err);
    // A value is accepted joined or apart.
    let dir = scratch("order");
    for (k, to) in [vec!["--to", "2026"], vec!["--to=2026"]]
        .into_iter()
        .enumerate()
    {
        let out = path(dir.join(format!("o{k}.skp")));
        let mut args = vec!["convert"];
        args.extend(to);
        let input = corpus("2017/box.skp");
        args.extend([input.as_str(), out.as_str()]);
        let r = skpwright(&args);
        assert_eq!(r.code, OK, "{}", r.err);
    }
}

#[test]
fn a_double_dash_ends_the_options() {
    // The file does not exist: what matters is that it was taken for one.
    let r = skpwright(&["model", "--", "--help"]);
    assert_eq!(r.code, FAILED);
    assert!(r.err.contains("cannot read --help"), "{}", r.err);
}

#[test]
fn global_options_come_before_the_command() {
    let dir = scratch("quiet");
    let out = path(dir.join("box-2017.skp"));
    let loud = skpwright(&["convert", &corpus("2026/box.skp"), &out]);
    assert_eq!(loud.code, OK, "{}", loud.err);
    assert!(loud.err.contains("written as"), "{}", loud.err);
    let quiet = skpwright(&[
        "--quiet",
        "convert",
        "--force",
        &corpus("2026/box.skp"),
        &out,
    ]);
    assert_eq!(quiet.code, OK, "{}", quiet.err);
    assert!(quiet.err.is_empty(), "{}", quiet.err);
    // After the command, -q is the command's to refuse.
    let r = skpwright(&["convert", "--quiet", &corpus("2026/box.skp"), &out]);
    assert_eq!(r.code, USAGE);
}

#[test]
fn convert_without_to_writes_2027_next_to_the_input() {
    let dir = scratch("convert");
    for (source, target, container) in [
        ("2026/box.skp", "2027", skpwright::Container::Archive),
        ("2017/box.skp", "2027", skpwright::Container::Archive),
    ] {
        let input = dir.join(format!("from-{}", source.replace('/', "-")));
        std::fs::copy(corpus(source), &input).unwrap();
        let before = std::fs::read(&input).unwrap();
        let r = skpwright(&["convert", &path(&input)]);
        assert_eq!(r.code, OK, "{}", r.err);
        let written = dir.join(format!(
            "from-{}-{target}.skp",
            source.trim_end_matches(".skp").replace('/', "-")
        ));
        let m = skpwright::unstable::raw::RawModel::read(&written).unwrap();
        assert_eq!(m.container, container, "{source}");
        assert!(m.diagnostics.iter().all(|d| !d.is_desync()), "{source}");
        assert_eq!(
            std::fs::read(&input).unwrap(),
            before,
            "the input is untouched"
        );
    }
}

#[test]
fn convert_prints_the_writer_note_for_an_edgeless_radial() {
    let dir = scratch("edgeless-radial");
    let input = dir.join("edgeless.skp");
    // The measured edge of a corpus radial, dropped and replaced by its
    // arc: a radial that names no edge (§10.12).
    let mut m =
        skpwright::unstable::raw::RawModel::read(corpus("2017/dimension-radius-arc.skp")).unwrap();
    let edge = m.radial_dimensions[0].edge.expect("the measured edge");
    let arc = m
        .geometry
        .iter()
        .find_map(|r| {
            let e = r.mesh.edges.iter().find(|e| e.pid == edge)?;
            r.curves.get(e.curve? as usize)?.arc.clone()
        })
        .expect("the measured arc");
    m.radial_dimensions[0].edge = None;
    m.radial_dimensions[0].arc = Some(arc);
    let bytes = m
        .to_bytes(&skpwright::WriteOptions::new().release(skpwright::Release::R2017))
        .unwrap()
        .bytes;
    std::fs::write(&input, bytes).unwrap();

    let r = skpwright(&["convert", &path(&input)]);
    assert_eq!(r.code, OK, "{}", r.err);
    assert!(
        r.err.contains("note: 1 radial dimensions name no edge"),
        "{}",
        r.err
    );
    let written = dir.join("edgeless-2027.skp");
    let m = skpwright::unstable::raw::RawModel::read(&written).unwrap();
    assert_eq!(m.container, skpwright::Container::Archive);
}

#[test]
fn convert_refuses_to_replace_a_file_without_force() {
    let dir = scratch("force");
    let out = path(dir.join("out.skp"));
    std::fs::write(&out, b"mine").unwrap();
    let r = skpwright(&["convert", &corpus("2026/box.skp"), &out]);
    assert_eq!(r.code, FAILED);
    assert!(r.err.contains("--force"), "{}", r.err);
    assert_eq!(std::fs::read(&out).unwrap(), b"mine");
    let r = skpwright(&["convert", "-f", &corpus("2026/box.skp"), &out]);
    assert_eq!(r.code, OK, "{}", r.err);
    assert!(std::fs::read(&out).unwrap().len() > 4);
    // The input is never the output, forced or not.
    let input = dir.join("in.skp");
    std::fs::copy(corpus("2026/box.skp"), &input).unwrap();
    let r = skpwright(&[
        "convert",
        "--force",
        "--to",
        "2026",
        &path(&input),
        &path(&input),
    ]);
    assert_eq!(r.code, FAILED);
    assert!(r.err.contains("is the input"), "{}", r.err);
}

#[test]
fn convert_takes_only_known_formats() {
    let r = skpwright(&["convert", "--to", "21", &corpus("2026/box.skp")]);
    assert_eq!(r.code, USAGE);
    assert!(
        r.err.contains(&format!("{NOT_A_TARGET} \"21\"")),
        "{}",
        r.err
    );
}

#[test]
fn the_reading_commands_print_to_stdout() {
    let file = corpus("2017/box.skp");
    let r = skpwright(&["id", &file]);
    assert_eq!(r.code, OK);
    assert!(r.out.contains("{17.") && r.err.is_empty(), "{}", r.out);
    let r = skpwright(&["model", &file]);
    assert_eq!(r.code, OK);
    assert!(r.out.contains("8V 12E 6F"), "{}", r.out);
    for c in ["json", "mesh"] {
        let r = skpwright(&[c, &file]);
        assert_eq!(r.code, OK, "{c}");
        assert!(
            r.out.trim_start().starts_with('{') && r.out.trim_end().ends_with('}'),
            "{c}"
        );
        assert!(r.err.is_empty(), "{c}");
    }
}

#[test]
fn a_file_that_cannot_be_read_exits_1() {
    let dir = scratch("unreadable");
    let junk = dir.join("junk.skp");
    std::fs::write(&junk, b"not a model").unwrap();
    for c in ["id", "model", "json", "mesh", "verify", "convert"] {
        let r = skpwright(&[c, &path(dir.join("absent.skp"))]);
        assert_eq!(r.code, FAILED, "{c}");
        assert!(
            r.err.starts_with("skpwright: ") && r.out.is_empty(),
            "{c}: {}",
            r.err
        );
        let r = skpwright(&[c, &path(&junk)]);
        assert_eq!(r.code, FAILED, "{c}");
        assert!(
            !r.err.contains("USAGE"),
            "{c}: a bad file is not a usage error"
        );
    }
}

#[test]
fn verify_passes_a_file_of_either_format_and_prints_its_records() {
    for file in ["2017/box.skp", "2026/box.skp"] {
        let r = skpwright(&["verify", &corpus(file)]);
        assert_eq!(r.code, OK, "{}", r.err);
        assert!(r.out.is_empty());
        assert!(
            r.err.contains("every record reads and reproduces"),
            "{}",
            r.err
        );
        assert!(!r.err.contains("note:"), "{}", r.err);
    }
    let r = skpwright(&["verify", "--records", &corpus("2017/box.skp")]);
    assert_eq!(r.code, OK);
    assert!(r.out.starts_with("File17 {") && r.out.contains("\"SketchUp Model\""));
    let r = skpwright(&["verify", "--records", &corpus("2026/box.skp")]);
    assert_eq!(r.code, OK);
    assert!(r.out.starts_with("header {26."), "{}", &r.out[..40]);
    assert!(r.out.contains("entry \"model.dat\"") && r.out.contains("\nmodel.dat:\n  0x"));
}

#[test]
fn verify_refuses_a_file_that_does_not_reproduce() {
    let dir = scratch("damaged");
    for file in ["2017/box.skp", "2026/box.skp"] {
        // Cut short, and with bytes that are no file at all.
        let whole = std::fs::read(corpus(file)).unwrap();
        let cut = dir.join("cut.skp");
        std::fs::write(&cut, &whole[..whole.len() - 40]).unwrap();
        let r = skpwright(&["verify", &path(&cut)]);
        assert_eq!(r.code, FAILED, "{file}");
        assert!(!r.err.contains("reads and reproduces"), "{}", r.err);
    }
    let other = dir.join("other.skp");
    std::fs::write(&other, b"not a model").unwrap();
    for c in ["verify", "copy"] {
        let r = skpwright(
            &[c, &path(&other), &path(dir.join("out.skp"))][..if c == "copy" { 3 } else { 2 }],
        );
        assert_eq!(r.code, FAILED);
        assert!(r.err.contains("not a SketchUp .skp file"), "{}", r.err);
    }
    assert!(!dir.join("out.skp").exists());
}

#[test]
fn copy_reproduces_a_file_of_either_format() {
    let dir = scratch("copy");
    for file in ["2026/box.skp", "2017/box.skp", "2017/house.skp"] {
        let input = corpus(file);
        for (k, flags) in [vec![], vec!["--repack"]].into_iter().enumerate() {
            let out = path(dir.join(format!("c{k}.skp")));
            let mut args = vec!["copy", "--force"];
            args.extend(flags);
            args.extend([input.as_str(), out.as_str()]);
            let r = skpwright(&args);
            assert_eq!(r.code, OK, "{}", r.err);
            assert!(
                std::fs::read(&out).unwrap() == std::fs::read(&input).unwrap(),
                "{file}"
            );
        }
    }
}

#[test]
fn help_and_the_end_of_options_read_the_same_everywhere() {
    let r = skpwright(&["help", "help"]);
    assert_eq!(r.code, OK);
    assert!(r.out.contains("COMMANDS"));
    let r = skpwright(&["convert", "--help=x"]);
    assert_eq!(r.code, USAGE);
    assert!(r.err.contains("--help takes no value"), "{}", r.err);
    let r = skpwright(&["--help=x"]);
    assert_eq!(r.code, USAGE);
    assert!(r.err.contains("--help takes no value"), "{}", r.err);
    let r = skpwright(&["--", "id", &corpus("2026/box.skp")]);
    assert_eq!(r.code, OK, "{}", r.err);
}

#[cfg(unix)]
#[test]
fn a_replaced_file_keeps_its_permissions() {
    use std::os::unix::fs::PermissionsExt;
    let dir = scratch("modes");
    let output = dir.join("private.skp");
    std::fs::write(&output, b"old").unwrap();
    std::fs::set_permissions(&output, std::fs::Permissions::from_mode(0o600)).unwrap();
    let out = output.to_str().unwrap();
    let r = skpwright(&["convert", "--force", &corpus("2026/box.skp"), out]);
    assert_eq!(r.code, OK, "{}", r.err);
    let mode = std::fs::metadata(&output).unwrap().permissions().mode() & 0o777;
    assert_eq!(mode, 0o600);
    assert!(std::fs::read(&output).unwrap().len() > 3);
    let left: Vec<_> = std::fs::read_dir(&dir.0).unwrap().flatten().collect();
    assert_eq!(left.len(), 1, "{left:?}");
}

#[cfg(unix)]
#[test]
fn a_long_name_and_a_closed_directory_are_written() {
    use std::os::unix::fs::PermissionsExt;
    let dir = scratch("long");
    // As long a name as a file system takes.
    let long = dir.join(format!("{}.skp", "a".repeat(251)));
    let r = skpwright(&["convert", &corpus("2026/box.skp"), long.to_str().unwrap()]);
    assert_eq!(r.code, OK, "{}", r.err);
    assert!(long.exists());
    // A file that may be written, in a directory that takes no new file.
    let closed = dir.join("closed");
    std::fs::create_dir(&closed).unwrap();
    let output = closed.join("out.skp");
    std::fs::write(&output, b"old").unwrap();
    std::fs::set_permissions(&closed, std::fs::Permissions::from_mode(0o555)).unwrap();
    let r = skpwright(&[
        "convert",
        "--force",
        &corpus("2026/box.skp"),
        output.to_str().unwrap(),
    ]);
    std::fs::set_permissions(&closed, std::fs::Permissions::from_mode(0o755)).unwrap();
    assert_eq!(r.code, OK, "{}", r.err);
    assert!(std::fs::read(&output).unwrap().len() > 3);
}

#[cfg(unix)]
#[test]
fn a_device_is_written_to_and_stays_a_device() {
    use std::os::unix::fs::FileTypeExt;
    let r = skpwright(&["convert", "--force", &corpus("2026/box.skp"), "/dev/null"]);
    assert_eq!(r.code, OK, "{}", r.err);
    assert!(std::fs::metadata("/dev/null")
        .unwrap()
        .file_type()
        .is_char_device());
}

#[test]
fn convert_to_a_release_writes_that_release() {
    let dir = scratch("to-release");
    for (to, release) in [
        ("2017", skpwright::Release::R2017),
        ("2016", skpwright::Release::R2016),
        ("2015", skpwright::Release::R2015),
    ] {
        let out = path(dir.join(format!("box-{to}.skp")));
        let r = skpwright(&["convert", "--to", to, &corpus("2017/box.skp"), &out]);
        assert_eq!(r.code, OK, "{to}: {}", r.err);
        let m = skpwright::unstable::raw::RawModel::read(&out).unwrap();
        assert_eq!(m.release(), Some(release), "{to}");
        assert!(m.diagnostics.iter().all(|d| !d.is_desync()), "{to}");
        let id = skpwright(&["id", &out]);
        assert!(id.out.contains("read and written"), "{}", id.out);
    }
    // Older than 2017: the ids that were dropped are said so.
    let out = path(dir.join("box-2016.skp"));
    let r = skpwright(&[
        "convert",
        "--to=2016",
        "--force",
        &corpus("2017/box.skp"),
        &out,
    ]);
    assert!(r.err.contains("persistent ids"), "{}", r.err);
    // Without a name the file lands next to the input, named by release.
    let input = dir.join("src.skp");
    std::fs::copy(corpus("2016/box.skp"), &input).unwrap();
    let r = skpwright(&["convert", "--to", "2015", &path(&input)]);
    assert_eq!(r.code, OK, "{}", r.err);
    assert!(r.err.contains("(2016) written as"), "{}", r.err);
    assert!(!r.err.contains("persistent ids"), "{}", r.err);
    assert!(dir.join("src-2015.skp").exists());
}

#[test]
fn convert_refuses_a_release_it_does_not_write() {
    let dir = scratch("refused");
    let out = path(dir.join("out.skp"));
    // No release 9 to 12, no year before 2013 or after 2027, none by
    // another name, and none by a short form: 13 to 20 and 21 to 27 are
    // refused as bare numbers.
    for to in [
        "0", "2", "9", "12", "13", "14", "15", "16", "17", "18", "19", "20", "21", "22", "23",
        "24", "25", "26", "27", "2003", "2008", "2012", "2028", "nine", "-3", "", " 2017", "2017 ",
        "+2017", "02017",
    ] {
        let r = skpwright(&["convert", "--to", to, &corpus("2017/box.skp"), &out]);
        assert_eq!(r.code, USAGE, "{to}");
        assert!(
            r.err.contains(&format!("{NOT_A_TARGET} \"{to}\"\n")),
            "{to}: {}",
            r.err
        );
    }
    assert!(!dir.join("out.skp").exists());
}

#[test]
fn convert_takes_a_release_by_year_or_the_numbers_3_to_8() {
    let dir = scratch("by-name");
    for (to, release) in [("3", 3), ("8", 8), ("2013", 13), ("2016", 16), ("2017", 17)] {
        let out = path(dir.join(format!("out-{to}.skp")));
        let r = skpwright(&["convert", "--to", to, &corpus("2017/box.skp"), &out]);
        assert_eq!(r.code, OK, "{to}: {}", r.err);
        let m = skpwright::unstable::raw::RawModel::read(&out).unwrap();
        assert_eq!(m.release().map(|r| r.number()), Some(release), "{to}");
    }
}

#[test]
fn convert_names_a_version_that_is_no_release() {
    let dir = scratch("odd-version");
    let mut d = std::fs::read(corpus("2017/box.skp")).unwrap();
    // {17.3.116} -> {21.3.116}: the same length, so the body is untouched.
    let v: Vec<u8> = "{17.3"
        .encode_utf16()
        .flat_map(|u| u.to_le_bytes())
        .collect();
    let at = d.windows(v.len()).position(|w| w == v.as_slice()).unwrap();
    d[at + 2..at + 4].copy_from_slice(&u16::to_le_bytes(b'2' as u16));
    d[at + 4..at + 6].copy_from_slice(&u16::to_le_bytes(b'1' as u16));
    let input = dir.join("odd.skp");
    std::fs::write(&input, d).unwrap();
    let r = skpwright(&[
        "convert",
        "--to",
        "2026",
        &path(&input),
        &path(dir.join("o.skp")),
    ]);
    assert_eq!(r.code, OK, "{}", r.err);
    assert!(
        r.err.contains("(version {21.3.116}) written as"),
        "{}",
        r.err
    );
}

#[test]
fn convert_to_a_year_of_the_archive_writes_that_releases_row() {
    let dir = scratch("to-row");
    let input = dir.join("src.skp");
    std::fs::copy(corpus("2017/box.skp"), &input).unwrap();
    let source = skpwright::unstable::raw::RawModel::read(&input).unwrap();
    for (year, label, revision) in ROWS {
        let r = skpwright(&["convert", "--to", year, &path(&input)]);
        assert_eq!(r.code, OK, "{year}: {}", r.err);
        let written = dir.join(format!("src-{year}.skp"));
        assert!(r.err.contains("(2017) written as"), "{year}: {}", r.err);
        assert!(
            r.err.contains(&format!("src-{year}.skp ({year})")),
            "{year}: {}",
            r.err
        );
        let m = skpwright::unstable::raw::RawModel::read(&written).unwrap();
        assert_eq!(m.container, skpwright::Container::Archive, "{year}");
        assert_eq!(m.version, label, "{year}");
        assert_eq!(m.revision(), Some(revision), "{year}");
        assert!(m.diagnostics.iter().all(|d| !d.is_desync()), "{year}");
        assert_eq!(
            m.geometry
                .iter()
                .map(|g| g.mesh.vertices.len())
                .sum::<usize>(),
            source
                .geometry
                .iter()
                .map(|g| g.mesh.vertices.len())
                .sum::<usize>(),
            "{year}"
        );
        let file = path(&written);
        let id = skpwright(&["id", &file]);
        let line = format!("release   {year} (read and written)");
        assert!(id.out.lines().any(|l| l == line), "{year}: {}", id.out);
        let model = skpwright(&["model", &file]);
        let line = format!("revision: {revision}");
        assert!(
            model.out.lines().any(|l| l == line),
            "{year}: {}",
            model.out
        );
        let verify = skpwright(&["verify", &file]);
        assert_eq!(verify.code, OK, "{year}: {}", verify.err);
    }
}

/// An archive input is written at the row asked for, whatever its own,
/// and is named by its year.
#[test]
fn convert_moves_an_archive_file_to_another_year() {
    let dir = scratch("between-rows");
    for (file, from, to, label) in [
        ("2025/SU_File.skp", "2025", "2021", "{21.1.332}"),
        ("2021/battery_door.skp", "2021", "2025", "{25.0.634}"),
        ("2027/f-layer-folder.skp", "2027", "2023", "{23.1.315}"),
    ] {
        let out = path(dir.join(format!("{from}-{to}.skp")));
        let r = skpwright(&["convert", "--to", to, &corpus(file), &out]);
        assert_eq!(r.code, OK, "{file}: {}", r.err);
        assert!(
            r.err.contains(&format!("({from}) written as")),
            "{file}: {}",
            r.err
        );
        assert_eq!(
            skpwright::unstable::raw::RawModel::read(&out)
                .unwrap()
                .version,
            label
        );
    }
}

#[test]
fn convert_to_a_year_notes_what_its_row_does_not_hold() {
    let dir = scratch("row-drops");
    let note = |err: &str, about: &str| {
        err.lines()
            .any(|l| l.starts_with("skpwright: note: ") && l.contains(about))
    };

    // Hatch patterns are first held in 2027.
    let out = path(dir.join("hatch-2021.skp"));
    let file = corpus("2027/f-hatch-pattern.skp");
    let r = skpwright(&["convert", "--to", "2021", &file, &out]);
    assert_eq!(r.code, OK, "{}", r.err);
    assert!(note(&r.err, "hatch pattern"), "{}", r.err);
    let m = skpwright::unstable::raw::RawModel::read(&out).unwrap();
    assert!(m.features.hatch_patterns.is_empty());

    let out = path(dir.join("hatch-2027.skp"));
    let r = skpwright(&["convert", "--to", "2027", &file, &out]);
    assert_eq!(r.code, OK, "{}", r.err);
    assert!(!note(&r.err, "hatch pattern"), "{}", r.err);
    let m = skpwright::unstable::raw::RawModel::read(&out).unwrap();
    assert!(!m.features.hatch_patterns.is_empty());

    // Layer folders are first held in 2022.
    let file = corpus("2027/f-layer-folder.skp");
    for (year, held) in [("2021", false), ("2022", true)] {
        let out = path(dir.join(format!("folders-{year}.skp")));
        let r = skpwright(&["convert", "--to", year, &file, &out]);
        assert_eq!(r.code, OK, "{year}: {}", r.err);
        assert_eq!(!note(&r.err, "layer folders"), held, "{year}: {}", r.err);
        let m = skpwright::unstable::raw::RawModel::read(&out).unwrap();
        assert_eq!(!m.features.layer_folders.is_empty(), held, "{year}");
    }
}

/// A conversion to the file's own release keeps the display records of
/// `startup_seed.skp`, a save of `{24.0.0}`; one to another release leaves
/// them out and says so once.
fn convert_the_seed(to: &str) -> (String, bool, bool, Vec<String>) {
    let dir = scratch(&format!("seed-to-{to}"));
    let input = dir.join("startup_seed.skp");
    let out = dir.join("out.skp");
    std::fs::copy(corpus("2024/startup_seed.skp"), &input).unwrap();
    let r = skpwright(&["convert", "--to", to, &path(&input), &path(&out)]);
    assert_eq!(r.code, OK, "{}", r.err);
    let bytes = std::fs::read(&out).unwrap();
    let leaves = skpwright::unstable::census::leaves(&bytes).unwrap();
    let held = |tag: &str| {
        let end = format!("/733c/{tag}");
        leaves.iter().any(|l| l.path.ends_with(&end))
    };
    let notes = r.err.lines();
    let notes = notes.filter(|l| l.starts_with("skpwright: note: "));
    let version = skpwright::unstable::raw::RawModel::read(&out)
        .unwrap()
        .version;
    (
        version,
        held("7384"),
        held("7387"),
        notes.map(str::to_string).collect(),
    )
}

#[test]
fn convert_to_the_own_release_keeps_the_display_records() {
    let (version, a, b, notes) = convert_the_seed("2024");
    assert_eq!(version, "{24.0.0}");
    assert!(a && b, "0x7384 {a}, 0x7387 {b}");
    assert_eq!(notes, Vec::<String>::new());
}

#[test]
fn convert_to_another_release_leaves_the_display_records_out_with_one_note() {
    let (version, a, b, notes) = convert_the_seed("2025");
    assert_eq!(version, "{25.0.634}");
    assert!(!a && !b, "0x7384 {a}, 0x7387 {b}");
    assert_eq!(notes.len(), 1, "{notes:?}");
    assert!(notes[0].contains("display records"), "{notes:?}");
}

/// `--to 2026` writes the 2026 row, whatever the model holds; what the
/// row does not hold is left out and noted.
#[test]
fn convert_to_2026_writes_the_2026_row() {
    let dir = scratch("to-2026-row");
    let mut cases = vec![
        ("2017/box.skp".to_string(), &[][..]),
        ("2027/f-hatch-pattern.skp".to_string(), &["hatch pattern"]),
        ("2027/g-env.skp".to_string(), &["environments"]),
        ("2027/f-material-pbr.skp".to_string(), &[]),
        ("2027/g-pbr-full.skp".to_string(), &["occlusion maps"]),
    ];
    for year in 2021..=2025 {
        for entry in std::fs::read_dir(corpus(&year.to_string())).unwrap() {
            let name = entry.unwrap().file_name().into_string().unwrap();
            if name.ends_with(".skp") {
                // Records of its own that only its row takes.
                let noted: &[&str] = match name.as_str() {
                    "startup_seed.skp" => &["display records"],
                    // Texts without their last record, which another row
                    // than the file's gets.
                    "formulas.skp" => &["undecoded fields"],
                    // A watermark without its fitting records, which
                    // another row writes.
                    "tool_holder_4.skp"
                    | "minecraft_torch.skp"
                    | "paraspigoli.skp"
                    | "Mesa.skp" => &["watermark image records"],
                    // That, and the word of its dimension defaults.
                    "v_slot_RPI_mount.skp" => &["watermark image records", "display records"],
                    _ => &[],
                };
                cases.push((format!("{year}/{name}"), noted));
            }
        }
    }
    let input = dir.join("src.skp");
    let out = dir.join("src-2026.skp");
    let mut wrong = Vec::new();
    for (file, noted) in cases {
        std::fs::copy(corpus(&file), &input).unwrap();
        let r = skpwright(&["convert", "--force", "--to", "2026", &path(&input)]);
        assert_eq!(r.code, OK, "{file}: {}", r.err);
        let m = skpwright::unstable::raw::RawModel::read(&out).unwrap();
        if m.version != "{26.2.0}" || m.revision() != Some(17) {
            wrong.push(format!("{file}: {} {:?}", m.version, m.revision()));
        }
        let notes: Vec<&str> = (r.err.lines())
            .filter(|l| l.starts_with("skpwright: note: "))
            .collect();
        for about in noted {
            if !notes.iter().any(|l| l.contains(about)) {
                wrong.push(format!("{file}: no note about {about}: {}", r.err));
            }
        }
        if notes.iter().any(|l| !noted.iter().any(|a| l.contains(a))) {
            wrong.push(format!("{file}: a note other than {noted:?}: {}", r.err));
        }
        if skpwright(&["verify", &path(&out)]).code != OK {
            wrong.push(format!("{file}: does not verify"));
        }
    }
    assert!(wrong.is_empty(), "{wrong:#?}");

    // The features first held in 2027 are absent from the 2026 file.
    let hatch = dir.join("hatch.skp");
    let r = skpwright(&[
        "convert",
        "--to",
        "2026",
        &corpus("2027/f-hatch-pattern.skp"),
        &path(&hatch),
    ]);
    assert_eq!(r.code, OK, "{}", r.err);
    let m = skpwright::unstable::raw::RawModel::read(&hatch).unwrap();
    assert!(m.features.hatch_patterns.is_empty());
    let env = dir.join("env.skp");
    let r = skpwright(&[
        "convert",
        "--to",
        "2026",
        &corpus("2027/g-env.skp"),
        &path(&env),
    ]);
    assert_eq!(r.code, OK, "{}", r.err);
    let m = skpwright::unstable::raw::RawModel::read(&env).unwrap();
    assert!(m.features.environments.is_empty());
}

/// A file already written for 2027 converts to 2026 as the 2026 row.
#[test]
fn convert_to_2026_moves_a_2027_write_to_the_2026_row() {
    let dir = scratch("to-2026-from-2027");
    let w = path(dir.join("w.skp"));
    let r = skpwright(&[
        "convert",
        "--to",
        "2027",
        &corpus("2027/f-material-pbr.skp"),
        &w,
    ]);
    assert_eq!(r.code, OK, "{}", r.err);
    let out = path(dir.join("o.skp"));
    let r = skpwright(&["convert", "--to", "2026", &w, &out]);
    assert_eq!(r.code, OK, "{}", r.err);
    let m = skpwright::unstable::raw::RawModel::read(&out).unwrap();
    assert_eq!(m.version, "{26.2.0}");
    assert_eq!(m.revision(), Some(17));
}

/// With no `--to`, a stream file is written as 2027.
#[test]
fn convert_without_to_writes_a_stream_file_as_2027() {
    let dir = scratch("latest-default");
    let out = path(dir.join("o.skp"));
    let r = skpwright(&["convert", &corpus("2017/box.skp"), &out]);
    assert_eq!(r.code, OK, "{}", r.err);
    assert_eq!(
        skpwright::unstable::raw::RawModel::read(&out)
            .unwrap()
            .version,
        "{27.0.267}"
    );
}

/// The 21 targets write 21 different labels from one 2027 source.
#[test]
fn convert_to_each_release_writes_its_own_label() {
    let dir = scratch("labels");
    let mut seen = std::collections::BTreeMap::new();
    let expected = [
        ("3", "{3.0.1}"),
        ("4", "{4.0.1}"),
        ("5", "{5.0.1}"),
        ("6", "{6.0.1}"),
        ("7", "{7.0.1}"),
        ("8", "{8.0.1}"),
        ("2013", "{13.0.1}"),
        ("2014", "{14.0.1}"),
        ("2015", "{15.0.1}"),
        ("2016", "{16.0.1}"),
        ("2017", "{17.3.116}"),
        ("2018", "{18.0.1}"),
        ("2019", "{19.0.1}"),
        ("2020", "{20.0.1}"),
        ("2021", "{21.1.332}"),
        ("2022", "{22.0.354}"),
        ("2023", "{23.1.315}"),
        ("2024", "{24.0.594}"),
        ("2025", "{25.0.634}"),
        ("2026", "{26.2.0}"),
        ("2027", "{27.0.267}"),
    ];
    for (to, want) in expected {
        let out = dir.join(format!("{to}.skp"));
        let r = skpwright(&[
            "convert",
            "--to",
            to,
            &corpus("2027/g-env.skp"),
            &path(&out),
        ]);
        assert_eq!(r.code, OK, "{to}: {}", r.err);
        let label = skpwright::unstable::raw::RawModel::read(&out)
            .unwrap()
            .version;
        assert_eq!(label, want, "--to {to}");
        if let Some(other) = seen.insert(label.clone(), to) {
            panic!("{to} and {other} both write {label}");
        }
    }
    assert_eq!(seen.len(), 21);
}

/// An omission both the saved style and the current-settings style hold
/// is noted once.
#[test]
fn convert_to_2017_notes_one_omission_once() {
    let dir = scratch("note-once");
    let out = path(dir.join("o.skp"));
    let r = skpwright(&["convert", "--to", "2017", &corpus("2025/SU_File.skp"), &out]);
    assert_eq!(r.code, OK, "{}", r.err);
    let notes: Vec<&str> = r.err.lines().filter(|l| l.contains("note: ")).collect();
    assert!(notes.iter().any(|l| l.contains("item 8104")), "{}", r.err);
    let mut seen = std::collections::HashSet::new();
    assert!(notes.iter().all(|l| seen.insert(*l)), "{}", r.err);
}

#[test]
fn convert_without_to_writes_an_archive_file_as_2027_and_names_its_year() {
    let dir = scratch("archive-default");
    for (file, year) in [
        ("2021/battery_door.skp", "2021"),
        ("2022/paraspigoli.skp", "2022"),
        ("2023/Mesa.skp", "2023"),
        ("2024/formulas.skp", "2024"),
        ("2025/SU_File.skp", "2025"),
        ("2026/box.skp", "2026"),
        ("2027/f-hatch-pattern.skp", "2027"),
    ] {
        let input = dir.join(format!("in{year}.skp"));
        std::fs::copy(corpus(file), &input).unwrap();
        let r = skpwright(&["convert", &path(&input)]);
        assert_eq!(r.code, OK, "{file}: {}", r.err);
        assert!(
            r.err.contains(&format!("in{year}.skp ({year}) written as")),
            "{file}: {}",
            r.err
        );
        let written = dir.join(format!("in{year}-2027.skp"));
        let m = skpwright::unstable::raw::RawModel::read(&written).unwrap();
        assert_eq!(m.release(), Some(skpwright::Release::R2027), "{file}");
        assert_eq!(skpwright(&["verify", &path(&written)]).code, OK, "{file}");
    }
}

#[test]
fn id_names_the_release() {
    for (file, line) in [
        ("2017/box.skp", "release   2017 (read and written)"),
        ("2016/box.skp", "release   2016 (read and written)"),
        ("8/box.skp", "release   8 ("),
    ] {
        let r = skpwright(&["id", &corpus(file)]);
        assert_eq!(r.code, OK, "{file}");
        assert!(r.out.contains(line), "{file}: {}", r.out);
    }
    // A file of the archive container: the year, by its label's major
    // number.
    for (file, year) in [
        ("2021/battery_door.skp", 2021),
        ("2022/paraspigoli.skp", 2022),
        ("2023/Mesa.skp", 2023),
        ("2024/formulas.skp", 2024),
        ("2025/SU_File.skp", 2025),
        ("2026/box.skp", 2026),
        ("2027/f-hatch-pattern.skp", 2027),
        ("2027/rev-ver-25.skp", 2025),
    ] {
        let r = skpwright(&["id", &corpus(file)]);
        assert_eq!(r.code, OK, "{file}: {}", r.err);
        let line = format!("release   {year} (read and written)");
        assert!(r.out.lines().any(|l| l == line), "{file}: {}", r.out);
    }
}

#[test]
fn id_names_no_release_for_a_stream_file_labelled_21_or_later() {
    let dir = scratch("id-stream-21");
    let mut d = std::fs::read(corpus("2017/box.skp")).unwrap();
    // {17.3.116} -> {21.3.116}, as in the conversion test above.
    let v: Vec<u8> = "{17.3"
        .encode_utf16()
        .flat_map(|u| u.to_le_bytes())
        .collect();
    let at = d.windows(v.len()).position(|w| w == v.as_slice()).unwrap();
    d[at + 2..at + 4].copy_from_slice(&u16::to_le_bytes(b'2' as u16));
    d[at + 4..at + 6].copy_from_slice(&u16::to_le_bytes(b'1' as u16));
    let input = dir.join("odd.skp");
    std::fs::write(&input, d).unwrap();
    let r = skpwright(&["id", &path(&input)]);
    assert_eq!(r.code, OK, "{}", r.err);
    assert!(r.out.contains("{21.3.116}"), "{}", r.out);
    assert!(!r.out.contains("release"), "{}", r.out);
}

#[test]
fn a_convert_chain_returns_to_the_model() {
    let dir = scratch("chain");
    let (a, b, c, d) = (
        path(dir.join("a.skp")),
        path(dir.join("b.skp")),
        path(dir.join("c.skp")),
        path(dir.join("d.skp")),
    );
    for (to, from, out) in [
        ("2016", corpus("2017/box.skp"), &a),
        ("2015", a.clone(), &b),
        ("2017", b.clone(), &c),
        ("2026", c.clone(), &d),
    ] {
        let r = skpwright(&["convert", "--to", to, &from, out]);
        assert_eq!(r.code, OK, "{to}: {}", r.err);
    }
    let m = skpwright::unstable::raw::RawModel::read(&d).unwrap();
    assert_eq!(m.container, skpwright::Container::Archive);
    let model = skpwright::unstable::raw::RawModel::read(corpus("2017/box.skp")).unwrap();
    assert_eq!(
        m.geometry[0].mesh.vertices.len(),
        model.geometry[0].mesh.vertices.len()
    );
}

#[test]
fn model_says_an_earlier_copy_is_ignored() {
    let dir = scratch("earlier-copy");
    let one = std::fs::read(corpus("2026/box.skp")).unwrap();
    let two = dir.join("two.skp");
    std::fs::write(&two, [one.as_slice(), &one].concat()).unwrap();
    let ran = skpwright(&["model", &path(&two)]);
    assert_eq!(ran.code, OK, "{}", ran.err);
    assert!(ran.out.contains("earlier copy"), "{}", ran.out);
}

/// An archive laid out by another writer is copied byte for byte.
#[test]
fn copy_keeps_the_archive_layout_of_another_writer() {
    use other_zip::{relaid, Layout};
    let dir = scratch("other-zip");
    let saved = std::fs::read(corpus("2026/box-component.skp")).unwrap();
    let mut changed = Vec::new();
    for layout in [Layout::Streaming, Layout::Seeking] {
        let input = dir.join(format!("{layout:?}.skp"));
        let output = dir.join(format!("{layout:?}-copy.skp"));
        let file = relaid(&saved, layout);
        std::fs::write(&input, &file).unwrap();
        let r = skpwright(&["copy", &path(&input), &path(&output)]);
        assert_eq!(r.code, OK, "{layout:?}: {}", r.err);
        let out = std::fs::read(&output).unwrap();
        if out != file {
            changed.push(format!(
                "{layout:?}: {} bytes written, {} read",
                out.len(),
                file.len()
            ));
        }
    }
    assert!(changed.is_empty(), "{changed:#?}");
}

// ---- convert, single files: the rows of section 5 and D8, D10, D11

/// Copy the corpus file `rel` to `to`, making the directories it needs.
fn copy_as(rel: &str, to: &Path) -> PathBuf {
    if let Some(parent) = to.parent() {
        std::fs::create_dir_all(parent).unwrap();
    }
    std::fs::copy(corpus(rel), to).unwrap();
    to.to_path_buf()
}

/// Copy the corpus file `rel` into `dir` under its own name.
fn copy_into(dir: &Path, rel: &str) -> PathBuf {
    let name = Path::new(rel).file_name().unwrap();
    copy_as(rel, &dir.join(name))
}

/// Every path under `dir`, relative to it, directories included. Links are
/// listed, not followed.
fn tree(dir: &Path) -> Vec<PathBuf> {
    fn walk(dir: &Path, base: &Path, out: &mut Vec<PathBuf>) {
        let Ok(entries) = std::fs::read_dir(dir) else {
            return;
        };
        for entry in entries.flatten() {
            let p = entry.path();
            out.push(p.strip_prefix(base).unwrap().to_path_buf());
            if entry.file_type().is_ok_and(|t| t.is_dir()) {
                walk(&p, base, out);
            }
        }
    }
    let mut out = Vec::new();
    walk(dir, dir, &mut out);
    out.sort();
    out
}

fn model_at(file: &Path) -> skpwright::unstable::raw::RawModel {
    skpwright::unstable::raw::RawModel::read(file).unwrap()
}

#[test]
fn convert_dry_run_writes_nothing() {
    let dir = scratch("dry-run");
    let input = copy_into(&dir.0, "2017/box.skp");
    let explicit = dir.join("explicit.skp");
    for flag in ["--dry-run", "-n"] {
        let before = tree(&dir.0);
        let r = skpwright(&[
            "convert",
            flag,
            "--to",
            "2026",
            &path(&input),
            &path(&explicit),
        ]);
        assert_eq!(r.code, OK, "{flag}: {}", r.err);
        assert!(r.err.contains("would be written"), "{flag}: {}", r.err);
        assert_eq!(tree(&dir.0), before, "{flag}: a file was written");
        let r = skpwright(&["convert", flag, "--to", "2026", &path(&input)]);
        assert_eq!(r.code, OK, "{flag}: {}", r.err);
        assert_eq!(tree(&dir.0), before, "{flag}: a default name was written");
    }
}

#[test]
fn convert_dry_run_ignores_an_existing_output_and_keeps_same_file() {
    let dir = scratch("dry-run-existing");
    let input = copy_into(&dir.0, "2017/box.skp");
    let out = dir.join("out.skp");
    std::fs::write(&out, b"mine").unwrap();
    let (input_s, out_s) = (path(&input), path(&out));
    for flags in [&["-n"][..], &["-n", "-f"][..]] {
        let mut args = vec!["convert"];
        args.extend_from_slice(flags);
        args.extend(["--to", "2026", input_s.as_str(), out_s.as_str()]);
        let r = skpwright(&args);
        assert_eq!(r.code, OK, "{flags:?}: {}", r.err);
        assert_eq!(std::fs::read(&out).unwrap(), b"mine", "{flags:?}");
    }
    // The input is the input, dry or not.
    let r = skpwright(&[
        "convert",
        "-n",
        "--to",
        "2026",
        &path(&input),
        &path(&input),
    ]);
    assert_eq!(r.code, FAILED);
    assert!(r.err.contains("is the input"), "{}", r.err);
}

#[test]
fn convert_dry_run_prints_the_notes_of_the_target() {
    let dir = scratch("dry-run-notes");
    let input = copy_into(&dir.0, "2027/f-hatch-pattern.skp");
    let before = tree(&dir.0);
    let r = skpwright(&["convert", "--dry-run", "--to", "2026", &path(&input)]);
    assert_eq!(r.code, OK, "{}", r.err);
    assert!(r.err.contains("would be written"), "{}", r.err);
    assert!(
        r.err.contains("note:") && r.err.contains("hatch"),
        "{}",
        r.err
    );
    assert_eq!(tree(&dir.0), before);
}

#[test]
fn convert_quiet_dry_run_prints_nothing() {
    let dir = scratch("dry-run-quiet");
    let input = copy_into(&dir.0, "2027/f-hatch-pattern.skp");
    let before = tree(&dir.0);
    let r = skpwright(&["--quiet", "convert", "-n", "--to", "2026", &path(&input)]);
    assert_eq!(r.code, OK, "{}", r.err);
    assert!(r.out.is_empty() && r.err.is_empty(), "{}{}", r.out, r.err);
    assert_eq!(tree(&dir.0), before);
}

#[test]
fn convert_help_lists_dry_run_and_its_short_form() {
    let r = skpwright(&["convert", "--help"]);
    assert_eq!(r.code, OK);
    assert!(r.out.contains("--dry-run"), "{}", r.out);
    assert!(
        r.out.lines().any(|l| l.trim_start().starts_with("-n")),
        "{}",
        r.out
    );
}

#[test]
fn convert_dry_run_prints_the_status_line_before_its_notes() {
    let dir = scratch("dry-run-order");
    let input = copy_into(&dir.0, "2027/f-hatch-pattern.skp");
    let r = skpwright(&["convert", "--dry-run", "--to", "2026", &path(&input)]);
    assert_eq!(r.code, OK, "{}", r.err);
    let status = r.err.find("would be written as");
    let note = r.err.find("note: ");
    assert!(status.is_some() && note.is_some(), "{}", r.err);
    assert!(status < note, "the status line comes first: {}", r.err);
}

#[test]
fn convert_dry_run_checks_the_output_directory_as_a_write_would() {
    let dir = scratch("dry-run-parent");
    let input = copy_into(&dir.0, "2017/box.skp");
    std::fs::write(dir.join("a-file"), b"not a directory").unwrap();
    std::fs::create_dir(dir.join("existing-dir")).unwrap();
    let before = tree(&dir.0);
    for out in [
        path(dir.join("missing").join("x.skp")),
        path(dir.join("a-file").join("x.skp")),
        // A name ending in a separator names no file, whether or not the
        // directory it names exists.
        format!("{}/", path(dir.join("out"))),
        format!("{}/", path(dir.join("existing-dir"))),
        format!("{}/", path(dir.join("missing"))),
    ] {
        let r = skpwright(&["convert", "-n", "--to", "2026", &path(&input), &out]);
        assert_eq!(r.code, FAILED, "{out}: {}", r.out);
        assert!(r.err.contains("cannot write"), "{out}: {}", r.err);
        assert_eq!(tree(&dir.0), before, "a dry run created something: {out}");
    }
    // A bare name has the current directory for its parent, which exists.
    let r = skpwright(&[
        "convert",
        "-n",
        "--to",
        "2026",
        &path(&input),
        "bare-dry-run-out.skp",
    ]);
    assert_eq!(r.code, OK, "{}", r.err);
    assert!(r.err.contains("would be written"), "{}", r.err);
    assert!(!Path::new("bare-dry-run-out.skp").exists());
}

#[test]
fn a_lone_dash_is_an_ordinary_file_name() {
    // Read as a file: the name is not standard input, and nothing is written
    // to standard output.
    let r = skpwright(&["model", "-"]);
    assert_eq!(r.code, FAILED);
    assert!(r.err.contains("cannot read -"), "{}", r.err);
    assert!(r.out.is_empty());
    let dir = scratch("dash");
    let out = path(dir.join("out.skp"));
    let r = skpwright(&["convert", "--to", "2026", "-", &out]);
    assert_eq!(r.code, FAILED);
    assert!(
        r.err.contains("cannot read -") && !r.err.contains("USAGE"),
        "{}",
        r.err
    );
    assert!(!dir.join("out.skp").exists());
}

// ---- convert, directories: D9 to D12 and section 5

#[test]
fn dir_without_to_writes_2027() {
    let dir = scratch("dir-no-to");
    let src = dir.join("src");
    copy_into(&src, "2017/box.skp");
    let r = skpwright(&["convert", &path(&src)]);
    assert_eq!(r.code, OK, "{}", r.err);
    let written = dir.join("src-2027/box.skp");
    let m = skpwright::unstable::raw::RawModel::read(&written).unwrap();
    assert_eq!(m.release(), Some(skpwright::Release::R2027));
    let out = dir.join("out");
    let r = skpwright(&["convert", &path(&src), &path(&out)]);
    assert_eq!(r.code, OK, "{}", r.err);
    let m = skpwright::unstable::raw::RawModel::read(out.join("box.skp")).unwrap();
    assert_eq!(m.release(), Some(skpwright::Release::R2027));
}

#[test]
fn dir_an_unknown_to_is_a_usage_error_before_the_directory_rules() {
    let dir = scratch("dir-unknown-to");
    let src = dir.join("src");
    copy_into(&src, "2017/box.skp");
    std::fs::write(dir.join("a-file"), b"mine").unwrap();
    let before = tree(&dir.0);
    let cases = [
        vec![path(&src)],
        vec![path(&src), path(dir.join("a-file"))],
        vec![path(&src), path(&src)],
        vec![path(dir.join("absent"))],
    ];
    for files in cases {
        let mut args = vec!["convert".to_string(), "--to".into(), "2028".into()];
        args.extend(files.iter().cloned());
        let args: Vec<&str> = args.iter().map(String::as_str).collect();
        let r = skpwright(&args);
        assert_eq!(r.code, USAGE, "{files:?}");
        assert!(
            r.err.contains(&format!("{NOT_A_TARGET} \"2028\"")),
            "{files:?}: {}",
            r.err
        );
    }
    assert_eq!(tree(&dir.0), before);
}

#[test]
fn dir_default_outdir_is_beside_the_dir_named_for_the_target() {
    let dir = scratch("dir-default");
    let src = dir.join("src");
    copy_into(&src, "2017/box.skp");
    for (to, name, zip) in [
        ("2017", "2017", false),
        ("2026", "2026", true),
        ("2027", "2027", true),
    ] {
        let r = skpwright(&["convert", "--to", to, &path(&src)]);
        assert_eq!(r.code, OK, "{to}: {}", r.err);
        assert!(r.err.contains("1 converted, 0 failed"), "{to}: {}", r.err);
        let out = dir.join(format!("src-{name}/box.skp"));
        let m = model_at(&out);
        let want = if zip {
            skpwright::Container::Archive
        } else {
            skpwright::Container::Stream
        };
        assert_eq!(m.container, want, "{to}");
    }
}

#[cfg(unix)]
#[test]
fn dir_default_outdir_name_comes_from_the_resolved_path() {
    let dir = scratch("dir-resolved");
    let src = dir.join("src");
    copy_into(&src, "2017/box.skp");
    std::fs::create_dir_all(src.join("sub")).unwrap();
    let base = path(&src);
    for spelled in [
        format!("{base}/"),
        format!("{base}/."),
        format!("{base}/sub/.."),
    ] {
        let r = skpwright(&["convert", "--to", "2017", &spelled]);
        assert_eq!(r.code, OK, "{spelled}: {}", r.err);
        assert!(dir.join("src-2017/box.skp").exists(), "{spelled}");
        std::fs::remove_dir_all(dir.join("src-2017")).unwrap();
    }
}

#[test]
fn dir_an_outdir_equal_to_inside_or_a_file_is_refused_and_nothing_is_created() {
    let dir = scratch("dir-refused");
    let src = dir.join("src");
    copy_into(&src, "2017/box.skp");
    std::fs::write(dir.join("a-file"), b"mine").unwrap();
    let before = tree(&dir.0);
    for outdir in [
        path(&src),
        format!("{}/", path(&src)),
        format!("{}/.", path(&src)),
        path(src.join("out")),
        path(dir.join("a-file")),
    ] {
        let r = skpwright(&["convert", "--to", "2017", &path(&src), &outdir]);
        assert_eq!(r.code, FAILED, "{outdir}: {}", r.err);
        assert_eq!(tree(&dir.0), before, "{outdir}");
        assert_eq!(
            std::fs::read(src.join("box.skp")).unwrap(),
            std::fs::read(corpus("2017/box.skp")).unwrap(),
            "{outdir}"
        );
    }
}

#[test]
fn dir_walk_keeps_relative_paths_and_creates_directories() {
    let dir = scratch("dir-walk");
    let src = dir.join("src");
    copy_into(&src.join("a/b"), "2017/box.skp");
    copy_into(&src.join("a"), "2017/house.skp");
    copy_into(&src, "2017/box.skp");
    let out = dir.join("out");
    let r = skpwright(&["convert", "--to", "2017", &path(&src), &path(&out)]);
    assert_eq!(r.code, OK, "{}", r.err);
    assert!(r.err.contains("3 converted, 0 failed"), "{}", r.err);
    for rel in ["a/b/box.skp", "a/house.skp", "box.skp"] {
        assert!(out.join(rel).exists(), "{rel}");
    }
    assert_eq!(tree(&out).len(), 5, "{:?}", tree(&out));
}

#[test]
fn dir_extension_match_ignores_ascii_case() {
    let dir = scratch("dir-case");
    let src = dir.join("src");
    std::fs::create_dir(&src).unwrap();
    for name in ["UPPER.SKP", "Mixed.Skp", "lower.skp"] {
        copy_as("2017/box.skp", &src.join(name));
    }
    let out = dir.join("out");
    let r = skpwright(&["convert", "--to", "2017", &path(&src), &path(&out)]);
    assert_eq!(r.code, OK, "{}", r.err);
    assert!(r.err.contains("3 converted, 0 failed"), "{}", r.err);
    for name in ["UPPER.SKP", "Mixed.Skp", "lower.skp"] {
        assert!(out.join(name).exists(), "{name}");
    }
}

#[test]
fn dir_files_that_are_not_skp_are_ignored() {
    let dir = scratch("dir-other");
    let src = dir.join("src");
    copy_into(&src, "2017/box.skp");
    for name in ["readme.txt", "notes.sk", "model.skp.bak", "skp"] {
        std::fs::write(src.join(name), b"text").unwrap();
    }
    let out = dir.join("out");
    let r = skpwright(&["convert", "--to", "2017", &path(&src), &path(&out)]);
    assert_eq!(r.code, OK, "{}", r.err);
    assert!(r.err.contains("1 converted, 0 failed"), "{}", r.err);
    assert_eq!(tree(&out), vec![PathBuf::from("box.skp")]);
}

#[test]
fn dir_dot_directories_and_backup_names_are_converted() {
    let dir = scratch("dir-dot");
    let src = dir.join("src");
    copy_into(&src.join(".hidden"), "2017/box.skp");
    copy_as("2017/box.skp", &src.join("box~.skp"));
    let out = dir.join("out");
    let r = skpwright(&["convert", "--to", "2017", &path(&src), &path(&out)]);
    assert_eq!(r.code, OK, "{}", r.err);
    assert!(r.err.contains("2 converted, 0 failed"), "{}", r.err);
    assert!(out.join(".hidden/box.skp").exists());
    assert!(out.join("box~.skp").exists());
}

#[cfg(unix)]
#[test]
fn dir_a_link_to_a_directory_is_not_descended_into() {
    let dir = scratch("dir-linked-dir");
    let src = dir.join("src");
    copy_into(&src, "2017/box.skp");
    copy_into(&dir.join("elsewhere"), "2017/house.skp");
    std::os::unix::fs::symlink(dir.join("elsewhere"), src.join("linked")).unwrap();
    let out = dir.join("out");
    let r = skpwright(&["convert", "--to", "2017", &path(&src), &path(&out)]);
    assert_eq!(r.code, OK, "{}", r.err);
    assert!(r.err.contains("1 converted, 0 failed"), "{}", r.err);
    assert!(!out.join("linked/house.skp").exists());
    assert!(out.join("box.skp").exists());
}

#[cfg(unix)]
#[test]
fn dir_a_link_to_a_file_is_converted() {
    let dir = scratch("dir-linked-file");
    let src = dir.join("src");
    copy_into(&src, "2017/box.skp");
    std::os::unix::fs::symlink(corpus("2017/house.skp"), src.join("alias.skp")).unwrap();
    let out = dir.join("out");
    let r = skpwright(&["convert", "--to", "2017", &path(&src), &path(&out)]);
    assert_eq!(r.code, OK, "{}", r.err);
    assert!(r.err.contains("2 converted, 0 failed"), "{}", r.err);
    assert!(model_at(&out.join("alias.skp")).container == skpwright::Container::Stream);
}

#[cfg(unix)]
#[test]
fn dir_a_link_to_a_directory_as_the_input_is_a_directory() {
    let dir = scratch("dir-link-input");
    let src = dir.join("src");
    copy_into(&src, "2017/box.skp");
    std::os::unix::fs::symlink(&src, dir.join("link")).unwrap();
    let out = dir.join("out");
    let r = skpwright(&[
        "convert",
        "--to",
        "2017",
        &path(dir.join("link")),
        &path(&out),
    ]);
    assert_eq!(r.code, OK, "{}", r.err);
    assert!(r.err.contains("1 converted, 0 failed"), "{}", r.err);
    assert!(out.join("box.skp").exists());
}

#[cfg(target_os = "linux")]
#[test]
fn dir_names_that_differ_only_in_ascii_case_collide() {
    for flags in [&[][..], &["--force"][..]] {
        let dir = scratch(&format!("dir-collide-{}", flags.len()));
        let src = dir.join("src");
        std::fs::create_dir(&src).unwrap();
        copy_as("2017/box.skp", &src.join("A.skp"));
        copy_as("2017/house.skp", &src.join("a.skp"));
        let out = dir.join("out");
        let (src_s, out_s) = (path(&src), path(&out));
        let mut args = vec!["convert", "--to", "2017"];
        args.extend_from_slice(flags);
        args.extend([src_s.as_str(), out_s.as_str()]);
        let r = skpwright(&args);
        assert_eq!(r.code, FAILED, "{flags:?}: {}", r.err);
        // The second, a.skp, fails and names the first.
        assert!(
            r.err
                .lines()
                .any(|l| l.contains("a.skp") && l.contains("A.skp")),
            "{flags:?}: {}",
            r.err
        );
        assert!(
            r.err.contains("1 converted, 1 failed"),
            "{flags:?}: {}",
            r.err
        );
        // The first is the one written: the eight-vertex box.
        // The root run is the scene's own geometry; the others are
        // definitions.
        let m = model_at(&out.join("A.skp"));
        let root = m.geometry.iter().find(|r| r.def_index.is_none()).unwrap();
        assert_eq!(root.mesh.vertices.len(), 8, "{flags:?}");
        assert!(!out.join("a.skp").exists(), "{flags:?}");
    }
}

#[test]
fn dir_an_existing_output_fails_that_file_and_the_run_goes_on() {
    let dir = scratch("dir-existing");
    let src = dir.join("src");
    copy_into(&src, "2017/box.skp");
    copy_as("2017/box.skp", &src.join("z.skp"));
    let out = dir.join("out");
    std::fs::create_dir_all(&out).unwrap();
    std::fs::write(out.join("box.skp"), b"mine").unwrap();
    let r = skpwright(&["convert", "--to", "2017", &path(&src), &path(&out)]);
    assert_eq!(r.code, FAILED, "{}", r.err);
    assert!(r.err.contains("box.skp"), "{}", r.err);
    assert!(r.err.contains("1 converted, 1 failed"), "{}", r.err);
    assert_eq!(std::fs::read(out.join("box.skp")).unwrap(), b"mine");
    assert!(out.join("z.skp").exists());
}

#[test]
fn dir_force_replaces_existing_outputs() {
    let dir = scratch("dir-force");
    let src = dir.join("src");
    copy_into(&src, "2017/box.skp");
    copy_as("2017/box.skp", &src.join("z.skp"));
    let out = dir.join("out");
    std::fs::create_dir_all(&out).unwrap();
    std::fs::write(out.join("box.skp"), b"mine").unwrap();
    let r = skpwright(&[
        "convert",
        "--force",
        "--to",
        "2017",
        &path(&src),
        &path(&out),
    ]);
    assert_eq!(r.code, OK, "{}", r.err);
    assert!(r.err.contains("2 converted, 0 failed"), "{}", r.err);
    assert!(!model_at(&out.join("box.skp")).geometry.is_empty());
}

#[test]
fn dir_a_bad_file_is_reported_and_the_others_convert() {
    let dir = scratch("dir-bad");
    let src = dir.join("src");
    std::fs::create_dir(&src).unwrap();
    std::fs::write(src.join("bad.skp"), b"not a model").unwrap();
    copy_into(&src, "2017/box.skp");
    let out = dir.join("out");
    let r = skpwright(&["convert", "--to", "2017", &path(&src), &path(&out)]);
    assert_eq!(r.code, FAILED, "{}", r.err);
    assert!(r.err.contains("bad.skp"), "{}", r.err);
    assert!(r.err.contains("1 converted, 1 failed"), "{}", r.err);
    assert!(out.join("box.skp").exists());
    assert!(!out.join("bad.skp").exists());
}

#[test]
fn dir_with_no_skp_files_is_an_error_without_a_count() {
    let dir = scratch("dir-empty");
    let src = dir.join("src");
    std::fs::create_dir(&src).unwrap();
    std::fs::write(src.join("readme.txt"), b"text").unwrap();
    let r = skpwright(&[
        "convert",
        "--to",
        "2017",
        &path(&src),
        &path(dir.join("out")),
    ]);
    assert_eq!(r.code, FAILED);
    assert!(r.err.contains("no .skp files under"), "{}", r.err);
    assert!(!r.err.contains("converted"), "{}", r.err);
}

#[test]
fn dir_dry_run_counts_would_be_converted_and_writes_nothing() {
    let dir = scratch("dir-dry");
    let src = dir.join("src");
    copy_into(&src, "2017/box.skp");
    std::fs::write(src.join("bad.skp"), b"not a model").unwrap();
    let out = dir.join("out");
    let before = tree(&dir.0);
    for flag in ["--dry-run", "-n"] {
        let r = skpwright(&["convert", flag, "--to", "2017", &path(&src), &path(&out)]);
        assert_eq!(r.code, FAILED, "{flag}: {}", r.err);
        assert!(
            r.err.contains("1 would be converted, 1 failed"),
            "{flag}: {}",
            r.err
        );
        assert_eq!(tree(&dir.0), before, "{flag}: something was created");
    }
}

#[test]
fn dir_dry_run_skips_the_existing_output_check() {
    let dir = scratch("dir-dry-existing");
    let src = dir.join("src");
    copy_into(&src, "2017/box.skp");
    copy_as("2017/box.skp", &src.join("z.skp"));
    let out = dir.join("out");
    std::fs::create_dir_all(&out).unwrap();
    std::fs::write(out.join("box.skp"), b"mine").unwrap();
    let before = tree(&dir.0);
    for flag in ["--dry-run", "-n"] {
        let r = skpwright(&["convert", flag, "--to", "2017", &path(&src), &path(&out)]);
        assert_eq!(r.code, OK, "{flag}: {}", r.err);
        assert!(
            r.err.contains("2 would be converted, 0 failed"),
            "{flag}: {}",
            r.err
        );
        assert_eq!(
            std::fs::read(out.join("box.skp")).unwrap(),
            b"mine",
            "{flag}"
        );
        assert_eq!(tree(&dir.0), before, "{flag}");
    }
}

#[test]
fn dir_quiet_silences_status_and_count_but_not_errors() {
    let dir = scratch("dir-quiet");
    let src = dir.join("src");
    copy_into(&src, "2017/box.skp");
    std::fs::write(src.join("bad.skp"), b"not a model").unwrap();
    let r = skpwright(&[
        "--quiet",
        "convert",
        "--to",
        "2017",
        &path(&src),
        &path(dir.join("out")),
    ]);
    assert_eq!(r.code, FAILED);
    assert!(r.err.contains("bad.skp"), "{}", r.err);
    assert!(!r.err.contains("converted,"), "{}", r.err);
    assert!(!r.err.contains("written as"), "{}", r.err);

    let good = dir.join("good");
    copy_into(&good, "2017/box.skp");
    let r = skpwright(&[
        "--quiet",
        "convert",
        "--to",
        "2017",
        &path(&good),
        &path(dir.join("good-out")),
    ]);
    assert_eq!(r.code, OK, "{}", r.err);
    assert!(r.err.is_empty() && r.out.is_empty(), "{}{}", r.out, r.err);

    let before = tree(&dir.0);
    let r = skpwright(&[
        "--quiet",
        "convert",
        "-n",
        "--to",
        "2017",
        &path(&good),
        &path(dir.join("dry-out")),
    ]);
    assert_eq!(r.code, OK, "{}", r.err);
    assert!(r.err.is_empty() && r.out.is_empty(), "{}{}", r.out, r.err);
    assert_eq!(tree(&dir.0), before);
}

#[test]
fn dir_the_other_commands_read_a_directory_as_they_do_today() {
    let dir = scratch("dir-other-commands");
    let src = dir.join("src");
    copy_into(&src, "2017/box.skp");
    for c in ["id", "model", "json", "mesh", "verify"] {
        let r = skpwright(&[c, &path(&src)]);
        assert_eq!(r.code, FAILED, "{c}");
        assert!(r.err.contains("cannot read"), "{c}: {}", r.err);
        assert!(!r.err.contains("USAGE"), "{c}");
        assert!(r.out.is_empty(), "{c}");
    }
    let out = dir.join("copy.skp");
    let r = skpwright(&["copy", &path(&src), &path(&out)]);
    assert_eq!(r.code, FAILED);
    assert!(r.err.contains("cannot read"), "{}", r.err);
    assert!(!out.exists());
}

#[cfg(unix)]
#[test]
fn dir_no_default_outdir_for_a_root_asks_for_one() {
    let r = skpwright(&["convert", "--to", "2017", "/"]);
    assert_eq!(r.code, FAILED);
    assert!(r.err.contains("outdir"), "{}", r.err);
}

// ---- convert, directories: cases beyond the rows above

/// The vertices of the loose geometry at the top of a model.
#[cfg(target_os = "linux")]
fn root_vertices(file: &Path) -> usize {
    let m = model_at(file);
    let root = m.geometry.iter().find(|r| r.def_index.is_none()).unwrap();
    root.mesh.vertices.len()
}

/// `convert` of the directory `src` to 2017 under `out`.
fn convert_tree(src: &Path, out: &Path) -> Ran {
    skpwright(&["convert", "--to", "2017", &path(src), &path(out)])
}

/// `.` and `..` have no name as typed. The tool is run as a process, so
/// that its working directory is this test's alone.
#[test]
fn dir_dot_and_dot_dot_are_named_by_what_they_resolve_to() {
    let dir = scratch("dir-dots");
    let src = dir.join("src");
    copy_into(&src, "2017/box.skp");
    std::fs::create_dir(src.join("sub")).unwrap();
    for (cwd, spelled) in [
        (src.clone(), "."),
        (src.clone(), "./"),
        (src.join("sub"), ".."),
    ] {
        let done = std::process::Command::new(env!("CARGO_BIN_EXE_skpwright"))
            .args(["convert", "--to", "2017", spelled])
            .current_dir(&cwd)
            .output()
            .unwrap();
        let err = String::from_utf8_lossy(&done.stderr);
        assert!(done.status.success(), "{spelled}: {err}");
        assert!(dir.join("src-2017/box.skp").exists(), "{spelled}: {err}");
        std::fs::remove_dir_all(dir.join("src-2017")).unwrap();
    }
}

#[cfg(unix)]
#[test]
fn dir_default_outdir_of_a_linked_input_is_beside_what_it_leads_to() {
    let dir = scratch("dir-default-link");
    let src = dir.join("real/src");
    copy_into(&src, "2017/box.skp");
    std::os::unix::fs::symlink(&src, dir.join("link")).unwrap();
    for spelled in [
        path(dir.join("link")),
        format!("{}/", path(dir.join("link"))),
    ] {
        let r = skpwright(&["convert", "--to", "2017", &spelled]);
        assert_eq!(r.code, OK, "{spelled}: {}", r.err);
        assert!(dir.join("real/src-2017/box.skp").exists(), "{spelled}");
        assert!(!dir.join("link-2017").exists(), "{spelled}");
        std::fs::remove_dir_all(dir.join("real/src-2017")).unwrap();
    }
}

#[cfg(unix)]
#[test]
fn dir_a_default_outdir_that_links_into_the_input_is_refused() {
    let dir = scratch("dir-default-into");
    let src = dir.join("src");
    copy_into(&src, "2017/box.skp");
    std::os::unix::fs::symlink(&src, dir.join("src-2017")).unwrap();
    let before = tree(&dir.0);
    let r = skpwright(&["convert", "--force", "--to", "2017", &path(&src)]);
    assert_eq!(r.code, FAILED, "{}", r.err);
    assert!(r.err.contains("lies inside"), "{}", r.err);
    assert_eq!(tree(&dir.0), before);
}

#[cfg(unix)]
#[test]
fn dir_an_outdir_reaching_the_input_by_links_or_dots_is_refused() {
    use std::os::unix::fs::symlink;
    let dir = scratch("dir-sly");
    let src = dir.join("src");
    copy_into(&src.join("sub"), "2017/box.skp");
    symlink(&src, dir.join("same")).unwrap();
    symlink(src.join("sub"), dir.join("into")).unwrap();
    symlink(src.join("absent"), dir.join("dangling")).unwrap();
    std::fs::write(dir.join("a-file"), b"mine").unwrap();
    let before = tree(&dir.0);
    let base = path(&dir.0);
    for outdir in [
        "same",
        "same/new/deeper",
        "into",
        "into/new",
        "into/..",
        "new/../src",
        "new/../same/out",
        "src/new/..",
        "dangling",
        "dangling/out",
        "a-file/out",
    ] {
        for flag in ["--force", "--dry-run"] {
            let outdir = format!("{base}/{outdir}");
            let r = skpwright(&["convert", flag, "--to", "2017", &path(&src), &outdir]);
            assert_eq!(r.code, FAILED, "{outdir}: {}", r.err);
            assert!(r.err.contains("output directory"), "{outdir}: {}", r.err);
            assert!(!r.err.contains("converted"), "{outdir}: {}", r.err);
            assert_eq!(tree(&dir.0), before, "{outdir}");
        }
    }
}

#[test]
fn dir_an_outdir_under_a_file_is_refused() {
    let dir = scratch("dir-under-file");
    let src = dir.join("src");
    copy_into(&src, "2017/box.skp");
    std::fs::write(dir.join("a-file"), b"mine").unwrap();
    let before = tree(&dir.0);
    let outdir = path(dir.join("a-file").join("out"));
    for flag in ["--force", "--dry-run"] {
        let r = skpwright(&["convert", flag, "--to", "2017", &path(&src), &outdir]);
        assert_eq!(r.code, FAILED, "{flag}: {}", r.err);
        assert!(r.err.contains("output directory"), "{flag}: {}", r.err);
        assert!(!r.err.contains("converted"), "{flag}: {}", r.err);
        assert_eq!(tree(&dir.0), before, "{flag}");
    }
}

/// An outdir that leaves the input by `..` is allowed, and nothing is
/// made on the way to it.
#[test]
fn dir_an_outdir_stepping_back_creates_nothing_on_the_way() {
    let dir = scratch("dir-step-back");
    let src = dir.join("src");
    copy_into(&src, "2017/box.skp");
    let outdir = format!("{}/new/../../out", path(&src));
    let r = skpwright(&["convert", "--to", "2017", &path(&src), &outdir]);
    assert_eq!(r.code, OK, "{}", r.err);
    assert!(dir.join("out/box.skp").exists());
    assert_eq!(tree(&src), vec![PathBuf::from("box.skp")]);
}

#[test]
fn dir_the_walk_is_in_byte_order_of_names_in_each_directory() {
    let dir = scratch("dir-order");
    let src = dir.join("src");
    for rel in ["c.skp", "a/z.skp", "a.skp", "a/A.skp", "B.skp", "_.skp"] {
        copy_as("2017/box.skp", &src.join(rel));
    }
    let r = skpwright(&[
        "convert",
        "-n",
        "--to",
        "2017",
        &path(&src),
        &path(dir.join("o")),
    ]);
    assert_eq!(r.code, OK, "{}", r.err);
    let at: Vec<usize> = ["B.skp", "_.skp", "a/A.skp", "a/z.skp", "a.skp", "c.skp"]
        .iter()
        .map(|rel| {
            // One component at a time, so the separators are the
            // platform's, as in the line the tool prints.
            let file = rel.split('/').fold(src.clone(), |p, part| p.join(part));
            let line = format!("{} (2017) would be", path(file));
            r.err
                .find(&line)
                .unwrap_or_else(|| panic!("{rel}: {}", r.err))
        })
        .collect();
    assert!(at.windows(2).all(|w| w[0] < w[1]), "{at:?}: {}", r.err);
}

#[cfg(target_os = "linux")]
#[test]
fn dir_paths_that_differ_in_the_case_of_a_directory_collide() {
    let dir = scratch("dir-collide-dirs");
    let src = dir.join("src");
    copy_as("2017/box.skp", &src.join("A/x.skp"));
    copy_as("2017/house.skp", &src.join("a/X.SKP"));
    copy_as("2017/house.skp", &src.join("a/x.skp"));
    copy_as("2017/box.skp", &src.join("a/y.skp"));
    let out = dir.join("out");
    for (flag, count) in [
        ("--dry-run", "2 would be converted, 2 failed"),
        ("--force", "2 converted, 2 failed"),
    ] {
        let r = skpwright(&["convert", flag, "--to", "2017", &path(&src), &path(&out)]);
        assert_eq!(r.code, FAILED, "{flag}: {}", r.err);
        assert!(r.err.contains(count), "{flag}: {}", r.err);
        let first = path(src.join("A/x.skp"));
        for second in ["a/X.SKP", "a/x.skp"] {
            let second = path(src.join(second));
            assert!(
                r.err
                    .lines()
                    .any(|l| l.contains(&second) && l.contains(&first)),
                "{flag}: {}",
                r.err
            );
        }
    }
    assert_eq!(root_vertices(&out.join("A/x.skp")), 8);
    assert!(out.join("a/y.skp").exists());
    assert!(!out.join("a/x.skp").exists() && !out.join("a/X.SKP").exists());
}

/// Of two names that collide the first in byte order is the one written.
#[cfg(target_os = "linux")]
#[test]
fn dir_the_first_of_two_colliding_names_is_the_one_written() {
    let dir = scratch("dir-collide-first");
    let src = dir.join("src");
    copy_as("2017/box.skp", &src.join("A.skp"));
    copy_as("2017/house.skp", &src.join("a.skp"));
    let out = dir.join("out");
    let r = convert_tree(&src, &out);
    assert_eq!(r.code, FAILED, "{}", r.err);
    assert_eq!(root_vertices(&out.join("A.skp")), 8);
    assert!(!out.join("a.skp").exists());
}

#[cfg(unix)]
#[test]
fn dir_a_link_to_nothing_fails_if_it_is_named_as_a_model() {
    use std::os::unix::fs::symlink;
    let dir = scratch("dir-dangling");
    let src = dir.join("src");
    copy_into(&src, "2017/box.skp");
    symlink(dir.join("absent"), src.join("gone.skp")).unwrap();
    symlink(dir.join("absent"), src.join("gone.txt")).unwrap();
    // Neither is a file: a directory so named is walked, a socket is
    // passed over.
    copy_as("2017/box.skp", &src.join("folder.skp/in.skp"));
    let _socket = std::os::unix::net::UnixListener::bind(src.join("s.skp")).unwrap();
    let r = convert_tree(&src, &dir.join("out"));
    assert_eq!(r.code, FAILED, "{}", r.err);
    assert!(r.err.contains("gone.skp"), "{}", r.err);
    assert!(!r.err.contains("gone.txt"), "{}", r.err);
    assert!(r.err.contains("2 converted, 1 failed"), "{}", r.err);
    assert!(dir.join("out/folder.skp/in.skp").exists());
}

#[cfg(unix)]
#[test]
fn dir_a_directory_that_cannot_be_listed_counts_as_a_failure() {
    use std::os::unix::fs::PermissionsExt;
    let dir = scratch("dir-unreadable");
    let src = dir.join("src");
    copy_into(&src, "2017/box.skp");
    let closed = src.join("closed");
    std::fs::create_dir(&closed).unwrap();
    let mode = |m| {
        std::fs::set_permissions(&closed, std::fs::Permissions::from_mode(m)).unwrap();
    };
    mode(0);
    // A user who may list anything cannot meet this case.
    if std::fs::read_dir(&closed).is_ok() {
        mode(0o755);
        return;
    }
    let with_a_file = convert_tree(&src, &dir.join("out"));
    std::fs::remove_file(src.join("box.skp")).unwrap();
    let alone = convert_tree(&src, &dir.join("out2"));
    // The input itself.
    let root = convert_tree(&closed, &dir.join("out3"));
    mode(0o755);
    for (r, count) in [
        (&with_a_file, "1 converted, 1 failed"),
        (&alone, "0 converted, 1 failed"),
    ] {
        assert_eq!(r.code, FAILED, "{}", r.err);
        assert!(r.err.contains("cannot read directory"), "{}", r.err);
        assert!(r.err.contains(count), "{}", r.err);
        assert!(!r.err.contains("no .skp files"), "{}", r.err);
    }
    assert_eq!(root.code, FAILED, "{}", root.err);
    assert!(root.err.contains("cannot read directory"), "{}", root.err);
    assert!(!root.err.contains("converted"), "{}", root.err);
}

#[cfg(target_os = "linux")]
#[test]
fn dir_names_that_are_not_text_are_converted_and_kept() {
    use std::os::unix::ffi::OsStrExt;
    let name = |b: &'static [u8]| std::ffi::OsStr::from_bytes(b);
    let dir = scratch("dir-bytes");
    let src = dir.join("src");
    let rel = Path::new(name(b"d\xff")).join(name(b"caf\xe9.SKP"));
    copy_as("2017/box.skp", &src.join(&rel));
    // Other bytes, though the two print alike: no collision.
    let other = Path::new(name(b"d\xff")).join(name(b"caf\xe8.SKP"));
    copy_as("2017/box.skp", &src.join(&other));
    let out = dir.join("out");
    let r = convert_tree(&src, &out);
    assert_eq!(r.code, OK, "{}", r.err);
    assert!(out.join(&rel).exists() && out.join(&other).exists());
}

#[test]
fn dir_a_directory_that_cannot_be_made_fails_its_files_only() {
    let dir = scratch("dir-no-make");
    let src = dir.join("src");
    copy_as("2017/box.skp", &src.join("sub/in.skp"));
    copy_into(&src, "2017/box.skp");
    let out = dir.join("out");
    std::fs::create_dir(&out).unwrap();
    std::fs::write(out.join("sub"), b"mine").unwrap();
    for flags in [&[][..], &["--force"][..]] {
        let _ = std::fs::remove_file(out.join("box.skp"));
        let (src_s, out_s) = (path(&src), path(&out));
        let mut args = vec!["convert", "--to", "2017"];
        args.extend_from_slice(flags);
        args.extend([src_s.as_str(), out_s.as_str()]);
        let r = skpwright(&args);
        assert_eq!(r.code, FAILED, "{}", r.err);
        assert!(r.err.contains("in.skp"), "{}", r.err);
        assert!(r.err.contains("1 converted, 1 failed"), "{}", r.err);
        assert_eq!(std::fs::read(out.join("sub")).unwrap(), b"mine");
    }
}

#[test]
fn dir_a_file_that_does_not_convert_leaves_no_directory_behind() {
    let dir = scratch("dir-no-empty");
    let src = dir.join("src");
    std::fs::create_dir_all(src.join("sub")).unwrap();
    std::fs::write(src.join("sub/bad.skp"), b"not a model").unwrap();
    let out = dir.join("out");
    let r = convert_tree(&src, &out);
    assert_eq!(r.code, FAILED, "{}", r.err);
    assert!(r.err.contains("0 converted, 1 failed"), "{}", r.err);
    assert!(!out.exists());
}

/// Making directories belongs to directory mode: a single file still
/// needs its output's directory to be there.
#[test]
fn convert_of_one_file_makes_no_directory() {
    let dir = scratch("file-no-dirs");
    let input = copy_into(&dir.0, "2017/box.skp");
    let out = dir.join("new/out.skp");
    let r = skpwright(&["convert", "--to", "2017", &path(&input), &path(&out)]);
    assert_eq!(r.code, FAILED, "{}", r.err);
    assert!(!dir.join("new").exists());
}

// ---- convert, directories: an output that lands in an input (D9, the rule of
// ---- the resolved output path)

/// The layout of the first two cases: `proj/src/x.skp` (box) is an input
/// whose output is `proj/x.skp`, and `proj/src/src/x.skp` (house) is an input
/// whose output is `proj/src/x.skp`, the first input itself.
fn inside_layout(name: &str) -> (Scratch, PathBuf, PathBuf) {
    let dir = scratch(name);
    let proj = dir.join("proj");
    let src = proj.join("src");
    copy_as("2017/box.skp", &src.join("x.skp"));
    copy_as("2017/house.skp", &src.join("src/x.skp"));
    (dir, proj, src)
}

#[test]
fn dir_an_output_inside_the_input_dir_fails_that_file_only() {
    let (dir, proj, src) = inside_layout("dir-into-input");
    let before_tree = tree(&proj);
    let before_x = std::fs::read(src.join("x.skp")).unwrap();
    let r = skpwright(&[
        "convert",
        "--force",
        "--to",
        "2017",
        &path(&src),
        &path(&proj),
    ]);
    assert_eq!(r.code, FAILED, "{}", r.err);
    assert!(
        r.err.contains("is inside the input directory") || r.err.contains("is the input"),
        "{}",
        r.err
    );
    assert!(r.err.contains("1 converted, 1 failed"), "{}", r.err);
    assert!(proj.join("x.skp").exists());
    assert_eq!(std::fs::read(src.join("x.skp")).unwrap(), before_x);
    let mut expected = before_tree;
    expected.push(PathBuf::from("x.skp"));
    expected.sort();
    assert_eq!(tree(&proj), expected);
    drop(dir);
}

#[test]
fn dir_an_output_inside_the_input_dir_fails_without_force_too() {
    let (dir, proj, src) = inside_layout("dir-into-input-plain");
    let before_tree = tree(&proj);
    let before_x = std::fs::read(src.join("x.skp")).unwrap();
    let r = skpwright(&["convert", "--to", "2017", &path(&src), &path(&proj)]);
    assert_eq!(r.code, FAILED, "{}", r.err);
    // The rule, not the existing-output check, is what refuses the file.
    assert!(
        r.err.contains("is inside the input directory") || r.err.contains("is the input"),
        "{}",
        r.err
    );
    assert!(r.err.contains("1 converted, 1 failed"), "{}", r.err);
    assert!(proj.join("x.skp").exists());
    assert_eq!(std::fs::read(src.join("x.skp")).unwrap(), before_x);
    let mut expected = before_tree;
    expected.push(PathBuf::from("x.skp"));
    expected.sort();
    assert_eq!(tree(&proj), expected);
    drop(dir);
}

#[test]
fn dir_an_output_inside_the_input_dir_fails_in_a_dry_run_too() {
    let (dir, proj, src) = inside_layout("dir-into-input-dry");
    let before_tree = tree(&proj);
    for flag in ["--dry-run", "-n"] {
        let r = skpwright(&["convert", flag, "--to", "2017", &path(&src), &path(&proj)]);
        assert_eq!(r.code, FAILED, "{flag}: {}", r.err);
        assert!(
            r.err.contains("1 would be converted, 1 failed"),
            "{flag}: {}",
            r.err
        );
        assert!(
            r.err.contains("is inside the input directory") || r.err.contains("is the input"),
            "{flag}: {}",
            r.err
        );
        assert_eq!(tree(&proj), before_tree, "{flag}: something was created");
    }
    drop(dir);
}

#[cfg(unix)]
#[test]
fn dir_an_output_routed_through_a_link_into_the_input_dir_fails() {
    let dir = scratch("dir-link-into-input");
    let inp = dir.join("dir");
    copy_into(&inp.join("sub"), "2017/house.skp");
    copy_into(&inp, "2017/box.skp");
    std::fs::create_dir(inp.join("inner")).unwrap();
    let out = dir.join("out");
    std::fs::create_dir(&out).unwrap();
    // out/sub is a link into the input: the output of dir/sub/house.skp
    // would land in dir/inner.
    std::os::unix::fs::symlink(inp.join("inner"), out.join("sub")).unwrap();
    let before = tree(&inp);
    let r = skpwright(&["convert", "--to", "2017", &path(&inp), &path(&out)]);
    assert_eq!(r.code, FAILED, "{}", r.err);
    assert!(r.err.contains("is inside the input directory"), "{}", r.err);
    assert!(r.err.contains("1 converted, 1 failed"), "{}", r.err);
    assert!(out.join("box.skp").exists());
    assert_eq!(tree(&inp), before, "something was created under the input");
    drop(dir);
}

#[cfg(unix)]
#[test]
fn dir_an_output_that_is_another_inputs_link_target_fails_and_is_kept() {
    let dir = scratch("dir-link-target");
    let inp = dir.join("dir");
    copy_as("2017/house.skp", &inp.join("a.skp"));
    let out = dir.join("out");
    copy_as("2017/box.skp", &out.join("a.skp"));
    // dir/b.skp is a link to out/a.skp, which is also the output of a.skp.
    std::os::unix::fs::symlink(out.join("a.skp"), inp.join("b.skp")).unwrap();
    let before = std::fs::read(out.join("a.skp")).unwrap();
    let r = skpwright(&[
        "convert",
        "--force",
        "--to",
        "2017",
        &path(&inp),
        &path(&out),
    ]);
    assert_eq!(r.code, FAILED, "{}", r.err);
    assert!(r.err.contains("is the input"), "{}", r.err);
    assert!(r.err.contains("1 converted, 1 failed"), "{}", r.err);
    assert_eq!(std::fs::read(out.join("a.skp")).unwrap(), before);
    assert!(out.join("b.skp").exists());
    drop(dir);
}

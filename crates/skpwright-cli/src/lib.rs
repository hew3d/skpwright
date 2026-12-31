//! The `skpwright` command line (`docs/SDK.md`).
//!
//! ```text
//! skpwright [global options] <command> [options] <file>...
//! ```
//!
//! Global options come before the command and apply to every command;
//! a command's own options come after it; the files come last. A help
//! page is output: `--help` prints to stdout and exits 0. A usage error
//! prints what was wrong and the page to stderr and exits 2. A file that
//! cannot be read or written exits 1. `--help` is help where an option
//! may stand; after a file it is an option out of place.

#![doc(hidden)]
#![doc(
    html_logo_url = "https://raw.githubusercontent.com/hew3d/skpwright/main/brand/icon.png",
    html_favicon_url = "https://raw.githubusercontent.com/hew3d/skpwright/main/brand/icon-small.png"
)]

mod help;
mod report;

use std::collections::{hash_map::Entry, HashMap};
use std::ffi::{OsStr, OsString};
use std::io::Write;
use std::path::{Path, PathBuf};

/// The command ran.
pub const OK: i32 = 0;
/// A file could not be read, converted, verified or written.
pub const FAILED: i32 = 1;
/// The command line was not understood.
pub const USAGE: i32 = 2;
/// `validate` found something SketchUp refuses or changes.
pub const FOUND: i32 = 3;

/// Where a command writes, and how much.
struct Io<'a> {
    out: &'a mut dyn Write,
    err: &'a mut dyn Write,
    /// `--quiet`: no notes and no status lines, errors only.
    quiet: bool,
}

impl Io<'_> {
    /// An error: always printed.
    fn error(&mut self, message: &str) {
        let _ = writeln!(self.err, "skpwright: {message}");
    }
    /// A note or a status line: printed unless `--quiet`.
    fn note(&mut self, message: &str) {
        if !self.quiet {
            let _ = writeln!(self.err, "skpwright: {message}");
        }
    }
    /// What was wrong with the command line, then the page that says how
    /// it should read.
    fn usage(&mut self, message: &str, page: &str) -> i32 {
        let _ = writeln!(self.err, "skpwright: {message}\n");
        let _ = write!(self.err, "{page}");
        USAGE
    }
}

/// One command: its name, the line the top-level page lists it with, its
/// own page, the options it takes and the files it expects.
struct Command {
    name: &'static str,
    page: &'static str,
    /// Options as `(long, short, takes a value)`.
    options: &'static [(&'static str, Option<char>, bool)],
    /// Fewest and most files.
    files: (usize, usize),
    /// What the files are, for the message when one is missing.
    expects: &'static str,
    run: fn(&Parsed, &mut Io) -> i32,
}

const COMMANDS: &[Command] = &[
    Command {
        name: "convert",
        page: help::CONVERT,
        options: &[
            ("to", None, true),
            ("force", Some('f'), false),
            ("dry-run", Some('n'), false),
            ("unchecked", None, false),
        ],
        files: (1, 2),
        expects: "<in.skp|dir> [<out>]",
        run: convert,
    },
    Command {
        name: "model",
        page: help::MODEL,
        options: &[],
        files: (1, 1),
        expects: "<file.skp>",
        run: model,
    },
    Command {
        name: "id",
        page: help::ID,
        options: &[],
        files: (1, 1),
        expects: "<file.skp>",
        run: id,
    },
    Command {
        name: "json",
        page: help::JSON,
        options: &[("no-binary", None, false), ("no-carried", None, false)],
        files: (1, 1),
        expects: "<file.skp>",
        run: json,
    },
    Command {
        name: "build",
        page: help::BUILD,
        options: &[("to", None, true), ("force", Some('f'), false)],
        files: (2, 2),
        expects: "<in.json> <out.skp>",
        run: build,
    },
    Command {
        name: "mesh",
        page: help::MESH,
        options: &[],
        files: (1, 1),
        expects: "<file.skp>",
        run: mesh,
    },
    Command {
        name: "verify",
        page: help::VERIFY,
        options: &[("records", None, false), ("undecoded", None, false)],
        files: (1, 1),
        expects: "<file.skp>",
        run: verify,
    },
    Command {
        name: "validate",
        page: help::VALIDATE,
        options: &[],
        files: (1, 1),
        expects: "<file.skp>",
        run: validate,
    },
    Command {
        name: "copy",
        page: help::COPY,
        options: &[("repack", None, false), ("force", Some('f'), false)],
        files: (2, 2),
        expects: "<in.skp> <out.skp>",
        run: copy,
    },
];

/// A command's arguments, parsed.
struct Parsed {
    /// Options given, by long name, with the value of those that take one.
    options: Vec<(&'static str, Option<String>)>,
    /// The files, as the system gave their names: a name need not be
    /// text.
    files: Vec<PathBuf>,
}

/// Why a command's arguments did not parse.
enum Stop {
    /// Help was asked for.
    Help,
    /// The command line is wrong, in these words.
    Wrong(String),
}

impl Parsed {
    fn has(&self, name: &str) -> bool {
        self.options.iter().any(|(n, _)| *n == name)
    }
    fn value(&self, name: &str) -> Option<&str> {
        self.options
            .iter()
            .find(|(n, _)| *n == name)
            .and_then(|(_, v)| v.as_deref())
    }
}

/// Parse a command's arguments: its options, then its files. An option
/// after the first file is an error, so that a file name is never taken
/// for an option's value or the reverse; `--` ends the options for a
/// file whose name starts with a dash. `--help` is an option like any
/// other: it is help where an option may stand, and not as the value of
/// another option or after a file.
fn parse(command: &Command, args: &[OsString]) -> Result<Parsed, Stop> {
    let name = command.name;
    let wrong = |message: String| Err(Stop::Wrong(message));
    let mut parsed = Parsed {
        options: Vec::new(),
        files: Vec::new(),
    };
    let mut only_files = false;
    let mut i = 0;
    while i < args.len() {
        let raw = &args[i];
        i += 1;
        // An argument that is not text can only be a file name.
        let arg = match raw.to_str() {
            Some(a) if !only_files && a.starts_with('-') && a != "-" => a,
            _ => {
                parsed.files.push(PathBuf::from(raw));
                continue;
            }
        };
        if arg == "--" {
            only_files = true;
            continue;
        }
        if !parsed.files.is_empty() {
            return wrong(format!(
                "{name}: option \"{arg}\" comes after a file; options go before the files"
            ));
        }
        if arg == "-h" || arg == "--help" {
            return Err(Stop::Help);
        }
        let (key, inline) = match arg.split_once('=') {
            Some((k, v)) if k.starts_with("--") => (k, Some(v.to_string())),
            _ => (arg, None),
        };
        if key == "--help" {
            return wrong(format!("{name}: --help takes no value"));
        }
        let found = command.options.iter().find(|(long, short, _)| {
            key.strip_prefix("--") == Some(*long)
                || (key.len() == 2 && key.chars().nth(1) == *short && short.is_some())
        });
        let Some((long, _, takes_value)) = found else {
            return wrong(format!("{name}: unrecognized option \"{key}\""));
        };
        if parsed.has(long) {
            return wrong(format!("{name}: option --{long} is given twice"));
        }
        let value = match (takes_value, inline) {
            (true, Some(v)) => Some(v),
            (true, None) => {
                let Some(v) = args.get(i) else {
                    return wrong(format!("{name}: --{long} needs a value"));
                };
                i += 1;
                Some(v.to_string_lossy().into_owned())
            }
            (false, Some(_)) => return wrong(format!("{name}: --{long} takes no value")),
            (false, None) => None,
        };
        parsed.options.push((long, value));
    }
    let (least, most) = command.files;
    if parsed.files.len() < least {
        return wrong(format!("{name}: missing {}", command.expects));
    }
    if parsed.files.len() > most {
        return wrong(format!(
            "{name}: unexpected argument \"{}\"",
            parsed.files[most].display()
        ));
    }
    Ok(parsed)
}

/// A mistyped command names the nearest real one.
fn unknown_command(typed: &str) -> String {
    // A short word is near every short name: the fewer its letters, the
    // fewer may differ.
    let allowed = match typed.chars().count() {
        0 | 1 => 0,
        2..=4 => 1,
        _ => 2,
    };
    let nearest = COMMANDS
        .iter()
        .map(|c| (edit_distance(typed, c.name), c.name))
        .filter(|(d, _)| *d <= allowed)
        .min_by_key(|(d, _)| *d);
    match nearest {
        Some((_, guess)) => format!("unknown command \"{typed}\". Did you mean \"{guess}\"?"),
        None => format!("unknown command \"{typed}\""),
    }
}

/// Levenshtein distance, for [`unknown_command`].
fn edit_distance(a: &str, b: &str) -> usize {
    let (a, b): (Vec<char>, Vec<char>) = (a.chars().collect(), b.chars().collect());
    let mut prev: Vec<usize> = (0..=b.len()).collect();
    let mut row = vec![0usize; b.len() + 1];
    for (i, ca) in a.iter().enumerate() {
        row[0] = i + 1;
        for (j, cb) in b.iter().enumerate() {
            let cost = usize::from(ca != cb);
            row[j + 1] = (prev[j] + cost).min(prev[j + 1] + 1).min(row[j] + 1);
        }
        std::mem::swap(&mut prev, &mut row);
    }
    prev[b.len()]
}

/// Run the command line `args` (without the program name) and return the
/// exit status.
pub fn run<S: AsRef<OsStr>>(args: &[S], out: &mut dyn Write, err: &mut dyn Write) -> i32 {
    let args: Vec<OsString> = args.iter().map(|a| a.as_ref().to_os_string()).collect();
    run_os(&args, out, err)
}

fn run_os(args: &[OsString], out: &mut dyn Write, err: &mut dyn Write) -> i32 {
    let mut io = Io {
        out,
        err,
        quiet: false,
    };
    // Global options, up to the command.
    let mut i = 0;
    while let Some(arg) = args.get(i) {
        match arg.to_str().unwrap_or("") {
            "-q" | "--quiet" => io.quiet = true,
            "-h" | "--help" => {
                let _ = write!(io.out, "{}", help::top());
                return OK;
            }
            "-V" | "--version" => {
                let _ = writeln!(io.out, "skpwright {}", env!("CARGO_PKG_VERSION"));
                return OK;
            }
            "--" => {
                // The end of the options: the command is next.
                i += 1;
                break;
            }
            a if a.starts_with('-') && a != "-" => {
                let message = match a.split_once('=') {
                    Some((k @ ("--quiet" | "--help" | "--version"), _)) => {
                        format!("{k} takes no value")
                    }
                    _ => format!("unrecognized global option \"{a}\""),
                };
                return io.usage(&message, &help::top());
            }
            _ => break,
        }
        i += 1;
    }
    let Some(name) = args.get(i) else {
        return io.usage("missing command", &help::top());
    };
    let name = name.to_string_lossy();
    let rest = &args[i + 1..];
    if name == "help" {
        // `skpwright help <command>` reads as `skpwright <command> --help`.
        let words: Vec<String> = rest
            .iter()
            .map(|a| a.to_string_lossy().into_owned())
            .collect();
        return match words.as_slice() {
            [] => {
                let _ = write!(io.out, "{}", help::top());
                OK
            }
            [h] if h == "-h" || h == "--help" || h == "help" => {
                let _ = write!(io.out, "{}", help::top());
                OK
            }
            [c] => match COMMANDS.iter().find(|x| x.name == c) {
                Some(command) => {
                    let _ = write!(io.out, "{}", command.page);
                    OK
                }
                None => io.usage(&unknown_command(c), &help::top()),
            },
            [_, extra, ..] => io.usage(
                &format!("help: unexpected argument \"{extra}\"; help takes one command"),
                &help::top(),
            ),
        };
    }
    let Some(command) = COMMANDS.iter().find(|c| c.name == name) else {
        return io.usage(&unknown_command(&name), &help::top());
    };
    match parse(command, rest) {
        Ok(parsed) => (command.run)(&parsed, &mut io),
        Err(Stop::Help) => {
            let _ = write!(io.out, "{}", command.page);
            OK
        }
        Err(Stop::Wrong(message)) => io.usage(&message, command.page),
    }
}

// ---- the commands

fn read(path: &Path, io: &mut Io) -> Option<Vec<u8>> {
    match std::fs::read(path) {
        Ok(d) => Some(d),
        Err(e) => {
            io.error(&format!("cannot read {}: {e}", path.display()));
            None
        }
    }
}

fn read_model(path: &Path, io: &mut Io) -> Option<(Vec<u8>, skpwright::Model)> {
    let data = read(path, io)?;
    match skpwright::Model::parse(&data) {
        Ok(m) => Some((data, m)),
        Err(e) => {
            io.error(&format!("{}: {e}", path.display()));
            None
        }
    }
}

/// Whether `output` may be written: nothing is there, or `--force`
/// allows replacing it. A link counts as something, whether or not what
/// it points at exists.
fn may_write(output: &Path, force: bool, io: &mut Io) -> bool {
    if force || std::fs::symlink_metadata(output).is_err() {
        return true;
    }
    io.error(&format!(
        "{} exists; pass --force to replace it, or name another file",
        output.display()
    ));
    false
}

/// Whether two paths name one file: the same path once resolved, or, by
/// another name, the same file on disk.
fn same_file(a: &Path, b: &Path) -> bool {
    if let (Ok(x), Ok(y)) = (std::fs::canonicalize(a), std::fs::canonicalize(b)) {
        if x == y {
            return true;
        }
    }
    #[cfg(unix)]
    {
        use std::os::unix::fs::MetadataExt;
        if let (Ok(x), Ok(y)) = (std::fs::metadata(a), std::fs::metadata(b)) {
            return x.dev() == y.dev() && x.ino() == y.ino();
        }
    }
    false
}

/// Write `bytes` as `output`: to a file of another name beside it, which
/// then takes its place. A failure leaves no part of a file behind, and
/// what `output` was before — a link, another name of some file — is
/// replaced, not written through.
///
/// A file that is replaced hands its permissions to the one that takes
/// its place. Two outputs are written in place instead: one that is no
/// file at all (a device, a pipe), and a file in a directory that takes
/// no new file.
fn write_file(output: &Path, bytes: &[u8]) -> std::io::Result<()> {
    if output.file_name().is_none() {
        return Err(std::io::Error::other("the output names no file"));
    }
    let was = std::fs::symlink_metadata(output).ok();
    let kind = was.as_ref().map(|m| m.file_type());
    if kind.is_some_and(|k| !k.is_file() && !k.is_symlink()) {
        return std::fs::write(output, bytes);
    }
    let replaces_a_file = kind.is_some_and(|k| k.is_file());
    // A name of its own length, whatever the output's.
    let part = output.with_file_name(format!(".skpwright-{}.part", std::process::id()));
    let written = (|| {
        let made = std::fs::OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(&part);
        let mut file = match made {
            Ok(file) => file,
            Err(e) if replaces_a_file && e.kind() == std::io::ErrorKind::PermissionDenied => {
                return std::fs::write(output, bytes);
            }
            Err(e) => return Err(e),
        };
        let filled = file
            .write_all(bytes)
            .and_then(|()| match &was {
                Some(m) if replaces_a_file => file.set_permissions(m.permissions()),
                _ => Ok(()),
            })
            .and_then(|()| file.sync_all());
        drop(file);
        let placed = filled.and_then(|()| std::fs::rename(&part, output));
        if placed.is_err() {
            let _ = std::fs::remove_file(&part);
        }
        placed
    })();
    written
}

fn id(p: &Parsed, io: &mut Io) -> i32 {
    let Some(data) = read(&p.files[0], io) else {
        return FAILED;
    };
    match report::id(&data, io.out) {
        Ok(()) => OK,
        Err(e) => {
            io.error(&format!("{}: {e}", p.files[0].display()));
            FAILED
        }
    }
}

fn model(p: &Parsed, io: &mut Io) -> i32 {
    let Some((data, m)) = read_model(&p.files[0], io) else {
        return FAILED;
    };
    report::summary(&p.files[0].to_string_lossy(), m.as_raw(), &data, io.out);
    OK
}

fn json(p: &Parsed, io: &mut Io) -> i32 {
    let Some((_, m)) = read_model(&p.files[0], io) else {
        return FAILED;
    };
    let mut options = skpwright::JsonOptions::default();
    options.binary = !p.has("no-binary");
    options.carried = !p.has("no-carried");
    let _ = writeln!(io.out, "{}", m.to_json_with(&options));
    OK
}

/// Write the model a JSON document holds as a `.skp` file.
fn build(p: &Parsed, io: &mut Io) -> i32 {
    let to = match p.value("to").map(target).transpose() {
        Ok(to) => to.unwrap_or(Target(skpwright::Release::LATEST)),
        Err(e) => return io.usage(&format!("build: {e}"), help::BUILD),
    };
    let (input, output) = (p.files[0].as_path(), p.files[1].as_path());
    let Some(data) = read(input, io) else {
        return FAILED;
    };
    let loaded = std::str::from_utf8(&data)
        .map_err(|e| format!("not UTF-8 text: {e}"))
        .and_then(|text| skpwright::Model::from_json(text).map_err(|e| e.to_string()));
    let loaded = match loaded {
        Ok(loaded) => loaded,
        Err(e) => {
            io.error(&format!("{}: {e}", input.display()));
            return FAILED;
        }
    };
    if same_file(input, output) {
        io.error(&format!(
            "{} is the input; name another output",
            output.display()
        ));
        return FAILED;
    }
    if !may_write(output, p.has("force"), io) {
        return FAILED;
    }
    for n in &loaded.notes {
        io.note(&format!("note: {n}"));
    }
    let options = skpwright::WriteOptions::new().release(to.0);
    let written = match loaded.model.to_bytes(&options) {
        Ok(written) => written,
        Err(e) => {
            io.error(&format!("cannot write {}: {e}", output.display()));
            return FAILED;
        }
    };
    for n in &written.notes {
        io.note(&format!("note: {n}"));
    }
    match write_file(output, &written.bytes) {
        Ok(()) => {
            io.note(&format!(
                "{} written as {} ({})",
                input.display(),
                output.display(),
                to.name()
            ));
            OK
        }
        Err(e) => {
            io.error(&format!("cannot write {}: {e}", output.display()));
            FAILED
        }
    }
}

fn mesh(p: &Parsed, io: &mut Io) -> i32 {
    let Some((_, m)) = read_model(&p.files[0], io) else {
        return FAILED;
    };
    match m.mesh_json() {
        Ok(json) => {
            let _ = writeln!(io.out, "{json}");
            OK
        }
        Err(e) => {
            io.error(&format!("{}: {e}", p.files[0].display()));
            FAILED
        }
    }
}

/// The target of `convert`: the latest release (2027) when `--to` is not
/// given, else one release of either container, named by its year
/// (`2013` to `2027`) or, for a stream release, by `3` to `8`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Target(skpwright::Release);

impl Target {
    /// The name `convert` puts in an output's name and in what it reports.
    fn name(self) -> String {
        self.0.name().to_string()
    }
}

fn target(name: &str) -> Result<Target, String> {
    name.parse::<skpwright::Release>().map(Target).map_err(|_| {
        let names: Vec<&str> = skpwright::Release::ALL.iter().map(|r| r.name()).collect();
        format!("--to takes one of {}, not \"{name}\"", names.join(", "))
    })
}

fn convert(p: &Parsed, io: &mut Io) -> i32 {
    let to = match p.value("to").map(target).transpose() {
        Ok(to) => to.unwrap_or(Target(skpwright::Release::LATEST)),
        Err(e) => return io.usage(&format!("convert: {e}"), help::CONVERT),
    };
    let input = p.files[0].as_path();
    let output = p.files.get(1).map(PathBuf::as_path);
    let how = Conversion {
        target: to,
        force: p.has("force"),
        dry_run: p.has("dry-run"),
        unchecked: p.has("unchecked"),
        make_dirs: false,
    };
    if std::fs::metadata(input).is_ok_and(|m| m.is_dir()) {
        return convert_dir(input, output, how, io);
    }
    convert_file(input, output, how, io)
}

/// What `convert` does with each of its files.
#[derive(Clone, Copy)]
struct Conversion {
    /// The release to write.
    target: Target,
    /// Replace an output that exists.
    force: bool,
    /// Convert in memory and report what would be written.
    dry_run: bool,
    /// Write past the check of the model's findings.
    unchecked: bool,
    /// Create the directories the output needs.
    make_dirs: bool,
}

/// Where `path` leads: made absolute, with every part that exists
/// resolved (links followed) and the rest appended. A `..` takes away the
/// part before it, so that the result never goes through a directory
/// that is not there. A part that cannot be resolved — a link to
/// nothing, a file used as a directory — is an error.
fn resolve(path: &Path) -> std::io::Result<PathBuf> {
    use std::path::Component;
    let mut resolved = PathBuf::new();
    for part in std::path::absolute(path)?.components() {
        match part {
            Component::CurDir => {}
            Component::ParentDir => {
                resolved.pop();
            }
            Component::Normal(name) => {
                resolved.push(name);
                match std::fs::symlink_metadata(&resolved) {
                    Ok(_) => resolved = std::fs::canonicalize(&resolved)?,
                    Err(e) if e.kind() == std::io::ErrorKind::NotFound => {
                        // Windows calls a name under a file not found.
                        let under = resolved.parent().map(std::fs::metadata);
                        if matches!(under, Some(Ok(m)) if !m.is_dir()) {
                            return Err(std::io::ErrorKind::NotADirectory.into());
                        }
                    }
                    Err(e) => return Err(e),
                }
            }
            Component::Prefix(_) | Component::RootDir => resolved.push(part),
        }
    }
    Ok(resolved)
}

/// Whether the resolved `path` is the resolved directory `dir` or lies
/// inside it: by name, and by identity, so that another spelling of the
/// directory is still the directory.
fn within(path: &Path, dir: &Path) -> bool {
    path.starts_with(dir) || path.ancestors().any(|a| same_file(a, dir))
}

/// The inputs of a directory conversion, to keep every output off them.
struct Inputs {
    /// The input directory, resolved.
    dir: PathBuf,
    /// Each input as `(resolved, as shown)`, by its resolved path with
    /// ASCII case ignored.
    files: HashMap<Vec<u8>, Vec<(PathBuf, PathBuf)>>,
}

/// A resolved path as a key that ignores ASCII case.
fn folded(path: &Path) -> Vec<u8> {
    path.as_os_str().as_encoded_bytes().to_ascii_lowercase()
}

impl Inputs {
    /// What was found under `input`, which resolves to `dir`.
    fn new(dir: PathBuf, input: &Path, found: &[Found]) -> Inputs {
        let mut files: HashMap<_, Vec<_>> = HashMap::new();
        for item in found {
            let Found::File(rel) = item else { continue };
            let shown = input.join(rel);
            // One that does not resolve fails when it is read.
            if let Ok(resolved) = std::fs::canonicalize(&shown) {
                files
                    .entry(folded(&resolved))
                    .or_default()
                    .push((resolved, shown));
            }
        }
        Inputs { dir, files }
    }

    /// The input, as shown, that the resolved `path` is. Paths that
    /// differ in case are one where the file system says so.
    fn at(&self, path: &Path) -> Option<&Path> {
        self.files
            .get(&folded(path))?
            .iter()
            .find(|(r, _)| r == path || same_file(r, path))
            .map(|(_, shown)| shown.as_path())
    }

    /// Check that writing `output` puts nothing in the input directory
    /// and replaces no input. Two places count: the name that is
    /// written, in its resolved directory, and what that name leads to
    /// if it is a link. The error is the message to print; `input` is
    /// the input directory as shown.
    fn check(&self, output: &Path, input: &Path) -> Result<(), String> {
        let unusable = |e: std::io::Error| format!("cannot write {}: {e}", output.display());
        let (Some(parent), Some(name)) = (output.parent(), output.file_name()) else {
            return Err(format!(
                "cannot write {}: it names no file",
                output.display()
            ));
        };
        let place = resolve(parent).map_err(unusable)?.join(name);
        let leads_to = match resolve(output) {
            Ok(to) => Some(to),
            // A link to nothing: it is replaced, never written through,
            // so its own place is all that counts.
            Err(_) if std::fs::symlink_metadata(output).is_ok_and(|m| m.is_symlink()) => None,
            Err(e) => return Err(unusable(e)),
        };
        let places = || std::iter::once(&place).chain(&leads_to);
        if places().any(|p| within(p, &self.dir)) {
            return Err(format!(
                "{} is inside the input directory {}",
                output.display(),
                input.display()
            ));
        }
        if let Some(other) = places().find_map(|p| self.at(p)) {
            return Err(format!(
                "{} is the input {}",
                output.display(),
                other.display()
            ));
        }
        Ok(())
    }
}

/// The output directory of a directory conversion, checked: `outdir`, or
/// `<name-of-input>-<target>` beside the input. It must lie outside the
/// input, which resolves to `source`, and be a directory if it exists.
/// The path returned is the one to write under and to show. The error is
/// the message to print.
fn output_dir(
    input: &Path,
    source: &Path,
    target: Target,
    outdir: Option<&Path>,
) -> Result<PathBuf, String> {
    use std::path::Component;
    let wanted = match outdir {
        Some(o) => o.to_path_buf(),
        None => {
            let Some(base) = source.file_name() else {
                return Err(format!(
                    "{} has no name to make an output directory's from; name <outdir>",
                    input.display()
                ));
            };
            let mut name = base.to_os_string();
            name.push(format!("-{}", target.name()));
            // Beside the input as it was typed, when that is the same
            // place: its last part is the directory's own name, no link.
            let typed: PathBuf = input.components().collect();
            let is_itself = typed.file_name() == Some(base)
                && std::fs::symlink_metadata(&typed).is_ok_and(|m| m.is_dir());
            if is_itself {
                typed.with_file_name(name)
            } else {
                source.with_file_name(name)
            }
        }
    };
    let refused = |why: &str| Err(format!("output directory {} {why}", wanted.display()));
    let resolved = match resolve(&wanted) {
        Ok(r) => r,
        Err(e) => return refused(&format!("cannot be used: {e}")),
    };
    if within(&resolved, source) {
        return refused(&format!(
            "is {} or lies inside it; name a directory outside it",
            input.display()
        ));
    }
    if std::fs::metadata(&resolved).is_ok_and(|m| !m.is_dir()) {
        return refused("exists and is not a directory");
    }
    // A `..` after a name may step back out of a directory that is not
    // there, which creating the path as typed would make.
    let steps_back = wanted
        .components()
        .skip_while(|c| !matches!(c, Component::Normal(_)))
        .any(|c| c == Component::ParentDir);
    Ok(if steps_back { resolved } else { wanted })
}

/// What a walk of the input directory found, by path relative to it.
enum Found {
    /// A `.skp` file to convert.
    File(PathBuf),
    /// Something that could not be looked at, in these words.
    Failed(String),
}

/// Walk the directory `root.join(rel)`, adding to `found` every file
/// whose extension is `skp`, in byte order of the names in each
/// directory. A link to a file is a file; a link to a directory is not
/// descended into. Fails when this directory cannot be listed; a failure
/// below it is an entry of `found`.
fn walk(root: &Path, rel: &Path, found: &mut Vec<Found>) -> std::io::Result<()> {
    // Joining an empty path would add a separator to the name.
    let here = if rel.as_os_str().is_empty() {
        root.to_path_buf()
    } else {
        root.join(rel)
    };
    let mut entries = std::fs::read_dir(&here)?.collect::<std::io::Result<Vec<_>>>()?;
    entries.sort_by(|a, b| {
        a.file_name()
            .as_encoded_bytes()
            .cmp(b.file_name().as_encoded_bytes())
    });
    for entry in entries {
        let below = rel.join(entry.file_name());
        let path = root.join(&below);
        let kind = match entry.file_type() {
            Ok(kind) => kind,
            Err(e) => {
                found.push(Found::Failed(format!(
                    "cannot read {}: {e}",
                    path.display()
                )));
                continue;
            }
        };
        if kind.is_dir() {
            if let Err(e) = walk(root, &below, found) {
                found.push(Found::Failed(format!(
                    "cannot read directory {}: {e}",
                    path.display()
                )));
            }
            continue;
        }
        let is_skp = below
            .extension()
            .is_some_and(|e| e.eq_ignore_ascii_case("skp"));
        if !is_skp {
            continue;
        }
        if !kind.is_symlink() {
            if kind.is_file() {
                found.push(Found::File(below));
            }
            continue;
        }
        match std::fs::metadata(&path) {
            Ok(m) if m.is_file() => found.push(Found::File(below)),
            Ok(_) => {}
            Err(e) => found.push(Found::Failed(format!(
                "cannot read {}: {e}",
                path.display()
            ))),
        }
    }
    Ok(())
}

/// Convert every `.skp` file under the directory `input` to `target`,
/// each to the same relative path under the output directory. No output
/// goes into the input directory or onto an input. A failure is reported
/// and the run goes on; a line of counts ends it. Returns
/// `OK` when nothing failed, else `FAILED`.
fn convert_dir(input: &Path, outdir: Option<&Path>, how: Conversion, io: &mut Io) -> i32 {
    let Conversion {
        target, dry_run, ..
    } = how;
    let how = Conversion {
        make_dirs: true,
        ..how
    };
    let source = match std::fs::canonicalize(input) {
        Ok(s) => s,
        Err(e) => {
            io.error(&format!("cannot read {}: {e}", input.display()));
            return FAILED;
        }
    };
    let outdir = match output_dir(input, &source, target, outdir) {
        Ok(o) => o,
        Err(message) => {
            io.error(&message);
            return FAILED;
        }
    };
    // The whole walk comes first: nothing written is ever walked.
    let mut found = Vec::new();
    if let Err(e) = walk(input, Path::new(""), &mut found) {
        io.error(&format!("cannot read directory {}: {e}", input.display()));
        return FAILED;
    }
    if found.is_empty() {
        io.error(&format!("no .skp files under {}", input.display()));
        return FAILED;
    }
    let inputs = Inputs::new(source, input, &found);
    // The first file of each relative path, ASCII case ignored.
    let mut taken = HashMap::new();
    let (mut converted, mut failed) = (0usize, 0usize);
    for item in found {
        let ok = match item {
            Found::Failed(message) => {
                io.error(&message);
                false
            }
            Found::File(rel) => {
                let file = input.join(&rel);
                match taken.entry(rel.as_os_str().as_encoded_bytes().to_ascii_lowercase()) {
                    Entry::Occupied(first) => {
                        io.error(&format!(
                            "{} is not converted: its output would be that of {}, where letter case is ignored in file names",
                            file.display(),
                            input.join(first.get()).display()
                        ));
                        false
                    }
                    Entry::Vacant(free) => {
                        let output = outdir.join(&rel);
                        free.insert(rel);
                        match inputs.check(&output, input) {
                            Ok(()) => {
                                let out = Some(output.as_path());
                                convert_file(&file, out, how, io) == OK
                            }
                            Err(message) => {
                                io.error(&message);
                                false
                            }
                        }
                    }
                }
            }
        };
        if ok {
            converted += 1;
        } else {
            failed += 1;
        }
    }
    let done = if dry_run {
        "would be converted"
    } else {
        "converted"
    };
    io.note(&format!("{converted} {done}, {failed} failed"));
    if failed == 0 {
        OK
    } else {
        FAILED
    }
}

/// Convert one file: read it, decide where its output goes and check
/// that, then convert and write, or with a dry run convert in memory and
/// report what would be written. `output` is the file (`None`:
/// `<stem>-<target>.skp` beside the input). A dry run creates nothing and
/// skips the check for an existing output; every other check applies.
/// Returns `OK` or `FAILED`.
fn convert_file(input: &Path, output: Option<&Path>, how: Conversion, io: &mut Io) -> i32 {
    let Conversion {
        target,
        force,
        dry_run,
        unchecked,
        make_dirs,
    } = how;
    let Some((_, model)) = read_model(input, io) else {
        return FAILED;
    };
    let from = match (model.container(), model.release()) {
        (skpwright::Container::Unknown, _) => "unknown".to_string(),
        (_, Some(r)) => r.name().to_string(),
        (_, None) => format!("version {}", model.version()),
    };
    let output = match output {
        Some(o) => o.to_path_buf(),
        None => {
            let mut name = input
                .file_stem()
                .unwrap_or(OsStr::new("model"))
                .to_os_string();
            name.push(format!("-{}.skp", target.name()));
            input.with_file_name(name)
        }
    };
    if same_file(input, &output) {
        io.error(&format!(
            "{} is the input; name another output",
            output.display()
        ));
        return FAILED;
    }
    if !dry_run && !may_write(&output, force, io) {
        return FAILED;
    }
    // A dry run creates nothing, so it checks here what a write would find
    // of the output's directory; a write fails on it when it is written.
    // An empty parent is the current directory.
    if dry_run && !make_dirs {
        // A name ending in a separator names no file, so no write can succeed.
        if output
            .as_os_str()
            .to_string_lossy()
            .ends_with(std::path::is_separator)
        {
            io.error(&format!(
                "cannot write {}: the output names no file",
                output.display()
            ));
            return FAILED;
        }
        if let Some(parent) = output.parent().filter(|p| !p.as_os_str().is_empty()) {
            match std::fs::metadata(parent) {
                Ok(m) if m.is_dir() => {}
                Ok(_) => {
                    io.error(&format!(
                        "cannot write {}: {} is not a directory",
                        output.display(),
                        parent.display()
                    ));
                    return FAILED;
                }
                Err(e) => {
                    io.error(&format!("cannot write {}: {e}", output.display()));
                    return FAILED;
                }
            }
        }
    }
    let mut options = skpwright::WriteOptions::new().release(target.0);
    if unchecked {
        options = options.unchecked();
    }
    let converted = model.to_bytes(&options);
    let (bytes, notes) = match converted {
        Ok(done) => (done.bytes, done.notes),
        Err(e) => {
            io.error(&format!("cannot write {}: {e}", output.display()));
            return FAILED;
        }
    };
    if dry_run {
        // The status line first, then the notes it reports.
        io.note(&format!(
            "{} ({from}) would be written as {} ({})",
            input.display(),
            output.display(),
            target.name()
        ));
        for n in &notes {
            io.note(&format!("note: {n}"));
        }
        return OK;
    }
    for n in &notes {
        io.note(&format!("note: {n}"));
    }
    if let Some(parent) = output.parent().filter(|_| make_dirs) {
        if let Err(e) = std::fs::create_dir_all(parent) {
            io.error(&format!(
                "cannot write {}: cannot create {}: {e}",
                output.display(),
                parent.display()
            ));
            return FAILED;
        }
    }
    match write_file(&output, &bytes) {
        Ok(()) => {
            io.note(&format!(
                "{} ({from}) written as {} ({})",
                input.display(),
                output.display(),
                target.name()
            ));
            OK
        }
        Err(e) => {
            io.error(&format!("cannot write {}: {e}", output.display()));
            FAILED
        }
    }
}

fn verify(p: &Parsed, io: &mut Io) -> i32 {
    let input = p.files[0].as_path();
    let Some(data) = read(input, io) else {
        return FAILED;
    };
    if p.has("records") {
        match skpwright::unstable::records(&data) {
            Ok(text) => {
                let _ = write!(io.out, "{text}");
            }
            Err(e) => {
                io.error(&format!("{}: {e}", input.display()));
                return FAILED;
            }
        }
    }
    if let Err(e) = skpwright::verify(&data) {
        io.error(&format!("{}: {e}", input.display()));
        return FAILED;
    }
    if skpwright::detect_container(&data) == skpwright::Container::Archive {
        if let Ok(doc) = skpwright::unstable::ArchiveDocument::open(&data) {
            for n in doc.notes() {
                io.note(&format!("note: {n}"));
            }
            for name in doc.foreign_streams() {
                io.note(&format!(
                    "note: {name} is compressed otherwise than SketchUp compresses it"
                ));
            }
            for name in doc.carried_streams() {
                io.note(&format!(
                    "note: {name} is compressed at a level this encoder does not reproduce; it is carried unchanged"
                ));
            }
        }
    }
    if p.has("undecoded") {
        let mut ledger = skpwright::unstable::undecoded::Ledger::default();
        let name = input.file_name().unwrap_or_default().to_string_lossy();
        if let Err(e) = ledger.add(&name, &data) {
            io.error(&format!("{}: {e}", input.display()));
            return FAILED;
        }
        let _ = write!(io.out, "{}", ledger.table());
    }
    io.note(&format!(
        "{}: every record reads and reproduces",
        input.display()
    ));
    OK
}

/// One line per finding, then their count.
fn validate(p: &Parsed, io: &mut Io) -> i32 {
    let Some((_, model)) = read_model(&p.files[0], io) else {
        return FAILED;
    };
    let findings = model.validate();
    for f in &findings {
        let _ = writeln!(
            io.out,
            "{:?}\t{:?}\tstream={:?}\tarchive={:?}\t{}",
            f.kind, f.subject, f.in_stream, f.in_archive, f.message
        );
    }
    let _ = writeln!(io.out, "{} findings", findings.len());
    verdict(&p.files[0], &findings, io)
}

/// The status of `validate` for `findings` of `file`. A check that stopped
/// at its work limit fails the command and is named on stderr: the rest of
/// the model is unknown, so it is not called invalid, unless real findings
/// are there as well.
fn verdict(file: &Path, findings: &[skpwright::Finding], io: &mut Io) -> i32 {
    let found = findings.iter().any(|f| {
        [f.in_stream, f.in_archive]
            .iter()
            .any(|e| matches!(e, skpwright::Effect::Altered | skpwright::Effect::Refused))
    });
    let stopped = findings
        .iter()
        .find(|f| f.kind == skpwright::FindingKind::Unchecked);
    if let Some(stopped) = stopped {
        io.error(&format!(
            "{}: {}; the model is not fully checked",
            file.display(),
            stopped.message
        ));
    }
    status(found, stopped.is_some())
}

/// The status of a model with real findings (`found`) and a check that
/// stopped at its work limit (`stopped`).
fn status(found: bool, stopped: bool) -> i32 {
    if found {
        FOUND
    } else if stopped {
        FAILED
    } else {
        OK
    }
}

/// The bytes `copy` writes for `data`, and what there is to say of them.
fn copied(data: &[u8], repack: bool) -> Result<(Vec<u8>, Vec<skpwright::Note>), String> {
    let failed = |e: skpwright::Error| e.to_string();
    if repack {
        let notes = match skpwright::detect_container(data) {
            skpwright::Container::Archive => {
                let doc = skpwright::unstable::ArchiveDocument::open(data).map_err(failed)?;
                doc.notes().to_vec()
            }
            _ => Vec::new(),
        };
        return Ok((skpwright::repack(data).map_err(failed)?, notes));
    }
    match skpwright::detect_container(data) {
        skpwright::Container::Archive => {
            let doc = skpwright::unstable::ArchiveDocument::open(data).map_err(failed)?;
            Ok((doc.write().map_err(failed)?, doc.notes().to_vec()))
        }
        // A stream-container file is one stream: the document of it is its
        // bytes.
        skpwright::Container::Stream => Ok((data.to_vec(), Vec::new())),
        _ => Err("not a SketchUp .skp file".into()),
    }
}

fn copy(p: &Parsed, io: &mut Io) -> i32 {
    let (input, output) = (p.files[0].as_path(), p.files[1].as_path());
    let Some(data) = read(input, io) else {
        return FAILED;
    };
    let (bytes, notes) = match copied(&data, p.has("repack")) {
        Ok(done) => done,
        Err(e) => {
            io.error(&format!("{}: {e}", input.display()));
            return FAILED;
        }
    };
    if same_file(input, output) {
        io.error(&format!(
            "{} is the input; name another output",
            output.display()
        ));
        return FAILED;
    }
    if !may_write(output, p.has("force"), io) {
        return FAILED;
    }
    for n in notes {
        io.note(&format!("note: {n}"));
    }
    match write_file(output, &bytes) {
        Ok(()) => OK,
        Err(e) => {
            io.error(&format!("cannot write {}: {e}", output.display()));
            FAILED
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn verdict_and_stderr(findings: &[skpwright::Finding]) -> (i32, String) {
        let (mut out, mut err) = (Vec::new(), Vec::new());
        let code = {
            let mut io = Io {
                out: &mut out,
                err: &mut err,
                quiet: false,
            };
            verdict(Path::new("box.skp"), findings, &mut io)
        };
        (code, String::from_utf8(err).unwrap())
    }

    #[test]
    fn a_check_stopped_at_its_limit_fails_and_is_named_not_called_invalid() {
        let l = 39.37;
        let mut m = skpwright::Model::new();
        m.add_face(
            skpwright::Entities::Root,
            &[[0.0, 0.0, 0.0], [l, 0.0, 0.0], [l, l, 0.0], [0.0, l, 0.0]],
            &[],
        )
        .unwrap();
        m.set_limits(&skpwright::ReadOptions::new().work(0));
        let findings = m.validate();
        assert!(
            findings
                .iter()
                .any(|f| f.kind == skpwright::FindingKind::Unchecked),
            "{findings:?}"
        );
        let real: Vec<_> = findings
            .iter()
            .filter(|f| f.kind != skpwright::FindingKind::Unchecked)
            .collect();
        assert!(real.is_empty(), "{real:?}");
        let (code, err) = verdict_and_stderr(&findings);
        assert_eq!(code, FAILED);
        assert_ne!(code, FOUND);
        assert!(
            err.contains("validation stopped at the work limit of 0 units"),
            "{err}"
        );
        assert!(err.contains("box.skp"), "{err}");
    }

    #[test]
    fn a_stopped_check_beside_real_findings_is_invalid() {
        assert_eq!(status(true, true), FOUND);
        assert_eq!(status(true, false), FOUND);
        assert_eq!(status(false, true), FAILED);
        assert_eq!(status(false, false), OK);
    }

    #[test]
    fn a_mistyped_command_suggests_the_real_one() {
        assert!(unknown_command("convrt").contains(r#"Did you mean "convert""#));
        assert!(unknown_command("modle").contains(r#"Did you mean "model""#));
        assert!(unknown_command("verfy").contains(r#"Did you mean "verify""#));
        let far = unknown_command("frobnicate");
        assert!(far.contains("frobnicate") && !far.contains("Did you mean"));
        // A word too short to be near anything in particular.
        for short in ["", "x", "js", "di"] {
            assert!(
                !unknown_command(short).contains("Did you mean"),
                "{short:?}"
            );
        }
        assert!(unknown_command("idd").contains(r#"Did you mean "id""#));
    }

    /// An argument that is not text is a file name, kept byte for byte,
    /// whatever the file system of the machine accepts.
    #[cfg(unix)]
    #[test]
    fn a_file_name_that_is_not_text_is_kept() {
        use std::os::unix::ffi::OsStrExt;
        let name = OsStr::from_bytes(b"caf\xe9.skp");
        let command = COMMANDS.iter().find(|c| c.name == "convert").unwrap();
        let args = [OsString::from("--to"), "2017".into(), name.to_os_string()];
        let Ok(parsed) = parse(command, &args) else {
            panic!("the arguments are refused");
        };
        assert_eq!(parsed.files, [PathBuf::from(name)]);
        assert_eq!(parsed.files[0].as_os_str().as_bytes(), b"caf\xe9.skp");
    }

    #[test]
    fn edit_distance_counts_single_character_edits() {
        assert_eq!(edit_distance("copy", "copy"), 0);
        assert_eq!(edit_distance("cop", "copy"), 1);
        assert_eq!(edit_distance("", "id"), 2);
    }

    /// The top-level page answers what this is, how to start and where
    /// to look next, and lists every command.
    #[test]
    fn the_top_page_lists_every_command() {
        let page = help::top();
        assert!(
            page.starts_with("skpwright "),
            "leads with name and version"
        );
        for section in [
            "USAGE",
            "COMMANDS",
            "EXAMPLES",
            "GLOBAL OPTIONS",
            "EXIT STATUS",
            "LEARN MORE",
        ] {
            assert!(page.contains(section), "top-level help needs {section}");
        }
        for c in COMMANDS {
            assert!(
                page.lines().any(|l| l.trim_start().starts_with(c.name)),
                "{} is not listed",
                c.name
            );
        }
        assert!(page.contains("skpwright <command> --help"));
    }

    /// A command's page shows the command being used and documents every
    /// option it takes.
    #[test]
    fn every_command_has_its_own_page() {
        for c in COMMANDS {
            let page = c.page;
            assert!(
                page.starts_with(&format!("skpwright {} ", c.name)),
                "{}",
                c.name
            );
            assert!(page.contains("USAGE"), "{}", c.name);
            assert!(page.contains("EXAMPLE"), "{}", c.name);
            assert!(page.contains("OPTIONS"), "{}", c.name);
            assert!(page.contains("-h, --help"), "{}", c.name);
            for (long, short, _) in c.options {
                assert!(page.contains(&format!("--{long}")), "{} --{long}", c.name);
                if let Some(s) = short {
                    assert!(page.contains(&format!("-{s}, ")), "{} -{s}", c.name);
                }
            }
        }
    }
}

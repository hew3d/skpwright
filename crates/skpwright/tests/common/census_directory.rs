//! The census over a directory of files (design D16): how a child run of the
//! census example is classed, the exceptions file, what fails, and how the
//! child is started. Included by `#[path]` from the census tests and the
//! census example.
#![allow(dead_code)]

use std::collections::BTreeMap;
use std::ffi::OsString;
use std::io::Read;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::time::{Duration, Instant};

/// What a file came to.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum Outcome {
    /// Compared, with no loss.
    Clean,
    /// Compared with a loss, or the run failed in another way.
    Loss,
    /// Read in part, and no loss outside what the reason of its line
    /// covers.
    InPart,
    /// Compared, and different exactly where `census_differences.txt` names
    /// it for the file.
    Named,
    /// Read whole, and the writer has no release to write it at or refuses
    /// it.
    NotWritten,
    /// Not a SketchUp file.
    NotSketchUp,
    /// The reader refused it with a typed error.
    Refused,
    /// Past the memory or time limit.
    OverLimit,
}

impl Outcome {
    pub const ALL: [Outcome; 8] = [
        Outcome::Clean,
        Outcome::Loss,
        Outcome::InPart,
        Outcome::Named,
        Outcome::NotWritten,
        Outcome::NotSketchUp,
        Outcome::Refused,
        Outcome::OverLimit,
    ];

    pub fn name(self) -> &'static str {
        match self {
            Outcome::Clean => "compared with no loss",
            Outcome::Loss => "loss",
            Outcome::InPart => "read in part",
            Outcome::Named => "compared, with named differences",
            Outcome::NotWritten => "read whole, not written",
            Outcome::NotSketchUp => "not SketchUp",
            Outcome::Refused => "refused",
            Outcome::OverLimit => "over the limit",
        }
    }
}

/// One line of the exceptions file.
pub struct Exception {
    pub outcome: Outcome,
    pub reason: String,
}

/// The exceptions file: `<64 hex digits> <outcome> <reason>` per line, `#`
/// lines and blank lines skipped. The outcome is `in-part`, `named`,
/// `not-written`, `over-limit` or `refused`. A line without all three, with
/// another outcome or with another first word is an error, as is a hash given
/// twice.
pub fn parse_exceptions(text: &str) -> Result<BTreeMap<String, Exception>, String> {
    let mut out = BTreeMap::new();
    for (n, line) in text.lines().enumerate() {
        let line = line.trim();
        if line.is_empty() || line.starts_with('#') {
            continue;
        }
        let bad = || {
            format!(
                "exceptions line {}: not `<sha256>  <outcome>  <reason>`: {line}",
                n + 1
            )
        };
        let (hash, rest) = line.split_once(char::is_whitespace).ok_or_else(bad)?;
        let (outcome, reason) = rest
            .trim_start()
            .split_once(char::is_whitespace)
            .ok_or_else(bad)?;
        let outcome = match outcome {
            "in-part" => Outcome::InPart,
            "named" => Outcome::Named,
            "not-written" => Outcome::NotWritten,
            "over-limit" => Outcome::OverLimit,
            "refused" => Outcome::Refused,
            _ => return Err(bad()),
        };
        let reason = reason.trim().to_string();
        let hex = hash.len() == 64 && hash.bytes().all(|b| b.is_ascii_hexdigit());
        if !hex || reason.is_empty() {
            return Err(bad());
        }
        let listed = Exception { outcome, reason };
        if out.insert(hash.to_ascii_lowercase(), listed).is_some() {
            return Err(format!("exceptions line {}: given twice: {line}", n + 1));
        }
    }
    Ok(out)
}

/// The outcome of one child run of the census example: its exit code
/// (`None` when a kill ended it) and what it printed.
pub fn classify(code: Option<i32>, stdout: &str) -> Outcome {
    // 124 is `timeout`, 137 a kill, as the memory limit's.
    if matches!(code, None | Some(124 | 137)) {
        return Outcome::OverLimit;
    }
    if code != Some(0) {
        return Outcome::Loss;
    }
    let losses = stdout.lines().find_map(|l| {
        let l = l.strip_prefix("# ")?.strip_suffix(" losses")?;
        let (compared, rest) = l.split_once(" compared, ")?;
        let (_, losses) = rest.split_once(" skipped, ")?;
        (compared != "0").then(|| losses.parse::<u64>().ok())?
    });
    // A file read in part is compared too: a loss comes first.
    if losses.is_some_and(|n| n > 0) {
        return Outcome::Loss;
    }
    let why = stdout.lines().find_map(|l| {
        let rest = l.strip_prefix("# skipped\t")?;
        rest.split_once('\t').map(|x| x.1)
    });
    if let Some(why) = why {
        return match why {
            "read in part" => Outcome::InPart,
            "named differences" => Outcome::Named,
            "not SketchUp" => Outcome::NotSketchUp,
            w if w.starts_with("refused: ") => Outcome::Refused,
            w if w.starts_with("not written: ") => Outcome::NotWritten,
            _ => Outcome::Loss,
        };
    }
    match losses {
        Some(0) => Outcome::Clean,
        _ => Outcome::Loss,
    }
}

/// One message per failing file, each holding its hash. `results` is
/// (SHA-256, outcome) per file.
pub fn failures(
    results: &[(String, Outcome)],
    exceptions: &BTreeMap<String, Exception>,
) -> Vec<String> {
    results
        .iter()
        .filter_map(|(hash, o)| match exceptions.get(hash) {
            None => matches!(
                o,
                Outcome::Loss
                    | Outcome::InPart
                    | Outcome::Named
                    | Outcome::NotWritten
                    | Outcome::Refused
                    | Outcome::OverLimit
            )
            .then(|| format!("{hash}: {}", o.name())),
            // A loss is never an outcome a line can excuse.
            Some(e) => (*o != e.outcome || *o == Outcome::Loss).then(|| {
                format!(
                    "{hash}: listed as {} ({}) but now: {}",
                    e.outcome.name(),
                    e.reason,
                    o.name()
                )
            }),
        })
        .collect()
}

/// The files of each outcome, every outcome a key, 0 included.
pub fn totals(results: &[(String, Outcome)]) -> BTreeMap<Outcome, usize> {
    let mut out: BTreeMap<Outcome, usize> = Outcome::ALL.iter().map(|&o| (o, 0)).collect();
    for (_, o) in results {
        *out.entry(*o).or_default() += 1;
    }
    out
}

/// The census example: `named` (`SKPWRIGHT_CENSUS_BIN`) if given, else
/// `target/release/examples/census` under `workspace`. An error that says so
/// when the file is not there.
pub fn census_bin(named: Option<&Path>, workspace: &Path) -> Result<PathBuf, String> {
    let bin = named.map_or_else(
        || workspace.join("target/release/examples/census"),
        Path::to_path_buf,
    );
    if bin.is_file() {
        Ok(bin)
    } else {
        Err(format!(
            "no census binary at {}: build it with `cargo build --release -p skpwright \
             --features unstable --example census`, or name one in SKPWRIGHT_CENSUS_BIN",
            bin.display()
        ))
    }
}

/// The child's command line. With `systemd` the memory and the time are
/// limited; without, no memory limit applies and the caller limits the time.
pub fn command_line(
    bin: &Path,
    file: &Path,
    memory: &str,
    seconds: u64,
    systemd: bool,
) -> Vec<OsString> {
    let mut out: Vec<OsString> = Vec::new();
    if systemd {
        out.extend(["systemd-run", "--user", "--scope", "-q", "-p"].map(OsString::from));
        out.push(format!("MemoryMax={memory}").into());
        out.push("timeout".into());
        out.push(seconds.to_string().into());
    }
    out.push(bin.into());
    out.push("--summary".into());
    out.push(file.into());
    out
}

/// Every `.skp` under `root`, sorted. A directory or an entry that cannot be
/// read, the root included, is an error.
pub fn skp_files(root: &Path) -> Result<Vec<PathBuf>, String> {
    let mut out = Vec::new();
    let mut stack = vec![root.to_path_buf()];
    while let Some(d) = stack.pop() {
        let bad = |e: std::io::Error| format!("{}: {e}", d.display());
        for e in std::fs::read_dir(&d).map_err(bad)? {
            let p = e.map_err(bad)?.path();
            let meta = std::fs::metadata(&p).map_err(|e| format!("{}: {e}", p.display()))?;
            if meta.is_dir() {
                stack.push(p);
            } else if p.extension().is_some_and(|x| x.eq_ignore_ascii_case("skp")) {
                out.push(p);
            }
        }
    }
    out.sort();
    Ok(out)
}

/// The exit code of `status`, and for a signal other than a kill, as a crash
/// raises, the code a shell gives it: only a kill stands for a limit.
fn exit_code(status: std::process::ExitStatus) -> Option<i32> {
    #[cfg(unix)]
    {
        use std::os::unix::process::ExitStatusExt;
        const KILL: i32 = 9;
        if let Some(signal) = status.signal().filter(|&s| s != KILL) {
            return Some(128 + signal);
        }
    }
    status.code()
}

/// Run one child and give its exit code (`None` when a kill ended it) and
/// output, killed after about `seconds`. The child gets a new directory of
/// its own under `scratch_root` as `SKPWRIGHT_CENSUS_SCRATCH`, removed
/// however the child ends.
pub fn run_child(line: &[OsString], scratch_root: &Path, seconds: u64) -> (Option<i32>, String) {
    static NEXT: AtomicUsize = AtomicUsize::new(0);
    let n = NEXT.fetch_add(1, Ordering::Relaxed);
    let scratch = scratch_root.join(format!("skp-child-{}-{n}", std::process::id()));
    std::fs::create_dir_all(&scratch)
        .unwrap_or_else(|e| panic!("census scratch {}: {e}", scratch.display()));
    let mut child = Command::new(&line[0])
        .args(&line[1..])
        .env("SKPWRIGHT_CENSUS_SCRATCH", &scratch)
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()
        .expect("start the census");
    let mut out = child.stdout.take().expect("piped");
    let reader = std::thread::spawn(move || {
        let mut s = Vec::new();
        let _ = out.read_to_end(&mut s);
        String::from_utf8_lossy(&s).into_owned()
    });
    // A grace past the limit `timeout` applies where it is used.
    let deadline = Instant::now() + Duration::from_secs(seconds + 10);
    let status = loop {
        if let Some(s) = child.try_wait().expect("wait for the census") {
            break Some(s);
        }
        if Instant::now() > deadline {
            let _ = child.kill();
            let _ = child.wait();
            break None;
        }
        std::thread::sleep(Duration::from_millis(50));
    };
    let out = reader.join().expect("output");
    let _ = std::fs::remove_dir_all(&scratch);
    (status.and_then(exit_code), out)
}

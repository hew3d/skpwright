//! The help pages. Each follows bettercli.org's help-page guidance: what
//! this is, how to start, what it takes, and where to go next.

/// The top-level page.
pub(crate) fn top() -> String {
    format!(
        "skpwright {} — read, convert and write SketchUp .skp files.\n{TOP}",
        env!("CARGO_PKG_VERSION")
    )
}

const TOP: &str = r#"
Reads and writes SketchUp .skp files: releases 3 to 8 and 2013 to 2020
(the stream container) and 2021 to 2027 (the 2026 container, which SketchUp
2026 and 2027 save; see the support matrix in the README for the evidence
per release). Clean-room: no SketchUp code or SDK is involved.

USAGE
    skpwright [global options] <command> [options] <file>...

    Global options come before the command, a command's own options
    after it, and the files last.

COMMANDS
    convert    Write a file as a release: the latest (2027) unless --to names another
    model      Summarize what a file holds
    id         Identify a file from its header alone
    json       Print the whole model as JSON
    build      Write a .skp file from a JSON document
    mesh       Print the meshes and the composed scene as JSON
    verify     Check a file record by record
    validate   List what SketchUp refuses or changes in a model
    copy       Rewrite a file, byte for byte

EXAMPLES
    # A model from the 3D Warehouse, for SketchUp Make 2017.
    # Writes chair-2017.skp next to it.
    skpwright convert --to 2017 chair.skp

    # A model as SketchUp 2026 saves it.
    skpwright convert --to 2026 house.skp house-2026.skp

    # A model as SketchUp 2023 saves it.
    skpwright convert --to 2023 house.skp house-2023.skp

    # What is in this file?
    skpwright model house.skp

    # Geometry for another program.
    skpwright mesh house.skp > house.json

GLOBAL OPTIONS
    -q, --quiet       Print errors only: no notes, no status lines
    -h, --help        Print this page
    -V, --version     Print the version

EXIT STATUS
    0    The command ran
    1    A file could not be read, converted, verified or written
    2    The command line was not understood
    3    validate found something SketchUp refuses or changes

LEARN MORE
    skpwright <command> --help  what each command takes, and an example
    docs/SDK.md                 the library, the C ABI and this tool
    docs/SKP_FORMAT.md          the format itself
"#;

pub(crate) const CONVERT: &str = r#"skpwright convert — write a file for another release.

USAGE
    skpwright convert [options] <in.skp> [<out.skp>]
    skpwright convert [options] <dir> [<outdir>]

Every file is written as release 2027, the latest, unless --to names
another release: 3, 4, 5, 6, 7, 8, or a year from 2013 to 2027. No other
name is accepted. For a file that SketchUp 2017 must open, name 2017.

A year from 2021 to 2027 writes that year's row of the 2026 container, the
file SketchUp of that year saves, 2026 included. What the row does not
hold is left out, and listed on stderr. A release this tool does not write
is refused, naming those it does.

Without <out.skp> the result goes next to the input, as <name>-2027.skp,
<name>-2017.skp, <name>-5.skp or <name>-2023.skp. The
input is never changed.

What the written file could not take from the model is listed on stderr,
one note per item: persistent ids that a release before 2017 does not
store, a feature that the chosen release does not hold, an annotation
anchored to something the model does not hold, a watermark without its
image.

The model is checked before it is written, as `skpwright validate` checks
it. A file holding something that the SketchUp of the release does not
open fails and nothing is written; what that SketchUp changes on opening
is noted, one note per kind. --unchecked writes without the check.

With --dry-run the file is converted in memory: the line that names the
output is printed first, then the notes, and nothing is written. A dry
run does not look for an existing output and does not test whether the
output can be written.

A directory in place of <in.skp> converts every file under it, at any
depth, whose name ends in .skp in any letter case. Every file gets the same release. Each
output keeps its name and relative path under <outdir>; without
<outdir> that is <dir>-<release> beside <dir>. <outdir> must lie outside
<dir> and, if it exists, be a directory. A directory reached through a
link is not entered; a link to a file is converted.

A file that fails is reported and the rest are still converted. A file
fails when its output would land inside <dir> or on another input, or
when its path differs from an earlier file's only in letter case. A .skp
link that leads nowhere and a subdirectory that cannot be listed each
count as a failed file. The last line counts the files converted and
failed, and the exit status is 1 if any failed.

EXAMPLES
    skpwright convert chair.skp
    skpwright convert --to 2017 chair.skp chair-for-make.skp
    skpwright convert --to 2016 chair.skp chair-2016.skp
    skpwright convert --to 2023 chair.skp chair-2023.skp
    skpwright convert --to 5 chair.skp chair-5.skp
    skpwright convert --to 8 --dry-run house.skp
    skpwright --quiet convert --force house.skp house-2026.skp
    skpwright convert models                      # writes models-2027/
    skpwright convert --to 2017 models converted  # writes converted/

OPTIONS
    --to <release>      The release to write: 3 to 8 or a year 2013
                        to 2027. Default: 2027.
    -f, --force         Replace <out.skp> if it exists.
    -n, --dry-run       Convert in memory and print the name of the
                        output, then the notes; write nothing.
    --unchecked         Write without checking the model for what
                        SketchUp refuses or changes.
    -h, --help          Print this page
"#;

pub(crate) const MODEL: &str = r#"skpwright model — summarize what a file holds.

USAGE
    skpwright model <file.skp>

Prints the version, the definitions and where they are placed, the
geometry of every entity list, materials, layers, camera, display and
shadow settings, styles, scenes and annotations. Anything the reader had
to work around is listed first.

EXAMPLE
    skpwright model house.skp

OPTIONS
    -h, --help          Print this page
"#;

pub(crate) const ID: &str = r#"skpwright id — identify a file from its header alone.

USAGE
    skpwright id <file.skp>

Prints the version the file was saved by, the model's identifier when
the header carries one, and the container. For a file of the 2026
container it prints the container and the release year its label names; for
a stream-container file it prints the release and whether this tool reads
and writes it. Works on any .skp file,
including the releases this tool cannot read further.

EXAMPLE
    skpwright id unknown.skp

OPTIONS
    -h, --help          Print this page
"#;

pub(crate) const JSON: &str = r#"skpwright json — print the whole model as JSON.

USAGE
    skpwright json [--no-binary] [--no-carried] <file.skp>

One JSON object on stdout holding the whole model: values in inches at
full precision, under a schema number. `skpwright build` writes a .skp
file from it. docs/SDK.md describes the keys.

Images and thumbnails are inside the document as base64 text. The
"carried" section holds values of the file that no key shows, so that
they survive the way back.

EXAMPLES
    skpwright json house.skp > house.json
    skpwright json --no-binary --no-carried house.skp | less

OPTIONS
    --no-binary         Give each image and other byte value as its length
                        alone. `skpwright build` refuses such a document.
    --no-carried        Leave out the carried section.
    -h, --help          Print this page
"#;

pub(crate) const BUILD: &str = r#"skpwright build — write a .skp file from a JSON document.

USAGE
    skpwright build [options] <in.json> <out.skp>

Reads a document as `skpwright json` prints it, edited or written by hand,
and writes the model it holds. The file is written as release 2027, the
latest, unless --to names another release, as `convert` takes it.

A document that does not load fails with the place in it, such as
/materials/0/color, and nothing is written. Notes on stderr list what the
load ignored and what the written file could not take from the model. The
model is checked before it is written, as `skpwright validate` checks it.

EXAMPLE
    skpwright json house.skp > house.json
    skpwright build --to 2017 house.json house-edited.skp

OPTIONS
    --to <release>      The release to write: 3 to 8 or a year 2013
                        to 2027. Default: 2027.
    -f, --force         Replace <out.skp> if it exists.
    -h, --help          Print this page
"#;

pub(crate) const MESH: &str = r#"skpwright mesh — print the meshes and the composed scene as JSON.

USAGE
    skpwright mesh <file.skp>

One JSON object on stdout: per entity list the vertices in meters, the
edges and the faces as ordered rings, then the scene's leaves, each with
the list it places, its world matrix and the material it inherits.

EXAMPLE
    skpwright mesh house.skp > house-mesh.json

OPTIONS
    -h, --help          Print this page
"#;

pub(crate) const VERIFY: &str = r#"skpwright verify — check a file record by record.

USAGE
    skpwright verify [--records] [--undecoded] <file.skp>

Reads everything the file holds, writes it back, and compares the result
with the file. A file that passes is understood completely.

A 2026 file is checked as its archive and as the record tree of its
model. A file of the stream container (releases 3 to 8 and 2013 to
2020) is checked as its records, from the header to the last byte,
written back through a store map assigned anew; one that holds a
structure this tool does not decode is named and exits 1, and so is a
file whose version is no release of either container.

EXAMPLES
    skpwright verify house.skp
    skpwright verify --records box.skp | less

OPTIONS
    --records           Print every record of the file, in stream order
    --undecoded         Print a table of the values the file holds that are
                        carried or dropped without being understood
    -h, --help          Print this page
"#;

pub(crate) const VALIDATE: &str = r#"skpwright validate — list what SketchUp refuses or changes in a model.

USAGE
    skpwright validate <file.skp>

Prints one line per finding, its fields separated by tabs: the kind, what
holds it, the effect in a file of the stream container, the effect in one
of the 2026 container, and a sentence with the measure. A last line
counts the findings. An effect is Kept, Altered, Refused or NotObserved;
a finding that is Kept is unusual and SketchUp keeps it.

The exit status is 3 when a finding is Altered or Refused in either
container, 0 when none is, and 1 when the file cannot be read.

EXAMPLE
    skpwright validate house.skp

OPTIONS
    -h, --help          Print this page
"#;

pub(crate) const COPY: &str = r#"skpwright copy — rewrite a file, byte for byte.

USAGE
    skpwright copy [--repack] [--force] <in.skp> <out.skp>

Writes the file back as the document it is. The output is the input,
byte for byte. A 2026 file is opened as its archive, every entry read
and checked; a stream-container file is one stream and is written as it
stands, so it is --repack or `skpwright verify` that checks one. Of a
file that is two whole 2026 files back to back, the output is the last.

With --repack the file is written anew from its content: every archive
entry of a 2026 file is encoded again, and a stream-container file is
written from its records. That gives the same bytes on a file SketchUp saved: a check
of the writer.

EXAMPLE
    skpwright copy --repack house.skp house-copy.skp

OPTIONS
    --repack            Write the file anew from its content
    -f, --force         Replace <out.skp> if it exists.
    -h, --help          Print this page
"#;

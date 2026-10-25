//! The help pages. Each follows bettercli.org's help-page guidance: what
//! this is, how to start, what it takes, and where to go next.

/// The top-level page.
pub(crate) fn top() -> String {
    format!(
        "openskp {} — read, convert and write SketchUp .skp files.\n{TOP}",
        env!("CARGO_PKG_VERSION")
    )
}

const TOP: &str = r#"
Reads and writes current SketchUp 2026 .skp files as well as legacy
SketchUp 2017 .skp files. Clean-room: no SketchUp code or SDK is involved.

USAGE
    openskp [global options] <command> [options] <file>...

    Global options come before the command, a command's own options
    after it, and the files last.

COMMANDS
    convert    Write a file in the other format: 2026 as 2017, 2017 as 2026
    model      Summarise what a file holds
    id         Identify a file from its header alone
    json       Print the whole model as JSON
    mesh       Print the meshes and the composed scene as JSON
    verify     Check a file record by record
    copy       Rewrite a file, byte for byte

EXAMPLES
    # A model from the 3D Warehouse, for SketchUp Make 2017.
    # Writes chair-2017.skp next to it.
    openskp convert chair.skp

    # An old model, for a current SketchUp.
    openskp convert --to 2026 house.skp house-2026.skp

    # What is in this file?
    openskp model house.skp

    # Geometry for another program.
    openskp mesh house.skp > house.json

GLOBAL OPTIONS
    -q, --quiet       Print errors only: no notes, no status lines
    -h, --help        Print this page
    -V, --version     Print the version

EXIT STATUS
    0    The command ran
    1    A file could not be read, converted, verified or written
    2    The command line was not understood

LEARN MORE
    openskp <command> --help    what each command takes, and an example
    docs/SDK.md                 the library, the C ABI and this tool
    docs/SKP_FORMAT.md          the format itself
"#;

pub(crate) const CONVERT: &str = r#"openskp convert — write a file in the other format.

USAGE
    openskp convert [--to <2017|2026>] [--force] <in.skp> [<out.skp>]

A 2026 file is written as a 2017 file, which SketchUp 2017 and every
later release open. A 2017 file is written as a 2026 file. --to names
the format instead of taking the other one.

Without <out.skp> the result goes next to the input, as <name>-2017.skp
or <name>-2026.skp. The input is never changed.

What the written file could not take from the model is listed on stderr,
one note per item: an annotation anchored to something the model does
not hold, a watermark without its image.

EXAMPLES
    openskp convert chair.skp
    openskp convert --to 2017 chair.skp chair-for-make.skp
    openskp --quiet convert --force house.skp house-2026.skp

OPTIONS
    --to <2017|2026>    The format to write. Default: the one the input
                        is not in.
    -f, --force         Replace <out.skp> if it exists.
    -h, --help          Print this page
"#;

pub(crate) const MODEL: &str = r#"openskp model — summarise what a file holds.

USAGE
    openskp model <file.skp>

Prints the version, the definitions and where they are placed, the
geometry of every entity list, materials, layers, camera, display and
shadow settings, styles, scenes and annotations. Anything the reader had
to work around is listed first.

EXAMPLE
    openskp model house.skp

OPTIONS
    -h, --help          Print this page
"#;

pub(crate) const ID: &str = r#"openskp id — identify a file from its header alone.

USAGE
    openskp id <file.skp>

Prints the version the file was saved by, the model's identifier when
the header carries one, and the container. Works on any .skp file,
including the releases this tool cannot read further.

EXAMPLE
    openskp id unknown.skp

OPTIONS
    -h, --help          Print this page
"#;

pub(crate) const JSON: &str = r#"openskp json — print the whole model as JSON.

USAGE
    openskp json <file.skp>

One JSON object on stdout: definitions, instances, geometry runs,
materials, layers, scenes, settings and diagnostics. docs/SDK.md lists
the keys.

EXAMPLE
    openskp json house.skp > house.json

OPTIONS
    -h, --help          Print this page
"#;

pub(crate) const MESH: &str = r#"openskp mesh — print the meshes and the composed scene as JSON.

USAGE
    openskp mesh <file.skp>

One JSON object on stdout: per entity list the vertices in metres, the
edges and the faces as ordered rings, then the scene's leaves, each with
the list it places, its world matrix and the material it inherits.

EXAMPLE
    openskp mesh house.skp > house-mesh.json

OPTIONS
    -h, --help          Print this page
"#;

pub(crate) const VERIFY: &str = r#"openskp verify — check a file record by record.

USAGE
    openskp verify [--records] <file.skp>

Reads everything the file holds, writes it back, and compares the result
with the file. A file that passes is understood completely.

A 2026 file is checked as its archive and as the record tree of its
model. A 2017 file is checked as its records, from the header to the
last byte, written back through a store map assigned anew; one that
holds a structure this tool does not decode is named and exits 1, and
so is a file of another release in the same container (3 to 8, 2013 to
2016, 2018 to 2020), whose records are not decoded.

EXAMPLES
    openskp verify house.skp
    openskp verify --records box.skp | less

OPTIONS
    --records           Print every record of the file, in stream order
    -h, --help          Print this page
"#;

pub(crate) const COPY: &str = r#"openskp copy — rewrite a file, byte for byte.

USAGE
    openskp copy [--repack] [--force] <in.skp> <out.skp>

Writes the file back as the document it is. The output is the input,
byte for byte. A 2026 file is opened as its archive, every entry read
and checked; a 2017 file is one stream and is written as it stands, so
it is --repack or `openskp verify` that checks one.

With --repack the file is written anew from its content: every archive
entry of a 2026 file is encoded again, and a 2017 file is written from
its records. That gives the same bytes on a file SketchUp saved: a check
of the writer.

EXAMPLE
    openskp copy --repack house.skp house-copy.skp

OPTIONS
    --repack            Write the file anew from its content
    -f, --force         Replace <out.skp> if it exists.
    -h, --help          Print this page
"#;

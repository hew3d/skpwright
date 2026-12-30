# Probes

Evidence for what SketchUp does with a model that holds invalid
content. A probe is a plain square or box with one condition added.
Each was opened in SketchUp Make 2017 or the SketchUp web app and saved
again with nothing edited. `docs/SKP_FORMAT.md` §17 states the findings;
`Model::validate` reports them for a model.

This directory is outside `corpus/` on purpose: no test or tool that
walks the corpus reads a broken file.

## What is here

| file | content |
|---|---|
| `manifest.json` | one entry per probe file: what it holds, its SHA-256, and what each SketchUp did with it |
| `<probe>-make2017.skp` | SketchUp Make 2017's save of `<probe>-2017.skp`, kept when the save shows a change |
| `<probe>-web.skp` | the web app's download of `<probe>-latest.skp`, kept when the download shows a change or the specification cites it |

The probe files themselves are not committed. The generator writes them,
apart from the recorded uploads below, with a fixed save time and seed, so
the same bytes come out each time:

```sh
cargo run --release -p skpwright --features unstable --example probes -- write <dir>
```

It writes each probe as release 2017 (`<probe>-2017.skp`, for Make
2017) and as the latest release (`<probe>-latest.skp`, for the web
app), and a `manifest.json` in `<dir>`. Observations already recorded
in a manifest there are kept, as are the rows the generator does not make;
a new probe's observations are empty. The generator
writes unchecked, since a checked write refuses or annotates what the
probes hold on purpose.

To test whether a save still holds a probe's condition:

```sh
cargo run --release -p skpwright --features unstable --example probes -- check probes/manifest.json <probe> <save.skp>
```

It prints the save's counts and `present` or `absent`. A save that
cannot be read prints `unreadable` and exits 1.

## The manifest

Each entry of `probes` has:

| field | meaning |
|---|---|
| `name` | the probe file's name without `.skp` |
| `kind` | the `FindingKind` the probe is for, `Control`, or `NoFinding` for a change `Model::validate` does not report |
| `release` | `2017` or `latest` |
| `made` | `public API`, `raw` when the stable API cannot build the condition, `examples/acceptance.rs` for a file of that example, or `recorded upload` for a file written once and not by the generator; `write` keeps the rows of the last two |
| `written` | false when the writer cannot produce the condition; `reason` says why |
| `sha256`, `bytes`, `counts` | the probe file as the generator wrote it |
| `detail_as_written` | the condition as read back from the probe file |
| `observations.make2017`, `observations.web` | `run`, `opened`, `dialogs` (word for word), `effect`, `differences`, and SketchUp's save by `save_sha256` and, when committed, `save_file` |
| `earlier_file` | on a withdrawn probe: the file that was run before the withdrawal, with its hash and observations |

`sha256` is the hash of the file SketchUp was shown. The writer has changed
since most probes were run, so a probe written today can hash differently;
the entry still describes the file of its hash.

An effect is `Kept`, `Altered`, `Refused` or `NotObserved`, as §17.1 of
the specification defines them. A release 2017 probe was run in Make
2017 only and a latest-release probe in the web app only, so the other
observation of each entry is `NotObserved`.

## The probes

Every name below exists as `-2017` and `-latest` unless it says
otherwise.

| kind | probes |
|---|---|
| `NonPlanarFace` | `p01-1e-6`, `p01-1e-4`, `p01-1e-3`, `p01-1e-2`, `p01-0.1`, `p01-1`: one corner of the square lifted by that many inches. `p01-1e-3-far`: the 1e-3 case moved 1e6 in along x |
| `SelfCrossingLoop` | `p02-bowtie`: an outer loop that crosses itself |
| `HoleOutsideFace` | `p03-beside`: a hole beside the face. `p03-across`: a hole across its boundary |
| `DuplicateFace` | `p04-same`: one loop twice. `p04-reversed`: the second reversed |
| `ShortEdge` | `p05-1e-9`, `p05-1e-6`, `p05-1e-4`, `p05-1e-3`, `p05-1e-2`: an edge of that many inches on the end of a 39.37 in edge |
| `ZeroLengthEdge` | `p06-edge`: an edge whose two ends are one vertex |
| `CoincidentVertices` | `p07-vertices`: two vertices at one point, each on its own edge |
| `FaceWithoutArea` | `p08-collinear`: a face on three collinear points |
| `NormalDisagrees` | `p09-0.001deg`, `p09-0.1deg`, `p09-1deg`, `p09-5deg`, `p09-30deg`: a stored normal that far off its loop. `p09-opposite`: withdrawn, see below |
| `NonFiniteValue` | `p10-vertex`, `p10-instance`, `p10-guide`, `p10-texture-size`, `p10-dimension`, `p10-text`: NaN in that value. `p10-camera`: infinity in the camera eye. `p10-camera-up`: not written, because both writers replace a camera up vector that is not finite |
| `SingularTransform` | `p11-one-axis`, `p11-all-axes`: an instance scaled by zero |
| `SelfPlacement` | `p12-self`: a definition that places itself once |
| `NameCharacters` | `p13-control-chars`: a definition, a layer and a material named with a tab, a newline and U+0001 |
| `DuplicateName` | `p14-duplicate`: two definitions, two layers and two materials of one name |
| `TextureWithoutSize` | `p15-zero-size`: a textured material with an applied size of zero |
| `ZeroDirection` | `p16-guide`: a guide of zero direction. `p16-section`: a section plane of zero normal |
| `ArcOffChain` | `p17-offset`: a quarter circle whose arc frame is moved 1% of the radius. `p17-far-end`, `p17-inside`: a half circle of four edges whose arc runs from 2.9 and from 0.6 rad |
| `ArcNotCircular` | `p18-elliptical`: a y axis 0.6 times the x axis. `p18-sheared`: axes 60° apart |
| `ArcRadiusMismatch` | `p19-radius`: a radius 10% longer than the x axis. Latest release only: a stream file stores no radius |
| `Unrecognized` | `d8-entry`: `corpus/2027/n-style-edge-colour-restored.skp` with an entry `extra/unknown.bin` of 16 bytes added. `d8-record`: the same file with a record `0x7fff` of 4 bytes added last under `0x01f4`. `d8-meta`: the same file with that record added last under the top record `0x0064` of `meta/meta.dat`. Latest release only: the 2021+ container holds them |
| `Control` | `c1-square`, `c1-box`: the plain models. `c2-mirrored`: a mirrored instance. `c3-down`: the square with its normal down. `d8-control`: the source of the `d8` probes, unmodified; latest release only |
| `NoFinding` | `built-every-kind-2017`: the acceptance model of that name, whose classification schema `IFC` holds three bytes that are not a ZIP archive. SketchUp Make 2017 saves it without the schema. No save shows what it does with a schema that is a ZIP archive |

The probes were run in two rounds. The second added `p09-0.001deg`,
`p09-0.1deg`, `p10-texture-size`, `p10-dimension`, `p10-text`,
`p10-camera-up`, `p12-self-2017`, the `p17`, `p18` and `p19` probes and
`c3-down`, and ran `p12-self-latest` a second time.

Four rows are recorded uploads to the web app, latest release only, which
`write` does not make and `check` does not test. `p17-far-end-ends-latest`
and `p17-far-end-picked-latest` are the `p17-far-end` geometry with the
curve naming the chain's two end edges, and the two edges the arc's angles
pick. `curve-ends-before-latest` and `curve-ends-after-latest` hold the
template figure, three of whose open curves name their two ends in opposite
orders in the two files.

`p09-opposite`, a stored normal opposite its loop, is withdrawn. Both
writers turn a loop to agree with its normal, so the file is an
ordinary face that looks the other way. The two files run before the
archive writer did so are recorded under `earlier_file`, and
`p09-opposite-web.skp` is the web app's download of the one that held
a loop wound against its normal (specification §17.6).

`p12-self` and `p10-vertex` have no save: SketchUp crashed on each, in
two runs of two.

## Observations outside the series

These files are made from third-party models and are not committed.
They are not rows of `manifest.json` either, because `write` rebuilds
the manifest from the generator. Each was opened in the web app (27.0.0)
with Open from device. A file is named by the first eight hex digits of
its SHA-256.

| name | file | what was opened | result |
|---|---|---|---|
| `proto-27` | 564ddc4b | a 2027 file holding the loops of a release 2015 file (709f7b47), two of which do not chain | opens; the download (bbd297e0) holds 12 holes on the face sent with 14 |
| `upload-709f7b47` | d4e76b62 | Skpwright's 2027 rewrite of the same release 2015 file | the download (a41882a8) holds 12 holes on the face sent with 14 |
| `meta73-refused` | 915d2152, 77345606 | a file that opens (e282f4f2 as rewritten) with meta `0x73` changed from 1 to 1000: once with the header's u16 left at 1, once with it changed too | both refused: "The file was created in a newer version of SketchUp. You have version 27.0.0. You need version 26.0.428. Please visit sketchup.com to get the latest version." |
| `meta73-opens` | 43ba96a3, 3bb82384 | a refused file (83c3f1df) with meta `0x73` changed from 1000 to 1: once with the header's u16 left at 1000, once with it changed too | both open with no alert |

## Adding a probe

Add the variant to `crates/skpwright/examples/probes.rs`, run `write`,
open the two files, save each from SketchUp without editing, and run
`check` on the saves. Record the observation in `manifest.json` and
commit the save if it shows a change. Never save to Trimble Connect:
use Open from device and Download in the web app.

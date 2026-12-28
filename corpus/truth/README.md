# corpus/truth: what SketchUp holds for each stream file

One content dump per stream-container corpus file, 313 in all. A dump is
what SketchUp Make 2017 (17.3.116) reports about the file after opening
it: every layer, material, style, scene, definition and entity, with
each property the Ruby console offers for it. The dumps are the oracle
for the public getters: the test `read_truth` compares every value a
dump holds with the getter that gives it.

A dump describes the model SketchUp builds from a file, not the file. No
dump is evidence for a byte layout, and no name in one is cited as such.
A specification claim still cites a corpus file and an offset.

## Files

`<dir>/<name>.json.gz` is the dump of `corpus/<dir>/<name>.skp`.

| directory | dumps |
|---|---|
| `2017/` | 96 |
| `3/` | 11 |
| `4/` to `8/`, `2013/` to `2016/` | 10 each |
| `pairs/make2017/` | 107 |
| `pairs/make2017-older/` | 6 |
| `pairs/anchors/` | 2 |
| `third-party/` | 1, `theater-2017` |

Every `.skp` directly in those corpus directories has a dump or a line
in `excluded.txt`, which lists each file that has none, each with the
reason; it lists none. A dump over 5,000,000 bytes would be named in `pinned.sha256`
and kept out of the repository; none is that large. The dumps take
26.0 MB, the largest 2.1 MB (`theater-2017`).

The files of 2018 to 2020 and of the 2021+ container have no dump: Make
2017 does not open them. A conversion of a dumped file is compared with
the dump of its original instead (see "Tests").

## Format

Each file is gzipped UTF-8 JSON, written with `gzip.compress(data,
mtime=0)` so that the same dump gives the same bytes. The docstring of
[`tools/truth_check.py`](../../tools/truth_check.py) is the format: the
top-level keys, the keys of each kind of object and the type of each
value. In short:

- `truth` holds the schema (2), the number of the script that wrote the
  dump (1 in every file) and SketchUp's version.
- `model`, `layers`, `materials`, `styles`, `scenes`, `definitions` and
  `entities` hold the content. No list is cut short and no number is
  rounded.
- A length is in inches and a number is printed as the shortest text
  that reads back to the same double.
- `unavailable` names each `<kind>.<key>` the console does not offer.
  Such a key is absent, never null.
- `errors` is empty in every committed dump.
- A file name is cut to its base name. No dump holds a directory path.

A rendering option, a shadow setting, a unit setting and a geo-location
entry keep the key SketchUp lists them under. Every other key is the
checker's own name for the property.

To read one: `gzip -dc corpus/truth/2017/box.json.gz | python3 -m json.tool`.

## How the dumps are made

A script run in Make 2017's Ruby console writes the dump of the open
model, and a batch runner opens each file, runs the script and closes
the file without saving. SketchUp is started anew for each file: within
one session the console was seen to return objects of a file already
closed. The script only reads. The console is an instrument here, as
the menus are; it changes nothing in the file and nothing it names is
evidence for the format. The script and the runner are not in this
repository.

A change to what the script writes raises its number, and every dump is
then made again: the checker refuses a set with two numbers.

## Tests

`python3 tools/truth_check.py corpus/truth` checks every dump against
the format, the scope against `excluded.txt`, and the geometry of each
dump against the older dump in [`../model/`](../model/) where one
exists. It prints `313 dumps (0 pinned), 25977450 bytes, script 1, 0
failures`.

`cargo test --release -p skpwright --test read_truth` runs the
comparison. It uses the stable public API alone.

- `the_getters_give_what_sketchup_holds` reads each dumped file and
  compares each dump value with its getter. Entities are paired by
  content (an edge by its end points, a face by its loops), never by
  id. Numbers are compared bit for bit unless the row of the table
  says otherwise and gives the reason.
- `a_converted_file_holds_what_sketchup_holds_of_its_original` compares
  217 converted files with the dump of the file each was converted
  from: the files of `corpus/2026`, the files of `corpus/2018` to
  `corpus/2020` that have a 2017 original, `corpus/pairs/make2017-web`
  and `corpus/2027/attr-nested.skp`. What a conversion is known to
  change is listed by name in the test (`CONVERTED`).
- `the_table_and_the_coverage_list_agree` holds
  `crates/skpwright/tests/read_truth_coverage.txt` to the table.

`read_truth_coverage.txt` has one line per public getter or field:
`checked <kind>.<key>`, or `unchecked <reason>`. Of its 819 lines 421
are checked. A line marked `(absence only)` is checked only in that
SketchUp and the getter both give nothing, because no dumped file holds
a value. `read_truth_gaps.txt` lists the 79 dump keys that no getter
gives; `docs/UNDECODED.md` prints them under "Reported by SketchUp, not
read".

`SKPWRIGHT_TRUTH_REPORT=<path>` writes every mismatch to a file, and
`SKPWRIGHT_TRUTH_ONLY=<dir/name,...>` restricts the run to some files.

## What a dump shows that the file does not hold

SketchUp fills in or changes some values when it opens a file, and the
dump shows the result. The test has a rule for each, with its reason:

- A material stored as `*N` is shown as `Material<N>`.
- A GUID is printed in SketchUp's forms: dashed for a model and a
  definition, 22 characters for a group and an instance. The getters
  give the 16 stored bytes as hexadecimal.
- A group or an instance of a release before 2014 gets a GUID, a
  release 3 file gets the `GSU_ContributorsInfo` dictionary, and a file
  of releases 3 to 5 gets a style.
- An unset fog color is reported as the background color.
- An image's size is reported after its transformation; the getter
  gives it before.
- The materials of placed images are not in the dump's material list.
- A release 3 camera gets a target at a distance SketchUp works out.

## Open candidates

Seven mismatches are seen exactly, on too few distinct objects to prove
the rule behind them. The reader is not changed for them. Each is an
entry or two of `CANDIDATES` in the test, which takes out only the
values it was seen with and fails when their count changes. The specification
marks each as a candidate.

| mismatch | rows | settled by |
|---|---|---|
| Loading release 3, SketchUp starts one curve at its other end | 11 | a release 3 save of four open curves, one for each combination of free vertices |
| Loading release 3, SketchUp drops two curves of the template figure | 253 edges, 22 curves | the same file |
| A closed arc's end angle is reported one turn greater than stored | 455, and 315 in conversions | known not to be stored (specification §6.4); why is open |
| The template figure's definition reports shadows facing the sun in release 5 alone | 10 | a camera-facing and a plain component, flag off, saved as release 5 |
| An unset fog color with fog not using the background | 1 | fog not using a changed background, with no fog color |
| A dimension's stored text position 3 is reported as 2 | 16, and 10 in conversions | dimensions set to Above and to Centered |
| Releases 3 to 5 store no dimension text position | 3 | the same dimensions saved as release 5 |

## Files that would extend the check

No dumped file holds these, so their getters are not compared with a
value: a dimension with overridden text, a radial dimension that names
its arc and no edge, a scene with a parallel camera, a guide with ends,
a painted guide, guide point, polyline, section plane and image, an
attribute dictionary on every kind of owner, and a component with glue
plane 3.

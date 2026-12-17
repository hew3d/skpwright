# Changelog

Every version is published to crates.io as the `skpwright`,
`skpwright-cli` and `skpwright-capi` crates, which share one version
number. Versions up to 0.5.0 were published under the project's earlier
name, as the `openskp`, `openskp-cli` and `openskp-capi` crates, and
their entries below keep the names they shipped with. From 0.4.0 on,
each version also has a page under
[GitHub releases](https://github.com/hew3d/skpwright/releases).

A minor version (0.x.0) may change the public Rust API, the C ABI or the
JSON output; the entry says so under **Changed** or **Removed**.

## [Unreleased]

SketchUp releases 2021 to 2025 are read from real saves of each release
and written as one build of each year. The public API names them as
releases, which changes three answers and one enum (see **Changed**).

### Added

- **Writer:** A model writes as any release 2021 to 2027, each as the
  file one build of that year saves: `{21.1.332}` (revision 11),
  `{22.0.354}` (13), `{23.1.315}` (13), `{24.0.594}` (14), `{25.0.634}`
  (17), `{26.2.0}` (17) and `{27.0.267}` (18), with that build's
  records, `meta/meta.dat` values, history entry and XML names.
  `Model::write_as`, `to_release` and their `_with` forms take those
  releases, and `ArchiveTarget::Release(release)` names one for
  `Model::to_archive` and `Document::from_model_for`. What a release
  does not hold is left out, with a note for each kind. Each desktop
  release 2021 to 2025 holds the five option sets its saves hold, the
  fifth an empty `PrintOptions`, and line-style colour 0.
- **Reader and writer:** A model read from a 2026-container file and
  written again keeps what the public model has no field for, each
  value while the object it belongs to is unedited: the stored bytes
  of nested attribute dictionaries, the previews of materials and
  layers, the option sets
  and their order, print settings, the camera and paint-tool bytes, the
  meta strings, line-style colour, a watermark image's file name and
  id, the type of a style colour, an image's entry name and a
  material's unused transparency (`docs/WRITING.md`).
- **Reader and writer:** Nested attribute dictionaries are read from
  and written to both containers at every level
  (`Dictionary::children`). A conversion in either direction keeps
  them, and so does an edit, a move or a rename of their owner. They
  were not read from a stream file, and a 2026-container file lost them
  on a conversion to a stream release and on any edit of the dictionary
  that held them. A material's are nested elements of its
  `material.xml`. Readers stop 16 levels below the owner's own
  dictionaries and writers leave out what is deeper, with a note; real
  files reach 3 (spec §10.5, §16.6, §16.8). The stack a write or
  `to_json` needs does not grow with the depth of a tree built in code.
  Cloning, comparing or dropping a tree nested thousands of levels deep
  can still overflow the stack.
- **Corpus:** `corpus/2017/attr-nested.skp` holds nested dictionaries
  on the model, a face and a material, and
  `corpus/2027/attr-nested.skp` is the SketchUp web app's conversion of
  it, which keeps every level.
- **Corpus:** `corpus/3/attr-nested.skp` is SketchUp Make 2017's
  release 3 save of `corpus/2017/attr-nested.skp`, an eleventh file
  beside the checkpoint set. Eight of its 88 curves are open curves
  whose edges run both ways.
- **Reader and writer:** Attribute values of the time, eight-byte,
  vector and direction types are read from and written to the 2026
  container (`0x38ac`, `0x38af`, `0x38b4`, `0x38b5`; spec §16.8). They
  read as `Value::Nil`, and a write left them out with a note.
- **Reader and writer:** A physically based slot may share an image in
  another material's folder, named as `materials/<folder>/<file>`. The
  reader skipped such a slot.
- **Reader and writer:** `Release::R2021` to `R2027`, `Release::ARCHIVE`
  (those seven) and `Release::container()`. `Release::ALL` still lists
  the fourteen stream-container releases only.
- **CLI:** `convert --to` takes the years 2021 to 2027 and writes that
  year's build for each. `id` prints the `release` line
  for a 2026-container file, and `convert` names the source's year.
- **C ABI:** `skpwright_write_release` writes 2021 to 2027.
- **Reader:** A file that holds two whole 2026-container files back to
  back is read from the last one, with `Diagnostic::EarlierCopy { len }`
  (JSON kind `earlier_copy`); it was refused. A write or a copy of it
  holds the last file alone, with a note. `Diagnostic` is not
  `#[non_exhaustive]`, so an exhaustive `match` on it needs the new arm.
- **Corpus:** `corpus/2021` to `corpus/2025` hold 25 saves by third
  parties (6, 5, 4, 4 and 6), whole and unmodified, each with its
  origin, author, license and hash. `corpus/saves-2021-2025.sha256` pins
  267 more confirmed saves that are not committed; they are read when
  `SKPWRIGHT_SAVES21_DIR` names the collection that holds them.
- **Tests:** The comparison of a stream file with its 2026-container
  twin covers `Dictionary::flag` and `Model::attributes`. A material's
  flags are left out, since `material.xml` holds none, and so are the
  option-set entries SketchUp's conversion adds or changes.
- **Tests:** A second mutation matrix (`cargo test --release -p
  skpwright --features mutation --test mutation_builds`) makes each
  value of each build's row wrong and requires a committed save to
  detect it.
- **Spec:** §16.27 tabulates what each build of 2021 to 2027 writes and
  states how the saves were chosen and the written files checked. §16.15
  gives the integrity word as one rule for every entry layout, and
  §16.27 the numbers of the save history.
- **Tests:** The opt-in `external_models` test takes a mixed
  collection. It reads every `.skp` file under
  `SKPWRIGHT_EXTERNAL_MODELS` once, each on its own thread with a
  120-second limit, gives each file one outcome and reports them all.
  It stopped at the first file it could not read. A file that is not a
  SketchUp file is accepted. A file the reader refuses must be listed by
  hash in `tests/external_exceptions.txt`. A run that reads fewer than
  20 files fails, and a file over 100 MiB is skipped unless
  `SKPWRIGHT_EXTERNAL_LARGE=1` is set. Run with that variable on a
  local collection, the test read 8,515 `.skp` files with no failure:
  7,947 of the stream container and 568 of the 2026 container.
- **Tools:** `tools/skp26_dump.py` prints an archive file's entries,
  meta records, history and style items. The `compare` example lists
  every difference with `--list`.
- **Reader:** Five real stream files that the grammar refused now read
  whole and copy byte for byte, each the only file of its kind among
  7,948 stream files outside the corpus:
  - a stream-container file labelled `{21.0.0}`, read by release 2020's
    layouts with a group block one byte longer;
  - a build labelled `{20.0.0}` whose class map lists no `CLayerGroup`
    and which holds no group block;
  - an early build of release 7 (`{7.0.4591}`) with release 6's display
    settings and no final anti-aliased-textures byte;
  - a release 8 file with an attribute value of type `0x14`;
  - a release 3 file whose strings are 8-bit, with no active-layer
    pointer after an empty layer list.

  `json`, `model` and `mesh` served the first four from the continuous
  walk and lost content there; the release 3 file was not recognized as
  a `.skp`. Each rule is a candidate in the spec, and none of the files
  is committed (§2, §10.5, §14.6).
- **Reader and writer:** `Value::Transform([f64; 13])` is the stream
  attribute type `0x14`: nine row-major matrix values, three of
  translation and a scalar, in stored order. It is read at every stream
  release and written from release 8. JSON: `["transform", [13
  numbers]]`. The fallback walk steps over the type, and over the
  32-bit float (`0x05`), where it stopped.
- **Reader:** `Diagnostic::UnknownCodePage { at, bytes }` (JSON kind
  `unknown_code_page`) counts the string bytes of 0x80 and above in a
  file of the 8-bit form, whose code page is unknown. They are kept and
  written back as read. Informational.
- **Reader:** `Diagnostic::UnreadValue { at, bytes }` (JSON kind
  `unread_value`) marks a 2026-container attribute value that is, or
  holds, a value the reader does not take: a type it does not know, or
  a payload of the wrong size. Informational.
- **CLI:** `id` prints `classes   not counted (8-bit string form)` for a
  file of the 8-bit form, and `model` prints a note for each of the two
  new diagnostics.
- **Corpus:** `corpus/builds.sha256` pins the five files by hash, each
  with a tag for the rule it witnesses. They are read when
  `SKPWRIGHT_BUILDS_DIR` names the collection that holds them
  (`tests/builds_pinned.rs`).
- **Tests:** The mutation test names the cells no committed file can
  kill (`UNKILLABLE`, one cell) and the rules no committed file asks
  (`NEVER_ASKED`, three rules), and fails when either list goes stale.
- **Spec:** §2 and §2.1 describe the 8-bit string form, §10.5 value type
  `0x14`, and the new §14.6 the three builds whose layout is not their
  release's and the release 3 rule.

### Changed

- **CLI:** `convert --to 2026` writes the `{26.2.0}` build, as
  `Release::R2026` does. It wrote by content, which gave a `{27.0.267}`
  file for a model that holds a feature first saved by 2027. A
  stream-container file converted without `--to` is still written by
  content.
- **Writer:** `Release::R2026` leaves out a material's occlusion map,
  with the note "release 2026 does not hold occlusion maps; 1 left
  out". No save of 2021 to 2026 in the corpus holds one. The new
  `Feature::OcclusionMaps` is first held at revision 18, so a write by
  content gives `{27.0.267}` for a model with one. A `match` over
  `Feature` needs an arm for it.
- **Corpus:** `corpus/saves-2021-2025.sha256` holds one SHA-256 per
  line and no path. The opt-in test finds each save by its hash in
  `MANIFEST.tsv` at the root of the collection `SKPWRIGHT_SAVES21_DIR`
  names, and `tools/saves_facts.py --list` writes the hashes alone.
- **Writer:** The note for radial dimensions left out of a
  2026-container file because they name no edge now reads "radial
  dimensions name no edge, which this writer cannot express in the 2026
  container, and are left out". It said they hold their arc, which is
  wrong for a dimension whose arc is the default one (spec §10.12).
- `Model::attributes` holds the entries of the option sets and nothing
  else: every entry of the units, animation and similar sets whose value
  is an integer, a double or a boolean, in stored order. It also held
  the entries of attribute dictionaries, which are in
  `Model::dictionaries` in full. Both readers build the list by one
  rule, so a stream file and its 2026-container twin list the same
  entries, apart from the four area and volume keys SketchUp's
  conversion adds and the engineering length format it stores as
  decimal feet. A stream file the grammar does not read whole keeps the list
  of the byte scan, dictionary entries included.
- JSON: the `attributes` array shrinks accordingly for every file; that
  of `corpus/2017/box.skp` holds 14 entries. Keys such as `Latitude`,
  `ModelTranslationX` and `IsLive` are under `dictionaries` alone. The
  shape of an entry is unchanged.
- The stream reader no longer leaves a number of magnitude 1e6 or more
  out of the list, nor a double that is not a number, and a boolean byte
  other than 0 or 1 is listed as true. `units` and `animation` of a
  stream file that holds such an option value take it, as they always
  did for a 2026-container file. No corpus file holds one.
- `Model::geo_located` is read from the dictionaries: it is set when a
  dictionary at any depth holds `UsesGeoReferencing` set. Every corpus
  file reads to the value it had.
- A model read from a file and written after its `dictionaries` were
  emptied gets a `GeoReference` dictionary with `UsesGeoReferencing`
  alone when `geo_located` is set. The writers used to fill it with the
  latitude, longitude and translations found in the list. A model built
  in code that puts those keys in `attributes` is written with them as
  before.
- `Dictionary` has a new public field, `children`. Code that builds a
  `Dictionary` with a struct literal no longer compiles: name the field,
  end the literal with `..Default::default()`, or use the new
  `Dictionary::new(name)`.
- `Diagnostic` has a new variant, `DictionaryNesting { owner, level }`
  (JSON kind `dictionary_nesting`), for dictionaries left out at the
  depth limit or reached a second time. An exhaustive `match` needs the
  arm. It counts as a desync.
- JSON: a dictionary that holds nested dictionaries has a `children`
  array, each element a dictionary of the same shape. A dictionary
  without them has no such key, so the JSON of a file without nested
  dictionaries is unchanged. The text `skpwright_model_json` returns
  gains the key the same way; the C ABI has no new function.
- A write no longer adds the note that a stream-container file does not
  store nested dictionaries, nor the note for those of a material
  record. Four notes are new: dictionaries nested more than 16 levels
  deep, records the model does not read in a nested block that is not
  written back as read, a non-zero flag on a material's dictionary,
  which `material.xml` does not hold, and a source file whose
  dictionaries the reader cut at 16 levels. The last names the number of
  owners cut; the written file holds those levels only where an unedited
  block went back as stored.
- `ArchiveTarget` has new variants. It is not `#[non_exhaustive]`, so an
  exhaustive `match` on it needs an arm for them.
- `Model` has a new hidden field. Code that builds a `Model` naming
  every field no longer compiles; end the literal with
  `..Default::default()`.
- `Model::release()`, `Release::of_version` and `Release::of_name`
  answer for the 2026 container: a model read from a `{26.2.0}` file
  reports `Some(Release::R2026)` where it reported `None`, and
  `of_name` takes the years 2021 to 2027. The numbers 21 to 27 are not
  names.
- `Model::write_as` and `to_release` write a 2026-container file for a
  release 2021 to 2027, where they returned an error.
  `skpwright_write_release` returns 0 for those years, where it returned
  3.
- The stream-layout predicates of `Release` (`has_pids` and the others)
  panic for a release of the 2026 container.
- `Feature::since` is revision 17 for the current-settings style record,
  its modified flag, layer line styles, layer folders, page extras and
  physically based materials, which saves before 2027 hold; it was 18
  for all but the first. A model that holds only those is written by
  content as `{26.2.0}`.
- JSON: `features.material_pbr` no longer lists a material for an
  attribute dictionary alone. The schema is unchanged.
- JSON: a material's attribute dictionaries read from a 2026-container
  file appear in `dictionaries` under the owner `["material", i]`, and
  `styles[].description` is the style's description, where both were
  missing or empty. No key is new.
- JSON: an attribute value of the time, eight-byte, vector or direction
  type read from a 2026-container file is `["time", …]`, `["bytes", …]`,
  `["vector", …]` or `["direction", …]`, as it is for a stream file,
  where it was `["nil"]`.
- JSON: a number that is infinite or not a number is `null`. It was
  printed as `inf` or `NaN`, which no JSON parser takes.
- A 2027 file holds five more records for every model, as every 2027
  save does: the hatch-pattern, procedure and coordinate-reference
  sections, empty without the feature, and the section hatch and default
  fill style in each display-settings record. Its style documents hold
  items 7019 and 7020.
- 2026 and 2027 files hold style items 7015 and 7016 in every style
  document, taken from the display settings where the style had none.
- A style without a watermark is written with an empty watermark list at
  every release; it was a list of one separator entry.
- `environments/` and `matched_photos/` are written where saves place
  them in the archive, and a material's preview after its
  `material.xml`.
- A model read from a `{26.x}` desktop save and written at revision 17
  is labelled `{26.2.0}`; it kept the label read.
- Save-history numbers are written as the target's application writes
  them: an entry without a number gets one where it got 0, and a carried
  number keeps its low byte alone.
- A material's attribute dictionaries are written into its
  `material.xml`, where SketchUp holds them; they were written into
  `model.dat`. A dictionary of a material's record that has the name of
  one in its `material.xml` is not read and is reported as `Skipped`.
- A default section fill style set on a scene alone no longer makes a
  by-content write choose 2027. No file holds one on a scene; it is
  left out with a note.
- A section hatch's colour is written as the section fill colour, which
  it equals in every save. A hatch that named another colour adds a
  note.
- A stream-container write of a model read from the 2026 container holds
  its style descriptions and material dictionaries.
- `Value` has a new variant, `Transform`, and `Diagnostic` has two,
  `UnknownCodePage` and `UnreadValue`. Neither enum is
  `#[non_exhaustive]`, so an exhaustive `match` on either needs the new
  arms.
- A write to the 2026 container, to a material's `material.xml` or to a
  stream release below 8 leaves a `Value::Transform` out and counts it
  in a note. In an array only the transform goes; the other elements
  stay. The stream writer's note now reads "dictionary entries with an
  empty key, arrays nested past eight, or values or array elements the
  release cannot hold".
- A stream body labelled 21 that is not the stream build of §14.6 is
  still served by the continuous walk, and its diagnostics now start
  with `WholeFileRefused`: the grammar tries the file before the walk
  does. The same holds in JSON (`whole_file_refused`).
- A 2026-container attribute value the reader does not take still reads
  as `Value::Nil`, and now adds `UnreadValue`. A file that holds one
  lists a diagnostic where it listed none; it is not a desync.
- A file of the 8-bit string form that the grammar refuses is an error
  from `Model::parse` and `StreamDocument::open` that names the form.
  `geometry_runs_with_diagnostics` returns no runs for such a file, with
  one `WholeFileRefused`: the walk and the byte scans read the UTF-16
  form only.

### Fixed

- **Writer:** A curve of a file written as release 3 named its lowest
  and highest edge as its two ends. SketchUp drops a curve whose
  pointers are not the ends of its chain, so some curves of such a file
  were lost on opening it. The writer now stores the pair every curve
  of the release 3 corpus files stores (spec §14.4). SketchUp Make 2017
  still drops one kind of curve from a release 3 file, its own saves
  included (`docs/WRITING.md`).
- A style item with no form in a stream release was noted twice, once
  for the saved style and once for the current settings. The note is
  listed once.
- Writing a file of 2021 to 2025 by content (`Model::write`) gave
  `{27.0.267}` at revision 18 for many of them; it gives `{26.2.0}`.
- A material with an attribute dictionary was reported as physically
  based.
- A scene of a file before 2025 could read as saving an environment, and
  an empty scene display name as an override.
- The unit in `meta/meta.dat` was written `Millimeters`, `Centimeters`
  or `Meters`; SketchUp writes the singular.
- A layer whose line style is not one of the twelve stock styles made
  `convert` fail. The style is left out with a note naming the layer.
- A camera whose up vector is a rounding step off square to its line of
  sight was turned square; it is kept as read.
- The stroke images of a sketchy-edge style were not read from files
  before `{25.0.634}`, which name them by path alone.
- A write at revision 17 kept the dictionaries of the hatch-pattern and
  environment lists with no note, the first in a record only 2027 holds;
  both are left out with a note.
- An arc whose edges run against its sweep, or a full circle stored from
  another start, was written naming the wrong end edges, and SketchUp
  dropped the curve.
- A model read from the 2026 container and written again lost the stored
  settings of its active style and of its working style, which took the
  current settings; both are kept. An active style without a style
  document was written with every setting off and black.
- Style colours stored as variant type 5 were not read, so such a style
  read black.
- A model preview that is a JPEG was replaced by a placeholder; it is
  kept when writing release 2025, whose saves hold one.
- Writing to a stream-container release reported page environments as
  dropped for a model that uses none.
- An edit of a 2026-container file with one thumbnail was refused. The
  integrity word is computed for every entry layout.
- A style's description was written empty, and an apostrophe in one was
  escaped again on each rewrite.
- An edit of the active style's own settings did not mark the style
  modified.
- `corpus/2027/n-attr-environments.skp` and `n-attr-hatchpatterns.skp`
  read with a skipped record; both read whole.
- A material texture named without an extension lost the extension of
  its image entry; a texture named `material.xml` overwrote the
  document; a physically based slot path given as a whole entry name
  lost its image.
- Control characters U+007F to U+009F in a material's text were lost,
  and line ends and tabs in a dictionary name did not survive. U+FFFE
  and U+FFFF are left out with a note.
- An empty coordinate-reference description or map zone was written as
  an empty record; saves leave it out.
- A material or environment attribute name given twice was written
  twice, and two entries whose names differ by case alone were both
  written; each is refused. An environment image path given as a bare
  name was not read.
- Two materials with identical images that each held their own copy were
  written sharing one.
- A model with scenes and none selected was written with its last scene
  selected, to either container.
- A face's plane was computed anew from its vertices on every write,
  which moved the offset of most planes by a rounding step. Both readers
  keep the plane and both writers write it back bit for bit while the
  face's vertices and normal are as read.
- Two watermarks of one image were written to a 2026-container file with
  a copy of the image each; they share one entry, and the second record
  names it by its path alone, as saves do.
- A physically based slot image could be written with id 1, the id of
  the material's texture image. Each image of a `material.xml` gets an
  id of its own.
- A character XML 1.0 cannot carry in the text of a style, an
  environment, a watermark, a texture or a hatch pattern was left out
  with no note. A write notes how many it left out.
- An environment or slot image path that climbs out of its folder with
  `..` read with no diagnostic, and the next write refused the model. It
  is reported as `Skipped` and left out of the model.
- `copy` and `Document::write` changed an unedited 2026-container file
  whose archive another ZIP writer had laid out: every local header
  became SketchUp's. An unedited document is written as the bytes it was
  opened from. An edited one is written whole as SketchUp lays an archive
  out, keeping the compressed stream of each untouched DEFLATE entry
  (`docs/WRITING.md`).
- Two different watermark images with one CRC-32 and otherwise equal
  watermarks were written to a stream-container file as one.
- A dictionary's flag record (`0x36b7`) longer than four bytes read as
  0 with no report. The flag is read from the low four bytes and the
  record is reported as `Skipped`. No known file holds one.
- Reading or writing a model with thousands of materials of one name
  took time that grew with the square of their number.

## [0.6.1] (2026-11-15)

### Added

- `Diagnostic::SlackAfterLastRecord { at, len }` (JSON kind
  `slack_after_last_record`), informational. `Diagnostic` is not
  `#[non_exhaustive]`, so an exhaustive `match` on it needs the new arm.

### Fixed

- A file of release 7 that ends on a 4096-byte boundary with the remnant
  of a longer earlier save after its last record was refused; the bytes
  are now kept as read, reported as a note, and written back.
- The save history of the files of 2021 and 2022 (entries without a
  build word) is no longer reported as damaged.
- Files of releases 7 to 2016 whose current view lists a watermark were
  refused: the 3-byte word shortened before 2017 is the one that precedes
  the watermark list, not the one after it.

## [0.6.0] (2026-11-06)

SketchUp releases 3 to 2020 are now read and written through the one
grammar that held release 2017, and the 2026 container (observed as
`{26.2.0}` and `{27.0.267}`) reads and writes as before, with the
features it gained after 2017. Releases 2021 to 2025 are supported through
the 2026 container (see the support matrix in the README). The public API names the container a file is in, not one
release of it.

### Added

- **Reader:** Files of releases 3 to 8, 2013 to 2016 and 2018 to 2020
  read whole by the grammar that reads release 2017. `Release`
  describes each release with one named predicate per measured layout
  difference, and every release-dependent decision of the grammar, the
  model reader and the writer goes through it. Each file reproduces
  byte for byte, and the model of a file of 3 to 2016 is equivalent to
  the model of the same file saved as 2017, with persistent ids
  synthesised from store-map slots where a release stores none.
- **Writer:** Any model writes as a file of any release 3 to 2020:
  `Model::write_as` and `Model::to_release`, with `_with` forms that
  take a `WriteEnv` for reproducible output, return notes on what the
  target release cannot hold. `Model::release()` names a
  stream-container model's release. Every written release up to 2017
  was opened and re-saved by SketchUp Make 2017 without a dialog, with
  matching content, and the files written as 2018, 2019 and 2020 by
  SketchUp 2027, with matching content apart from the thumbnails it
  regenerates; `docs/DEVELOPMENT.md` records the method.
- **CLI:** `convert --to` takes a release by year (2013 to 2020) or
  number (3 to 8, 13 to 20) as well as 2026, and refuses anything else
  with a usage error. `id` names the release of a stream-container file
  and whether it reads as a model.
- **C ABI:** `skpwright_write_release(m, path, release)`, returning 3 for
  a release that is not written.
- **Corpus:** Every release other than 2017 and 2026 has ten committed
  files (eleven from 2018): the nine-file checkpoint set that covers
  every feature the 2017 corpus exercises, and `render-aa-off.skp`
  (2018 to 2020 add `section-plane.skp`). Each was written by SketchUp
  Make 2017 saving to that release, or by SketchUp 2027 for 2018 to
  2020. `corpus/model` holds
  SketchUp's content dump of every 2017 file as a second oracle beside
  the COLLADA exports. `corpus/years-run.sha256` pins the same-session
  saves of the whole 2017 corpus in every release, which stay outside
  the repository and are read when `SKPWRIGHT_YEARS_DIR` names them.
- **Tests:** A mutation test (`cargo test --release -p skpwright
  --features mutation --test mutation`) flips each per-release rule at
  each release other than 2017 and requires a committed file to detect
  it.
- **Spec:** §14 specifies releases 3 to 2016 as delta rules on the 2017
  layout: numbered rules for 2013 to 2016, per-transition rules from
  release 3 up to 8, a per-release summary, and Appendix C, the
  schema-by-release class table. The Kaitai grammar gains
  version-conditional fields.
- **Reader and writer:** Releases 2018, 2019 and 2020 (`{18.0.1}`,
  `{19.0.1}`, `{20.0.1}`) are the 2017 layout plus a section plane's
  name and symbol, a count that ends the file, bytes in the display
  settings (2018, 2019, 2020), a line-style pointer on every layer and the twelve
  built-in dash patterns (2019), and the layer-folder list with fixed
  bytes after the active layer (2020). `Release::R2018`, `R2019` and `R2020` join `Release::ALL`, six
  more predicates carry the rules, and the section planes of those
  releases read with their names. Spec §14.5; Appendix C lists their
  version maps.
- **Features:** `Model::features` (`Features`) holds what only files
  saved after 2017 contain, read from and written to the 2026 container:
  hatch patterns (and the materials, section planes, instances and
  display settings that use them), layer folders, layer line styles and
  page behaviour, physically based material properties, environments
  and the page environments, the coordinate reference system, snaps,
  Solid Tools results, and the newer page settings. It is empty for
  every other file. Spec §16.17 to §16.26.
- **Reader:** Rendering options gain ambient occlusion
  (`ambient_occlusion`, `_distance`, `_intensity`, `_multiplier`,
  `_color_enabled`, `_color`), `horizon_color` and
  `default_section_fill_style`; `SceneProperties` gains `ENVIRONMENT`
  and `POINT_CLOUD_DATA`; `SectionPlane` gains `hatch`; a text's anchor
  reads kind 7 (a point on a face).
- **Writer:** The encoder reproduces zlib level 9 (the hatch pattern
  definitions SketchUp 2027 writes) byte for byte, so a changed
  definition is written back at that level; `Document::carried_streams`
  now lists only entries at the unobserved flag `0x0004`. Writing a model with features to a
  stream-container release returns a note for each kind it drops.
- **Writer:** The 2026 container's header carries an integrity word that
  SketchUp 2027 verifies; `Document::write` computes it for a document
  that was built or edited (spec §16.15), so files Skpwright writes open in
  SketchUp 2027 with no warning. The word's `meta.dat` term follows the
  last four bytes of `meta.dat`, not the version label, so an edited file
  with any label keeps a valid word.
- **Reader and writer:** The 2026 container's model revision (spec
  §16.27), the gate SketchUp 2027 applies on opening (the revisions tried,
  0 to 18, opened under any version label tried; a hand-edited file of
  19 or above was refused by the desktop app and accepted by the web
  app; no real file above 18 exists).
  `Model::revision()` and `Document::revision()` give it (`Revision`,
  with `R17` and `R18`); a newer revision reads as 18 with
  `Diagnostic::NewerRevision`, and a header byte that disagrees with
  `meta/meta.dat` is `Diagnostic::RevisionMismatch`.
  `Model::save_history()` reads the save history (`SaveEntry`: `app`,
  `time`, `build`), and the writer carries it and records its own save.
  `Feature` names each kind of post-2017 content with the revision that
  holds it (`Feature::since`); `Features::used`, `Model::features_used`
  and `Features::min_revision` / `Model::min_revision` derive the lowest
  revision a model needs. `Model::to_archive` / `to_archive_with` and
  `Document::from_model_for` take an `ArchiveTarget`: `ByContent` (what
  `Model::write` writes: the lowest revision that holds the model, and no
  lower than the one it was read with) or `Revision(r)` for exactly 17
  (`{26.2.0}`, leaving out what only 18 holds, with a note per kind) or
  18 (`{27.0.267}`); any other revision is an error. The header byte of
  a written file equals its `0x74`.
- **Corpus:** `corpus/2027/rev-*.skp`: `f-hatch-pattern.skp` and
  `corpus/2026/box.skp` with one version field changed (the revision, the
  header byte, the header label, `0x76`, `0x77`), each recorded with what
  SketchUp 2027 does on opening it, and SketchUp 2027's re-saves of both;
  `crates/skpwright/examples/stamp.rs` is the instrument that made them.
- **Reader and writer:** Layer line styles and layer folders read and
  write in the stream releases that hold them (2019, 2020); a layer's page
  behaviour, a page's own transition and delay times, a camera's image
  width and a guide's dash pattern (2018 on) in every stream release that
  stores them; the display-settings block's inserted bytes are placed and
  typed (the section fill colour and switch from 2018, hidden objects from
  2020). Guides gain `stipple`, cameras `image_width`; rendering options
  gain `display_text`, `display_dimensions`, `profiles_only`, `edge_type`
  and `edges_mode`; `Crs` gains the datums, projection, map unit and unit
  size, `tgl_id` and calibration file name; `Features` gains
  `current_style` (the current-settings style record when it is not the
  plain copy of the active style); attribute dictionaries are read and
  written on the current style, axes, shadow settings, line styles,
  scenes, scenes' display settings, layer folders and hatch patterns
  (new `Owner` variants).
- **Corpus:** Copy Along and Follow Me procedures, one-change files for
  every field above, and SketchUp 2027's 2018, 2019 and 2020 saves of
  every 2017 model stay outside the repository (`SKPWRIGHT_POST2017_DIR`,
  `SKPWRIGHT_TWINS27_DIR`).
- **Tooling:** `catch_unwind` around every C ABI function, a
  mutation-fuzz robustness test, `fuzz/` targets for cargo-fuzz, a CI
  workflow, and the `modeldump` example that prints a whole model for
  comparing files.
- **Corpus:** `corpus/2027` holds files saved by SketchUp 2027, each
  adding one post-2017 feature or changing one setting of a base model;
  `corpus/2018`, `corpus/2019` and `corpus/2020` hold the checkpoint
  sets of those releases.
- **Reader and writer:** `TextDefaults` gains `leader` (Model Info ▸
  Text ▸ Leader, view based or pushpin) and `DimensionDefaults` gains
  `radius_prefix`, `hide_foreshortened` and `hide_small` (Expert
  Dimension Settings), in both containers and every stream release;
  `RenderingOptions` gains `dashes` (Edge Settings ▸ Dashes, the byte
  2019 adds to the stream's display settings and the 2026 record
  `0x734c`): both containers read `Some(on)` (a release before 2019
  reads `None`) and write `None` as on.
- **Reader and writer:** Attribute dictionaries read and write on the
  styles of the list, the scenes' shadow and axes settings and on the
  material, layer, definition, scene, style, line-style, hatch-pattern
  and environment lists themselves (new `Owner` variants), and the
  stream container now reads and writes the dictionaries of every
  settings owner it holds: the list preambles, styles, axes, shadow
  settings, line styles, scenes and their copies, and layer folders.
  A stream write notes only the owners no stream record holds.
  SketchUp 2027 opens the 2019, 2020 and 2026-container files written
  with them and reads every dictionary back, but a 2019 line style's.
- **Corpus:** `corpus/2027/n-*.skp` (annotation defaults, the dashes
  switch, the style's modified flag, a diffusion image and an overlay,
  the dictionaries of the lists); `settings-dictionaries.skp`,
  `edge-dashes-off.skp` and `annotation-defaults.skp` join the 2019 and
  2020 checkpoint sets; `corpus/pairs/save2020` holds the 2020 saves of
  `n-base`, `n-diffusion-image` and `n-overlay`.
- **Tests:** `post2017_hatch.rs`, `post2017_layers_render.rs`,
  `post2017_pbr_env.rs` and `post2017_pages_misc.rs` check the files of
  `corpus/2027` and the model-to-file-to-model round trip of every
  feature.

### Changed

- **Grammar:** The material, layer, scene, line-style and style lists of
  the stream container open with entity preambles (§4), which the
  grammar read as zero runs and a byte of the document's shadow record;
  the `model_shadow_tail_len` release rule is gone. In 2019 and 2020 the
  current view's matched-photo pointer follows the line-style list, as
  `match-photo.skp` of those releases shows; it was read from the bytes
  in front of the list.
- **Name:** The project is named Skpwright, not OpenSKP. The crates
  are `skpwright`, `skpwright-cli` and `skpwright-capi`; the command is
  `skpwright`; the C library is `libskpwright`, its header
  `include/skpwright.h`, and every C function and type takes the
  `skpwright_` prefix in place of `openskp_`; the environment variables
  the tests read start with `SKPWRIGHT_`. Nothing else about any of
  them changes. The versions already published stay on crates.io as
  the `openskp` crates.
- **API:** `Document17` is `StreamDocument`, a file of any release 3 to
  8 or 2013 to 2020, and its constructors take the release:
  `StreamDocument::from_model(model, release)` and
  `from_model_with(model, release, env)`. `Container::Carchive2017` is
  `Container::Stream`, and `Model::to_json` reports `"stream"` where it
  reported `"carchive2017"`. `Document` and `Model::write` stay the 2026
  defaults.
- **API:** `Model` gains the field `features`, and `RenderingOptions`
  the eight fields above, so a struct literal that names every field of
  either stops compiling; `SectionPlane` gains `hatch` (it has a
  `Default`). The ambient occlusion distance, intensity and multiplier
  are `f32`, as stored: the 2026 record `0x7386`, undecoded as a `u32`
  before, is the intensity.
- **API:** `Model` gains `revision` and `save_history`, and
  `Diagnostic` the variants `RevisionMismatch`, `NewerRevision` and
  `MalformedMeta` (all informational, and listed in the JSON
  `diagnostics` of the file that has them), so a
  struct literal that names every field of `Model` or an exhaustive
  `match` on `Diagnostic` stops compiling. A model that was read from a
  2026-container file is written at the revision of that file unless it
  needs a newer one; one with a `{27.` version label but read at revision
  17 is written as `{26.2.0}` when nothing in it needs 18.
- **Spec:** `meta/meta.dat` `0x78` is the save history, one entry per
  application that saved the model, not a fixed table; `0x67` is a
  preview image record, not an entry table (§16.1, §16.27).
- **Reader and writer:** a missing or damaged `meta/meta.dat` is a
  `Diagnostic::MalformedMeta`, not silence; `Document::write` of an edited
  document whose `meta/meta.dat` is no longer the third entry (after
  `remove_entry` of an earlier one) is an error, as the integrity word is
  not known for that layout.
- **JSON:** `Model::to_json` and `skpwright json` gain `revision`
  (a number for a 2026-container model, else `null`).
- **JSON:** `Model::to_json` and `skpwright json` gain a `features`
  object, present only while the model uses a post-2017 feature, and
  print the `f32` rendering options as the shortest decimal that reads
  back.
- **C ABI:** `skpwright_write_release` writes releases 2018 to 2020 too
  (years or numbers 18 to 20) and returns 3 from 2021 on.
- **Format:** Two corrections to the 2017 base layout: the five bytes
  before the style list are a pointer to the current view's matched
  photo followed by a three-byte run, and the classification-schema
  object is the last object of a file.
- **Corpus:** The corpus is laid out by release: `corpus/3` to
  `corpus/8` and `corpus/2013` to `corpus/2016` beside `corpus/2017` and
  `corpus/2026`. The COLLADA exports moved from `corpus/2017` to
  `corpus/model`.
- **Docs:** Every document presents releases 3 to 8 and 2013 to 2020 and
  the observed 2026 container files as supported, with a support matrix
  of the evidence per release, names the two containers as the stream
  container (releases 3 to 2020, spec §2–§14) and the 2026 container
  (`{26.2.0}`, `{27.0.267}`, §16), and
  calls the walk for damaged files the byte-scan fallback rather than
  "legacy". The specification's title drops its two-year parenthetical.
  The clean-room policy admits SketchUp's Ruby console as an instrument
  that operates SketchUp, never as evidence for a byte layout.

### Removed

- **API:** `Model::write_2017` (use `write_as(path, Release::R2017)`),
  `Document17::from_model` and `from_model_with` without a release,
  `from_model_for` and `from_model_for_with`, `Container::Carchive2017`,
  and the C ABI's `openskp_write_2017` (use `skpwright_write_release(m,
  path, 2017)`).

### Fixed

- **Grammar:** A radial dimension that names no edge holds the measured
  arc after its diameter byte, as the 14 f64 of a `CArcCurve` (spec
  §10.12, **candidate**, from one third-party 2017 model). The grammar
  refused a file holding one, and the model fell to the byte-scan
  fallback with most of its geometry lost; such a file now reads
  whole and writes back byte for byte. `RadialDimension` gains `arc`
  (`Option<Arc>`, `None` when `edge` names one; the struct has a
  `Default`), the JSON a radial dimension's `arc`, and the stream
  writer writes the arc of a dimension without an edge. The 2026 writer
  leaves such a dimension out with a note, its 2026 form being
  unobserved.
- **CLI:** `convert` to the 2026 container prints the writer's notes on
  what the file could not take, as a conversion to a stream release
  does.
- **Tests:** The opt-in `external_models` test requires every
  stream-container model to read whole by the grammar and to write back
  byte for byte, and every radial dimension to name an edge or hold an
  arc.

## [0.5.0] (2026-10-11)

OpenSKP writes as well as reads, in both containers. A 2026 file opens
as a lossless document and writes back byte for byte, any model writes
as a 2026 or a 2017 file that SketchUp opens, and a 2017 file is read by
a whole-file grammar that reproduces it byte for byte.

### Added

- **Writer:** A 2026 file opens as a lossless `Document`: the header
  bytes, every archive entry with its original DEFLATE stream, and
  `model.dat` as an editable record tree. Writing it back reproduces the
  file byte for byte, also after every entry is re-encoded, through a
  zlib-exact encoder. Any `Model` authors a 2026 file with
  `Document::from_model` or `Model::write`, with persistent ids kept so
  scenes still name their entities.
- **Writer:** A 2017 file is written whole by a symmetric codec that
  holds each record layout once. Any `Model` authors a 2017 file with
  `Document17::from_model` or `Model::write_2017`; `Document17::verify`
  checks that a file reproduces from its records and
  `Document17::records` prints them. What the file could not take from
  the model is listed in `Document17::notes`. `Model::default` starts a
  model that writes to both containers.
- **Writer:** Surgical edits that change one record and nothing else:
  vertex coordinates, instance transforms, the hidden flag, layer
  visibility, definition names, the camera and a solid material's colour
  and opacity. `Document17` offers the same-length subset in place on a
  2017 file.
- **Writer:** `WriteEnv` carries the save time and a seed, and
  `Document::from_model_with` and `Document17::from_model_with` use
  them, so two writes of one model compare byte for byte and a target
  without a clock, such as `wasm32-unknown-unknown`, writes instead of
  panicking. `RenderingOptions::sketchup_default` and
  `Units::sketchup_default` stand in where a model built in code gives
  none, so it opens as SketchUp opens a new one.
- **Reader:** A release 17 file is read once, from its header to its
  last byte, by the grammar that reproduces SketchUp's files. The
  continuous walk stays for a file the grammar refuses; which reader
  served a file is a diagnostic (`WholeFile` or `WholeFileRefused` with
  the reason). The strokes of a sketchy-edge style and a scene's matched
  photo have layouts and read whole.
- **Model:** What a 2017 file holds is carried through the model and
  written by both writers: the active layer; the drawing base (layer,
  material, hidden flag, shadow flags) of texts, dimensions, guides,
  guide points and section planes; attribute dictionaries of the model,
  definitions, materials, layers, faces, edges, curves, instances, image
  placements, section planes, guides, texts, dimensions, vertices and
  the display settings; previews of the model, each definition and each
  scene; classification schemas; the definition flag; a placement's GUID
  and its shadow and lock flags; the current paint material; every style
  item; relationships between entities; each vertex's inches as the file
  stores them; the selected scene; a watermark's load time.
- **Model:** Radial dimensions (`Model::radial_dimensions`) and 3D
  polylines (`GeometryRun::polylines`), read and written in both
  containers. Curves and arcs, guide points, image placements and
  definition kinds; vertex persistent ids and curve membership on an
  edge; guide ids and bounds; section plane names and symbols; text and
  dimension owners; anchor instance paths; watermark image bytes;
  texture JPEG quality. The camera's Match Photo aspect ratio and
  two-point-perspective pan and zoom; a font's model-units height; a
  text's hidden leader. Attribute values of type `0x09` (seconds since
  1970) and `0x12` (a direction) as `Value::Time` and
  `Value::Direction`.
- **CLI:** `write`, `copy` (`--repack` writes a file anew from its
  content), `convert` (either container to the other) and `verify`
  (`--records` prints the records). Help pages, global options and
  documented exit statuses. An output is written beside its destination
  and moved into place, so a failure leaves no partial file; a file
  whose name is not UTF-8 is read and written like any other.
- **C ABI:** `openskp_write` and `openskp_write_2017`.
- **Corpus:** `corpus/pairs` holds the one-change pairs the
  specification cites: SketchUp Make 2017 pairs, their web-app
  conversions, the web-app edit chain and the written-and-re-saved
  probes. Sixteen Make 2017 pairs and their conversions join
  `corpus/2017` and `corpus/2026`, each isolating one of the new fields.
- **Docs:** `docs/WRITING.md`: what a written file carries, what it
  leaves behind, what SketchUp requires of a file, and what is unknown.

### Changed

- **API:** A material's opacity reads one minus the stored value, which
  is its transparency; every writer stores one minus the opacity. Only a
  value of 0.5 read the same either way, which is why the corpus never
  showed the difference.
- **API:** Guide coordinates, applied texture sizes and attribute values
  keep the precision of the file; the JSON output rounds them as before.
  `MeshFace`, `MeshEdge`, `SectionPlane`, `GuidePoint`, `Mesh`,
  `ShadowInfo` and the other element types gain fields and a `Default`,
  so code that builds one by listing every field must name the new ones
  or use the default. A face whose normal is not a unit vector is
  refused by both writers.
- **Reader:** Texts and dimension anchors are walked as they stand
  instead of located by a signature that assumed the default arrow.
  Attributes that were strings followed by a byte that looked like a
  value type are no longer read. A file whose first pointer is null has
  no version map and is refused.
- **Spec:** The grammar corrects the specification: the header offsets;
  the JPEG quality belongs to the image object; a definition is an
  entity container like the model; drawbase material and layer are
  object pointers; a loop carries an outer and a convex flag and its
  uses run head to tail; anchors name two entities with a path each;
  styles hold RGBA values of type 5; attribute values of type 5 are f32;
  release 17.0 declares the definition class with schema 11.
- **CLI:** A model of a 2017 file that only the run-based path could
  read is no longer written, since that path leaves out what it cannot
  place. A file of SketchUp 2013 to 2016 or 2018 to 2020 is named as
  such rather than reported as damaged.
- **Docs:** The descriptions, READMEs, crate docs and SDK guide say that
  OpenSKP writes as well as reads, in both containers. The C example
  links `-lopenskp`. Each crate ships the license text.
- **Build:** Clippy is clean on the current stable toolchain and the
  tree is formatted with rustfmt. `scripts/verify.sh` runs with the
  system `python3` when no project venv exists.

### Fixed

- **Reader:** Resolving a run's back-reference base on the continuous
  walk voted every sampled constraint against every entity of its class,
  which took over a minute on a file of thirty thousand lists. The vote
  stays exact within a budget and samples beyond it, so every run the
  corpus has seen resolves bit-identically.
- **Reader:** A shadow study's attributes (two value types the reader
  did not know) made the grammar give up on a 3D Warehouse bedroom,
  leaving it to the heuristic walk with no definition names and no
  placements. Both types are read and written.
- **Writer:** Dimensions keep what they are attached to. The 2017 reader
  decodes each anchor's instance path and both readers decode the second
  entity of an anchor where two edges meet, without which the SketchUp
  web app does not open the file. Both writers register curves by id, so
  a dimension on an arc's centre keeps its target, and write the switch
  that marks dimensions not anchored to vertices, which every rewrite
  had lost.
- **Writer:** The 2026 writer emits each definition after the
  definitions it places, since the web app drops a definition that
  places one written after it.

## [0.4.1] (2026-09-28)

### Added

- **Reader:** The active section plane of an entity list, on both
  containers, as `GeometryRun::active_section`: the pid of the plane
  cutting that run, so a consumer can tell the cutting plane from planes
  merely placed. A definition's own active plane is not decoded on 2017
  and reads `None` there.

## [0.4.0] (2026-09-28)

OpenSKP reads the 2026 container, the one every current SketchUp release
saves, into the same model as a 2017 file.

### Added

- **Reader:** The 2026 container (spec §16): the two header strings
  followed by a ZIP whose `model.dat` is a tree of `u16 tag | u32 length
  | payload` records, with materials as XML files beside their textures.
  `read26.rs` builds the same `Model` as the 2017 path, so the CLI,
  JSON, mesh output and C ABI read 2026 files unchanged. The ZIP reader
  checks every CRC-32 and refuses entries claiming more than 1 GiB or
  100:1 compression. A damaged record keeps everything before it and
  records the loss as `Diagnostic::Skipped`; a tag the reader does not
  know is reported, not dropped.
- **Model:** Document settings as typed fields on both paths: camera,
  rendering options, shadows, units, styles with their watermarks,
  fonts, texts, dimensions, axes, text and dimension defaults, animation
  and geo-location. Scenes carry their saved parts, definitions their
  behaviour and timestamp. `model_guid` identifies the model from the
  header (2017) or `meta/meta.dat` (2026).
- **Model:** `Instance` and `PlacedInstance` carry their persistent id
  and global map slot, `GeometryRun::sections` lists a run's section
  planes, `Scene::hidden_layers` resolves the hidden-layer list, a text
  or dimension `Anchor` names its entity, and `Guide` names its owning
  definition.
- **Corpus:** `corpus/2026`: every 2017 corpus file converted in the
  SketchUp web app, plus the benchmark model, so the COLLADA, UV, curve,
  guide, scene and settings oracles run on both containers.
  `feature-pack.skp` puts a guide line, a guide point, a section plane,
  leader and screen text, a dimension and a placed image back to back,
  so each body length is pinned by the record that follows it.
- **Tests:** An opt-in integration test over a directory named by
  `OPENSKP_EXTERNAL_MODELS`: every 2017 file there must read on the
  continuous walk without a desync, and every 2026 conversion beside its
  original must read equivalent to it.
- **Tools:** `tools/skp26.py` decodes the 2026 container and
  `tools/skp26_check.py` compares it with the 2017 reader.

### Changed

- **API:** `Container` gains a `Zip` variant and `Model::parse` returns
  a model for 2026 files instead of an error. `Model::format_guid` is
  `Model::model_guid: Option<String>` (JSON `"model_guid"`).
  `Model::scenes` is `Vec<Scene>`, and the settings that lived in the
  attribute list are typed fields. `Instance` and `PlacedInstance` gain
  `pid` and `slot`, `GeometryRun` gains `sections`, `Scene` gains
  `hidden_layers`, `Guide` gains `def_index`.
- **Dependencies:** `miniz_oxide` is the core crate's first runtime
  dependency, for DEFLATE.
- **Reader:** Materials are walked as the tagged list records they are,
  which yields exact absolute slots and replaces the byte-scan anchor
  solve as the first linking tier. The store map takes 64 bytes per slot
  instead of 256, is sized from the model section and released before
  textures are copied, and grows fallibly, so a host that cannot hold
  the model gets an error naming its size instead of an abort.
- **Corpus:** The loose texture images the COLLADA exporter wrote beside
  the `.dae` files are gone; the texture bytes under test are the ones
  in the `.skp` files. The third-party theater model is re-authored
  without its screen image and with generic material names (78
  materials, from 81). The corpus README states that embedded textures
  are third-party content outside the GPL grant.
- **Docs:** The READMEs, SDK guide, spec front matter, crate metadata
  and CLI describe a reader of current (2026) SketchUp files that also
  reads the 2017 format.

### Fixed

- **Reader:** Three third-party 2017 files, among them a 464 MB
  furnished house, dropped the continuous walk into the lossy byte scan.
  Each failure was a record whose extent had only been pinned at the end
  of a list: `CRelationship` is a chain node with a nullable next
  pointer, a definition prelude may declare index 0, `CLayer` ends in a
  hidden byte, a u16 and a masked pid, `CSkFont` carries a full entity
  preamble, the root tail opens with a small u32 and two nullable
  pointers, scene and inline style records carry a pid, and attribute
  type `0x11` is a 3 × f64 point.
- **Reader:** `CConstructionPoint` ends in one byte after its anchor and
  `CSectionPlane` at its fourth plane coefficient. With another entity
  behind either, every later root entity vanished without a diagnostic.
  The walk now requires the root tail's shape exactly where the root
  list ends and otherwise falls back with a `ContinuousFallback`
  diagnostic.
- **Reader:** Guides on the 2017 path are collected from the store map
  per run; the byte scan only ever found the first guide in a file.

## [0.3.0] (2026-08-07)

### Added

- **Model:** `PlacedInstance::is_group` and `Node::is_group` carry
  whether the placing entity is a group or a component instance,
  threaded through `scene()` and reaching `Model::to_json` and
  `Model::mesh_json`, so the C ABI and CLI see the distinction too.
  `None` on the byte-scan path, which cannot tell the classes apart.
- **Diagnostics:** `Diagnostic::UnresolvedSharedTexture` records a
  shared-texture back-reference that could not be resolved to its owning
  material's image bytes, on every path that can lose it, instead of
  leaving `image_bytes` silently `None`.

### Changed

- **API:** `PlacedInstance` and `Node` gain `is_group`, and `Diagnostic`
  gains a variant, so code that builds the structs by listing every
  field or matches `Diagnostic` exhaustively must name them.

## [0.2.0] (2026-07-08)

### Added

- **Model:** `Material::Textured` gains `opacity`, decoded from the
  textured record's tail with the same rule as solids: the stored slider
  value applies only when the use-opacity flag is set.
- **Docs:** Each crate ships a README for its crates.io page.

### Changed

- **API:** The `opacity` field on `Material::Textured` changes the
  public enum.

### Fixed

- **Reader:** A shared-texture material's back-reference, which names
  the owning material's image slot, is resolved on the continuous path,
  so the sharing material carries the owner's image bytes instead of
  none. The byte-scan path has no global anchor and leaves it
  unresolved.

## [0.1.4] (2026-07-07)

### Fixed

- **Reader:** A solid material's opacity applies only when the flag byte
  after it is set. The stored value is the opacity slider's last
  position, so materials routinely carry a stale 0.0 or 0.5 with the
  flag off and imported invisible or half-transparent.

## [0.1.3] (2026-07-07)

### Fixed

- **Reader:** Face-material links on production models are exact. The
  material region is walked as the record sequence it is, replacing slot
  arithmetic that painted every face of a model with texture-placement
  holders or renderer dictionaries with the wrong material or none.

## [0.1.2] (2026-07-07)

### Fixed

- **Reader:** Records pinned on a single minimal-corpus instance broke
  on a 57 MB production model: typed attribute arrays are per-element
  typed; a `CImage` carries a layer pointer and a placement block and
  ends at its GUID; `CRelationship` is a full provenance record; a
  `CComponentDefinition` tail's provenance block is optional when a
  relationship carries it; `CDimensionLinear`'s tail is structural, not
  fixed; a `CConstructionLine` tail is 4 bytes, not 7. The continuous
  walk completes on that model with no desyncs.

## [0.1.1] (2026-07-06)

### Security

- **Reader:** A crafted `.skp` could crash or exhaust memory in the
  parser: a `CFace` loop count drove an allocation directly, NaN vertex
  coordinates panicked the outer-ring comparison, and the continuous
  walk pre-padded its store map from an unbounded file-controlled count.
  All three are bounded, with a regression test for the allocation
  guard.

## [0.1.0] (2026-07-06)

The first release: a clean-room specification and reader for the
SketchUp 2017 `.skp` format, with the evidence behind both.

### Added

- **Spec:** `docs/SKP_FORMAT.md`: the container and header, the MFC
  `CArchive` object layer with its single shared store map, the document
  layout, entity structure, the half-edge geometry kernel, components
  and transforms, materials and textures, the projective UV model, scale
  escalations and version scope. Every claim cites corpus evidence;
  single-instance findings are marked as candidates. `ksy/skp.ksy`
  parses the header and catalogues every decoded record type, and
  `scripts/verify.sh` checks it and the reference parser against the
  corpus.
- **SDK:** The `openskp` crate, a zero-dependency Rust reader: the
  `CArchive` tag protocol, the continuous single-archive walk with
  slot-base calibration, per-class body readers with tiered degradation,
  mesh materialisation with per-corner UVs, and world-space scene
  composition. Anomalies are recorded as diagnostics, never silent.
- **CLI:** `openskp id | model | json | mesh`: header identification for
  any SketchUp file, a model summary with diagnostics, and JSON output
  of the model and meshes.
- **C ABI:** `libopenskp`, a handle-based API declared in
  `include/openskp.h`, with JSON surfaces for any other language.
- **Corpus:** Minimal-pair `.skp` files authored in SketchUp 2017 with
  typed exact dimensions and their COLLADA exports as ground truth; the
  same box saved by SketchUp 2013 to 2016 and by a post-2017 release;
  and a full-scale home-theater benchmark with its export and entity
  statistics.
- **Tools:** The Python instruments the format was decoded with,
  standard library only, including the frozen reference parser that
  serves as the differential oracle.
- **Docs:** The SDK guide and the development retrospective and roadmap.

[Unreleased]: https://github.com/hew3d/skpwright/compare/v0.6.1...HEAD
[0.6.1]: https://github.com/hew3d/skpwright/compare/v0.6.0...v0.6.1
[0.6.0]: https://github.com/hew3d/skpwright/compare/v0.5.0...v0.6.0
[0.5.0]: https://github.com/hew3d/skpwright/compare/v0.4.1...v0.5.0
[0.4.1]: https://github.com/hew3d/skpwright/compare/v0.4.0...v0.4.1
[0.4.0]: https://github.com/hew3d/skpwright/compare/v0.3.0...v0.4.0
[0.3.0]: https://github.com/hew3d/skpwright/compare/v0.2.0...v0.3.0
[0.2.0]: https://github.com/hew3d/skpwright/compare/v0.1.4...v0.2.0
[0.1.4]: https://github.com/hew3d/skpwright/compare/v0.1.3...v0.1.4
[0.1.3]: https://github.com/hew3d/skpwright/compare/v0.1.2...v0.1.3
[0.1.2]: https://github.com/hew3d/skpwright/compare/v0.1.1...v0.1.2
[0.1.1]: https://github.com/hew3d/skpwright/compare/v0.1.0...v0.1.1
[0.1.0]: https://github.com/hew3d/skpwright/releases/tag/v0.1.0

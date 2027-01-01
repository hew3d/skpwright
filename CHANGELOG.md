# Changelog

Every version is published to crates.io as the `skpwright`, `skpwright-cli` and `skpwright-capi` crates, which share one version number. Versions up to 0.5.0 were published under the project's earlier name, as the `openskp`, `openskp-cli` and `openskp-capi` crates, and their entries below keep the names they shipped with. From 0.4.0 on, each version also has a page under [GitHub releases](https://github.com/hew3d/skpwright/releases).

A minor version (0.x.0) may change the public Rust API, the C ABI or the JSON output; the entry says so under **Breaking**, **Changed** or **Removed**.

## [Unreleased]

A model prints as a JSON document that loads back as the same model, and the C library, the npm package and the Python package have the whole Rust API. The version stays 0.11.0.

### Breaking

- The JSON of `Model::to_json`, `skpwright json`, `skpwright_model_json`, `toJson()` in JavaScript and `to_json()` in Python is a new document, and nothing of the old shape is kept. It has a schema number (`{"skpwright": {"schema": 1}}`). Lengths are in inches at full precision, where the old text had rounded meters. An element is named by an `"id"` label and referred to by it, where the old text used positions, names and persistent ids. Images and thumbnails are inside as base64, where the old text gave byte counts. The keys follow the Rust getters: `geometry` for `geometry_runs`, `scenes`, `source.container` with `"archive"` for `"zip"`, and no `features` object. A consumer of the old text has to be rewritten against `api/skpwright.schema.json`. `mesh_json` is unchanged.
- `Model::to_json` of a model changed through the API or built in code prints the model's state. It used to write the model as the latest release and print what that file read back as.
- Rust: the core crate depends on `serde_json`, with its `float_roundtrip` feature, beside `miniz_oxide`.
- C: the strings of `skpwright_model_json` and `skpwright_mesh_json` are valid until the next call that changes the model or frees it. They were valid until `skpwright_free`, when no call could change a model.
- JavaScript: a failure throws a `SkpwrightError`, a subclass of `Error`, with a `kind`. The messages are unchanged. `model.info` has `null` for `container` and `version` on a model that was not read from a file. The web build is 810 KB larger compressed, at 2.24 MB.
- Python: a `Model` can change. Calls that read one may still overlap across threads; a call that changes it while another call on it runs raises `RuntimeError`. `FileInfo.container` and `FileInfo.version` are `None` on a model that was not read from a file.

### Added

- Rust: `Model::from_json(text)` loads the document `to_json` prints and returns a `Loaded`: the model, the notes of what the load ignored, and `handle(label)` for the handle made for a label of the document. A file read, printed, loaded and written gives the bytes and the notes of the file read and written, which a test holds for every corpus file at its own release, at 2017 and at 2027. `from_json_with(text, &ReadOptions)` loads within limits. A document that does not fit the schema gives `ErrorKind::InvalidInput` with the place in it, as `/materials/0: the key "name" is missing`.
- Rust: `Model::to_json_with(&JsonOptions)`. `binary: false` prints each byte value as `{"omitted": <length>}`, a document for reading and comparing that does not load. `carried: false` leaves out the carried section.
- The JSON document holds the values a model carries from its file as one opaque string, `carried`, so a loaded model writes what the read model writes. The section is for the version of the library that wrote it and for the document's elements as written: a load ignores it once an element is added, removed, moved or relabelled, and says so in a note of the new kind `NoteKind::CarriedSectionIgnored`.
- A document can be written by hand. A missing key takes the value `Model::new` or the kind's `add_*` call gives, ids are given in document order, and the loader applies none of the rules of the `add_*` calls: `Model::validate` and a checked write report what is invalid.
- `api/skpwright.schema.json` is the JSON Schema of the document. It is in the npm package (`skpwright/skpwright.schema.json`), in the wheel and at the top level of the C archive, and the site serves it at `/skpwright.schema.json`.
- Command line: `skpwright build [--to <release>] [--force] <in.json> <out.skp>` writes the file of a JSON document. Its options come before the two files. `skpwright json` takes `--no-binary` and `--no-carried`.
- C: every stable call of the Rust API has a function, declared in the generated header `skpwright_api.h`, which `skpwright.h` includes: 675 functions to read, build, change, check and write a model and to print and load its JSON. A function returns 0 or 100 plus the number of a `skpwright_error_kind_t`; a handle is a struct per kind; a structured value and an options value are JSON text in the shape of the JSON document. `skpwright_last_error_kind`, `skpwright_string_free`, `skpwright_list_free`, `skpwright_id_format` and `skpwright_id_parse` are new. The 16 functions of the earlier header are unchanged.
- JavaScript: every stable call of the Rust API, under its name in camel case. `new Model()`, `Model.parse`, `Model.fromJson`, a class per kind of entity with its getters and setters, the `add`, `remove` and `move` calls, `validate()`, `toBytes(options)` with typed notes, `toJsonBytes()` and `toJsonWith(options)`. The declarations carry each call's description. The calls of the earlier package are unchanged.
- Python: every stable call of the Rust API, under its name. `Model()`, `Model.read`, `Model.parse`, `Model.from_json`, a class per kind of entity, `write(path, options)` and `to_bytes(options)` with typed notes, `to_json_bytes()` and `to_json_with(options)`. `skpwright.Error` has a `kind`. The package has type stubs with each call's description. The calls of the earlier package are unchanged.
- The functions, classes, declarations and one test per package are generated from one table of the Rust API, `api/surface.json`, by `skpwright-apigen`, a crate of the workspace that is not published. CI fails when the table or a generated file is stale (`docs/DEVELOPMENT.md`, "The API table and the generated files").
- `Document`, `repack`, `UvMap` with `Model::uv_map` and `uv_map_sized`, and the limit getters of `ReadOptions` have no form in the packages. `uv_at(face, side, material, point, size)` gives the texture coordinates of a point, and the read options are a plain value with `work` and `memory`. JavaScript has no `Model.read` and `Model.write`.
- Fuzzing: a fifth target, `json`, loads its input as a JSON document and then makes every read-side call.

- Rust: iteration order is part of the API and is held by a test over every corpus file. Every iterator gives its entities in the same order on every read of the same bytes. For a model as read, `definitions()`, `materials()`, `layers()`, `scenes()`, `styles()`, `instances(within)` and `images(within)` give the order of the file's own lists.
- Rust: `Model::is_cut_short()` is `true` when the whole-file read of a stream-container file ran out of data, as it does for a file that ends before its records do. A whole file with a damaged count or string length that reaches past the end of the data also gives `true`, and a cut file refused for another reason first gives `false`. It is always `false` for an archive-container file, which does not read when cut.
- Rust: `Model::uv_map_sized(face, side, [width, height])` is `uv_map` for a texture size the caller gives, in inches. A size that is zero, negative or not finite gives `None`.
- Rust: `header_version(bytes)` returns the version string of a SketchUp header, whatever follows it, and `None` for bytes that do not begin with one.
- Rust: `Model::move_image(id, to)` moves a placed image to another entity list. The image keeps its handle, its definition, its own name, paint, lock and identifier string, and its dictionaries, and a scene that hides it goes on hiding it. It keeps its persistent id unless something else that is not a vertex, in any list, has it too.
- Rust: a read is held to a work limit and a memory limit. `ReadOptions` sets them (`new`, `work`, `memory`, `work_limit`, `memory_limit`, `DEFAULT_WORK`, `DEFAULT_MEMORY`), and `Model::parse_with`, `Model::read_with`, `Document::parse_with`, `Document::read_with`, `inspect_with`, `verify_with` and `repack_with` take them. The plain forms use the defaults: 2^34 units of work, and 64 GiB of counted memory on a 64-bit target or 8 GiB on a 32-bit one, WebAssembly included. `limits()` and `set_limits` on `Model` and `Document` give and replace the limits a model keeps for `validate`, `mesh_json`, a checked write and `Document::model`. `docs/SDK.md` has a new section, "Hostile input".
- No file can make the library panic, overflow a stack of 1 MiB, or use work or memory past the limits of its read. The crate denies the operations that panic, five fuzz targets run the readers, the read-side calls, the edits and the writers, and each package runs a set of hostile files through its own surface. What the guarantee leaves out is listed in `docs/SDK.md`.
- Rust: `FindingKind::Unchecked`, the 22nd kind. `Model::validate` of a model whose check passes the work limit returns the findings so far and then one `Unchecked`.
- `.github/workflows/fuzz.yml` runs each fuzz target for 30 minutes a day. `fuzz/README.md` describes the targets and the campaign that precedes a release.
- Rust: a scene gives the persistent ids it stores for its hidden entities and its active section planes, in the stored order, including an id that no entity holds: `SceneRef::hidden_entity_persistent_ids()` and `active_section_plane_persistent_ids()`. `hidden_entities()` and `active_section_planes()` give one entity for each id, and more than one entity can hold an id. The C, JavaScript and Python packages have both calls.
- Rust: a model says whether its read may have lost or misplaced drawn content: `Model::read_lost_content()` is `true` when entities, definitions, placements, or the materials, layers and texture placement they use may be missing or wrong. A write does not restore what a read skipped, so check it before overwriting the file the model was read from. `read_in_part()` does not include it, and either call can be `true` while the other is `false`: a loss in the document settings, styles, scenes or environments counts in `read_in_part()` alone, and a fall back to the byte scan counts here alone. The C, JavaScript and Python packages have the call.
- Rust: `NoteKind::RenumberedPersistentId`, in the C, JavaScript and Python packages too. A write gives it when it stores another id in place of `u32::MAX`, and its subject is what held the id when exactly one face, material or other thing with a handle did.

### Changed

- **Breaking:** bytes that begin with a SketchUp header over a body of neither container no longer give `ErrorKind::NotSketchUp` from `inspect`, `Model::parse`, `Model::read` and `Document::parse`. They give `ErrorKind::Damaged` when the header's version names a release and `ErrorKind::UnsupportedRelease` when it names none, and the message holds the version. A stream-container file cut just after its header is such a file. Bytes with no header give `NotSketchUp` as before, and `verify` and `repack` return `NotSketchUp` for all three. The command-line tool's commands that read a model show the new messages; `verify` and `copy` say the file is not a SketchUp file, as before.
- An `ImageId` is a number over the whole model, as an `InstanceId` is, so that it survives `move_image`. The same bytes still give the same handles and `images(within)` gives the same order. The `Debug` text of an `ImageId` and the `Ord` of two in different entity lists differ from 0.11.0.
- **Breaking:** `Model::mesh_json` returns `Result<String, Error>`. It fails with `ErrorKind::Limit` when the scene or its text passes the model's limits. In the packages, C `skpwright_mesh_json` can return `NULL` for a valid handle with the error set, JavaScript `meshJson()` can throw and Python `mesh_json()` can raise. The command-line `mesh` exits 1 when the meshes cannot be produced.
- **Breaking:** a read past its work or memory limit fails with `ErrorKind::Limit`, with nothing partial. Of 8,521 real files measured outside the corpus, none is refused at the defaults; the nearest is 9.5 times under the memory limit and 14.8 times under the work limit.
- **Breaking:** a write that would repeat more than 256 MiB of values that many things share, such as one long name on a million placements, fails with `ErrorKind::Limit`. The largest real file measured repeats 635,891 bytes. `WriteOptions::unchecked()` does not lift it.
- **Breaking:** a checked write whose `validate` stops at the work limit fails with `ErrorKind::Limit`.
- **Breaking:** a writer refuses a value with more than 65 arrays nested in one another, with `ErrorKind::InvalidModel`, and `validate` reports it as `Unwritable`.
- **Breaking:** `add_section_plane` returns `ErrorKind::Limit` when no section plane name is left.
- A ZIP entry is bounded by the memory limit of the read. The fixed limit of 1 GiB an entry is gone, so archive files with a larger entry now read.
- A stream-container file's layer folders are read to 64 levels and 10,000 places, and the read reports what it left out with `Diagnostic::Skipped`.
- Command line: `validate` exits 1, and not 3, when the stopped check is its only finding, and says the model is not fully checked.
- Several views, editing calls and writer steps that took time in proportion to the square of a model's size now take time in proportion to its size. `docs/SDK.md`, "Hostile input", lists what is still slower than linear.
- An archive-container file reads faster: the 10.6 MB benchmark model takes about 12 percent less time.
- Under `unstable`: `RawModel::scene` and `RawModel::mesh_json` return a `Result`, and many low-level reader functions take a budget and return `Error`. Added: `RawModel::parse_with`, `StreamDocument::open_with`, `ArchiveDocument::open_with`, `records_with`, `inventory_with`, `costs` and `Costs`.

### Fixed

- A damaged older file read by the byte-scan fallback could hold recovered vertices, edges and faces that no call reached, and no diagnostic said so. The reader now places them. Geometry stored outside any definition joins the model's own entities. Geometry stored as a definition's that no definition of the file claims gets a new definition, `Component#1` and so on, placed once at the origin unless a placement in the file already names it. The position and the name are the reader's: the file's transform and name for that geometry are lost. The read records one `Diagnostic::Skipped` of the class `geometry with no owner, placed by the reader`, which makes `read_in_part()` true, and the `ReadInPart` note of a write says the geometry is written where the reader placed it.
- A 2021+ file that gives two definitions the same id was rewritten with the first definition's geometry in both. Each definition now keeps its own, and the read records `Diagnostic::UnusualValue` of the class `definition id used twice`.
- An older file that the whole-file read refuses and that lists a definition twice could read the definition listed before the repeat as empty. The second reader now ignores the repeated listing.
- Documentation: `move_instance` gives the placement a new persistent id where an entity of the destination list that is not a vertex already has its id. The documentation said the id was always kept. Every scene's hidden list that holds the old id then holds the new one beside it.
- Documentation: `Units::length_snap_length` is in inches, whatever the display unit. The reference documentation and the list of values that are not inches in `docs/SDK.md` said it was in the display unit, as the 0.10.0 entry below still does. No code converts the number, so no value changes. The specification (§16.12) lists the stored values of files in four display units, and the SketchUp web app's 1 mm preset stores 0.03937007874015748.
- `MaterialMut::set_texture_average` on a texture that is not colorized sets the second stored color too, keeping that color's alpha, as `set_color` does. It set the first alone, so the two calls gave the same accessors and different files.
- A stream-container file that the whole-file read refuses is read by a second reader. That reader gave no display settings below release 6, read them one byte late for releases 6 to 2016, read them by release 2017's layout for releases 2018 to 2020, gave a wrong "shadows shown" for 2019 and 2020, and found no scenes at any release but 2017. It now gives the display settings, the shadow settings, and each scene's camera, display settings and shadow settings as the whole-file read does. Where it cannot read the saved styles or tell which is current, it can lack the active style, the anti-aliased-textures setting and the view's watermarks, and where it cannot read the display settings it gives no shadow settings; each is reported. At a release other than 2017, or when the file's entities cannot be walked either, a scene read this way lacks its hidden entities, its hidden layers and its active section planes. From release 6 a scene read this way can lack its style name. The read reports each with a diagnostic. It also reports scenes it could not find. No file SketchUp saved is known to take this path.
- The `curves` count of `skpwright model` includes plain curves as well as arcs. It counted arcs only, so the template figure's 88 curves showed as 0.
- `verify` and `repack` of a file with 250 scenes nested in one another overflowed a stack of 512 KiB.
- A write of an archive whose central directory passes 4 GiB is refused. It was written with a truncated offset.
- A stream-container file labelled as a release past 2020 is read by the layouts of 2020.
- A material renamed in a model read from a 2021+ file with a physically based slot path passed `validate` and was then refused by a write at a stream release, as "outside its folder". The stream writer now follows slot paths before it checks.
- `move_instance` and `move_image` take the entity's carried flag bits and drawing bytes with it. A write counts them in the `CarriedValueReplaced` note while the entity is in another container, and writes them again when it is back in its list as read. A removal closes up the places of the values that stay. A file read and written without an edit is unchanged.
- A stream anchor whose way leads through a definition that places itself is written with the path through it once, and an archive anchor first reached past the depth limit is no longer lost.
- A section plane added after a rename is numbered past the highest `Section n`.
- A ring corner that names no vertex is a null UV pair in the model JSON.
- A damaged definition list in a 2021+ file could lose every definition with no diagnostic. The read now records `Diagnostic::Skipped` of the class `damaged pool 0x1770`.
- An unknown item in a 2021+ file's list of 3D polylines or radial dimensions was dropped with no diagnostic. The read now records `Diagnostic::Skipped` for it, as it does in the other entity lists, and counts it in the `unknown_records` of `Diagnostic::NewerRevision`.
- A scene's list of hidden entities or active section planes that is cut short in a 2021+ file gave the ids before the cut with no diagnostic. The read still gives those ids, and now records `Diagnostic::Skipped` of the class `scene hidden entities` or `scene active section planes`.
- A model whose greatest persistent id is close to `u32::MAX` writes a whole file at every release. A write at releases 2021 to 2027 stored each new id in five bytes, which no reader takes: the file read back with its layers, fonts, styles and most of its faces skipped. A write at 2019 and 2020 was refused. A file written this way by 0.11.0 or earlier is damaged; write it again from the original.
- A new persistent id is one past the greatest in the model until that would be `u32::MAX`, and then a free id below the greatest. `u32::MAX` is never given out, and no id the model holds changes. Which free id is taken is not specified.
- The next persistent id a written file declares is one past the greatest id written. With one new id needed at the top of the range, a file of releases 2017 to 2020 declared an id already in use.
- A model that holds the persistent id `u32::MAX` is written at every release. Every release refused it, releases 3 to 2016 included, which store no ids. At releases 2017 to 2027 what holds the id is written with a free id, every reference to it in the file is written with that id, and the write gives a `NoteKind::RenumberedPersistentId` note. The model in memory keeps `u32::MAX`.
- A call that adds an entity, `add_group`, `add_image`, `add_relationship` and `move_image` no longer return `ErrorKind::Limit` for want of a persistent id. They take a free id below the greatest.
- `Model::make_persistent_ids_unique` leaves no repeat when the ids are at the top of the range. It could give an entity `u32::MAX`, after which no release wrote the model, and with more repeats than ids left it stopped and left the rest.
- `Model::from_json` numbers the entities of a document that have no id in the same way: past the greatest id in the document, or with a free id below it once the next would be `u32::MAX`. A free id taken this way is never one that a raw reference names or that a layer or its color material has. It returned `ErrorKind::Limit` when the document held an id at the top of the range.
- A write counts both ids of a layer that a component definition stores in its own list, the layer's and its color material's, among the ids in use. It counted the first alone, so a new id could repeat the second.
- Reading a file of 2021 to 2027: a line style whose id is wider than four bytes is reported with `Diagnostic::Skipped`. It was left out with no diagnostic. Only the damaged files described above are known to hold one.

## [0.11.0] (2026-12-23)

`Model::validate` reports what SketchUp does with a model's content, and a write is checked against it. The library accepts what SketchUp accepts: `add_curve` takes an arc of any finite shape, and a named style takes the default section fill. Each reported effect rests on a probe file opened in SketchUp Make 2017 or the SketchUp web app; the files' hashes and results are in `probes/`, and `docs/SKP_FORMAT.md` §17 states the findings. A write can now fail where 0.10.0 wrote a file: read **Changed** before upgrading.

A file read and written at its own release keeps the values listed under **Fixed**, and what a write cannot keep is counted in a typed note. A census of the corpus compares every file with its rewrite, leaf by leaf, and fails on a difference that no note counts (`docs/DEVELOPMENT.md`, "The census"). **Known limits** lists what is still lost without a note.

### Added

- Rust: `Model::validate()` returns a `Vec<Finding>`, in a fixed order, and changes nothing. A `Finding` has a `kind` (`FindingKind`), a `subject` (`Subject`: the model, an `OwnerId`, or an entity of an entity list), the effect in each container (`in_stream`, `in_archive`) and a `message` with the measure. `Finding::effect(release)` picks the effect for a release.
- Rust: `Effect` is `Kept`, `Altered`, `Refused` or `NotObserved`: SketchUp's save still holds the condition, SketchUp changed or dropped it, SketchUp did not open the file or crashed, or SketchUp was not shown it.
- Rust: `FindingKind` has twenty-one kinds: `NonPlanarFace`, `SelfCrossingLoop`, `HoleOutsideFace`, `DuplicateFace`, `ShortEdge`, `ZeroLengthEdge`, `CoincidentVertices`, `FaceWithoutArea`, `NormalDisagrees`, `OpenLoop`, `NonFiniteValue`, `SingularTransform`, `SelfPlacement`, `NameCharacters`, `DuplicateName`, `TextureWithoutSize`, `ZeroDirection`, `ArcOffChain`, `ArcNotCircular`, `ArcRadiusMismatch` and `Unwritable`. `FindingKind::ALL` lists them and `describe()` names each in the plural. The table of effects is in `docs/SDK.md`, "Check a model against SketchUp".
- Rust: `WriteOptions::unchecked()` writes without the check.
- Rust: setters for values that had a getter and no setter. `SceneMut::set_saved` sets the word `SceneRef::saved` returns. `Model::set_current_style` sets or removes the current-settings style record. `MaterialMut::set_colorized`, `set_texture_average` and `set_color_alpha` set a textured material's colorized flag, the average color of its image and the alpha of its color. `Model::set_procedure_kind_description` sets a procedure kind's description. `DefinitionMut::set_point` sets the point a stream-container file stores with a definition.
- Command line: `skpwright validate <file>` prints one line per finding and exits 3 when a finding is `Altered` or `Refused` in either container. `convert` takes `--unchecked`.
- `probes/`: a manifest of the 104 probe files, with what each SketchUp did, and the 42 saves of SketchUp's that show a change. `cargo run --release -p skpwright --features unstable --example probes -- write <dir>` writes the probe files.
- Specification: §17, "What SketchUp does with an invalid model".
- `corpus/truth`: what SketchUp Make 2017 reports about each of 313 stream-container corpus files, as one content dump per file. The test `read_truth` compares every value a dump holds with the public getter that gives it, and 217 conversions of those files with the dump of the original. `crates/skpwright/tests/read_truth_coverage.txt` lists each public getter as checked or not, with the reason: 421 of its 819 lines are checked. `docs/UNDECODED.md` gains the 79 values SketchUp reports that no getter gives. The changes this comparison led to are under **Changed**; seven mismatches whose rule is not proven are listed in `corpus/truth/README.md`.
- Rust: a `Note` has a kind, a count and a subject. `Note::kind()` returns a `NoteKind`: `ReleaseLacks(Capability)`, `ReleaseLacksFeature(Feature)`, `SketchUpAlters(FindingKind)`, `CarriedValueReplaced(CarriedFamily)` or one of 58 kinds without a payload. `count()` is the number of things lost where the message gives one, and `subject()` the one owner the note is about. `NoteKind::ALL`, `CarriedFamily::ALL` and `describe()` list and name them. The message text of the existing notes is unchanged, except that the note for texture placements a release does not store counts placements, on faces and edges, and not faces.
- Rust: `CarriedFamily` names the 18 families of values a model carries from the file it was read from. A write gives one `CarriedValueReplaced` note per family whose values are not in the written file as read, with the count. `NoteKind::StyleSettings` also covers the display settings the writer does not write to a saved style, such as the fog distances: set on a saved style they are not written, and the note counts the styles.
- Rust: `NoteKind::ReadInPart` and `UnreadRecords`. A write of a model whose read lost something adds one `ReadInPart` note with the number of diagnostics behind `Model::read_in_part()`, and one `UnreadRecords` note with the number of records and archive entries the reader did not know.
- Rust: `Model::relationships(within)` gives the pairs of entities a container ties together and `Model::add_relationship` adds one. What a relationship means is not decoded.
- Rust: `SceneRef::stream_flags()` and `SceneMut::set_stream_flags`, the flags of a scene of a stream-container file of 2017 or earlier past the seven shared properties. `Model::style_modified()` and `set_style_modified`, the flag that says the current settings differ from the active style, held by every release that has styles.
- Rust: `ImageRef::name`, `material`, `locked` and `guid`, with `ImageMut::set_name`, `set_material` and `set_locked`. Both readers dropped the four values of a placed image and both writers gave every image a new identifier.
- An archive-container file can hold records and archive entries the reader does not know. A record at file level (a child of the top record of `model.dat` or of `meta/meta.dat`, or of a settings section) and an entry whose name fits no known pattern are carried and written back, after the known content of their parent, at the file's own build and at a build of a higher model revision. Another target leaves them out with a note. The web app opened a file with each kind and dropped it on download (`probes/`, kind `Unrecognized`; specification §17.7).
- `docs/UNDECODED.md`: a generated ledger of every value Skpwright carries or drops without understanding it, with the number of corpus files and occurrences and two example files per row. Command line: `skpwright verify --undecoded <file>` prints the rows one file contributes.
- A value a file holds where the writers write a constant is kept. The 84 records and XML values of the archive container and the 53 fields of the stream container that Skpwright writes as constants are listed in one table. A file with another value in one of them reads with `Diagnostic::UnusualValue`, which gives the class, the place and the count, and does not mark the model as read in part. A write to the same container keeps the value while its owner is as read: the scene, material, layer, style or definition itself, or, for a value of an entity, every entity of that kind in the same group or component. A write that cannot keep it, because the owner changed or the target has no place for it, adds a `CarriedValueReplaced(CarriedFamily::Constant)` note with the count. A value whose owner was removed goes with it and is not counted. A write to the other container never keeps one.
- Some constants are not kept: one that names another object, most that follow from a value the model holds, the type and the texture flag of a layer's textured material, a string that is not valid UTF-16, and the differing values of two watermark records that are written as one. A file with another value there reads with `Diagnostic::Skipped`, and a write counts it in the `UnreadRecords` note.
- The undecoded records of the display settings are kept under the same rule in both containers. A file that holds another value in one of them no longer reads in part.
- The reader takes a scene preview stored inline in its record (`0x2135`), a form the web app writes.
- Rust: a face and an edge hold a list of texture placements. `FaceRef::textures()` and `EdgeRef::textures()` return the list in file order, and `FaceRef::texture()` is its first. `FaceMut::set_textures` and `EdgeMut::set_textures` store a list as given; `FaceMut::set_texture(Some(..))` replaces the first placement and leaves the others, and `set_texture(None)` removes them all. Both readers read every placement and both writers write them. Real files hold up to four on a face and up to five on an edge; which one SketchUp applies, and what a placement on an edge does, is not established.
- `Model::validate` checks every placement of a face and of an edge for `NonFiniteValue`. It checked a face's first.
- The build table has a row for each of seven desktop builds of 2026, `{26.0.248}` to `{26.2.243}`, measured on 92 confirmed saves outside the corpus. A model is written at one only when it was read from a file of that build; any other model written at `Release::R2026` is `{26.2.0}`, as before.
- `corpus/2017` has three more authored files, each the committed witness of a value a rewrite keeps: `print-scale.skp` (the `Print.*` pairs of `NamedOptions`), `component-glued.skp` (a relationship of the model's own list) and `watermark-times.skp` (two watermarks of one image that differ in load time). They have no 2026 twin.
- A texture placement with more than four pins on a side, written to a stream-container file, keeps the first four, and the write adds a `NoteKind::TexturePins` note that counts the pins left out. `set_textures` accepts such a placement.
- `corpus/real-files.sha256` pins 44 files outside the corpus that witness a rule no committed file shows, and `corpus/saves-2026.sha256` the 92 confirmed saves of 2026. Opt-in tests read both from a local collection, and an opt-in census compares every file of a directory with its rewrite, one file per process.
- Specification: what real files hold beyond the corpus, each rule marked as a candidate with the number of files that show it, in the sections of the records concerned, and §18, "Real files beyond the corpus", which lists what a rewrite does not keep.

### Changed

- **Breaking:** a write is checked. `Model::write`, `Model::to_bytes` and `Document::from_model` run `validate` first. A finding that is `Refused` for the target release fails the write with `ErrorKind::InvalidModel` and the message "SketchUp does not open a file with this: ...". Two conditions are refused, in both containers: a NaN or infinite coordinate of a vertex an edge uses, and a definition that places itself. A finding that is `Altered` adds one note per kind after the writer's notes. `WriteOptions::unchecked()` skips this check and nothing else: the writer changes listed below still apply. `Model::to_json`, `Model::mesh_json`, `Document::to_bytes`, `Document::write`, `repack` and the `unstable` raw writes are not checked.
- **Breaking:** the C ABI, the npm package, the Python package and `skpwright convert` write through the checked path. The C ABI and the two packages have no unchecked write; `convert` has `--unchecked`. A conversion can return an error, and can return notes, where 0.10.0 did neither.
- **Breaking:** `add_curve` refuses an arc only for a number that is not finite. In 0.10.0 it returned `InvalidInput` for an arc that was not circular, whose radius was not the length of its x axis, or that started more than 1e-6 inch from an end of its chain. Such an arc is now stored as given and reported by `validate`.
- `add_curve` chooses where an arc's chain starts: for an open chain, the free end whose parameter on the arc is nearer the start angle; for a closed chain, the vertex nearest the start angle. A circular arc that starts on its chain is built as before.
- **Breaking:** `add_style` and `StyleMut::set_settings` accept a style with `default_section_fill_style` on. 0.10.0 returned `InvalidInput`. A stream-container file keeps the value; an archive-container file writes it off in a named style, with a note.
- A definition that places itself is written to a stream-container file. 0.10.0 left the instance out with a note. Both SketchUps crash on such a file, so the checked write refuses the model in both containers.
- A model built in code, or read from an archive-container file, has its active style written to an archive-container file with the style's own settings. 0.10.0 wrote the model's display settings into the active style of every model not read from an archive-container file. A model read from a stream-container file keeps that rule, which is what SketchUp's own conversion stores.
- The archive writer turns a face's loop that is wound against the stored normal, as the stream writer does. The two containers now hold the same face for such a model. A loop read from a file of either container is written as the file holds it, against its normal or not, while the loop and its own edges are as read; `validate` reports such an outer loop as `NormalDisagrees`.
- The stream reader gives a face's loops as the file stores them, as the archive reader does. It turned a loop that ran against the face's normal. No file of the corpus holds one.
- A scene whose saved word holds the hidden-geometry bit, the environment bit and no other bit above 64 is written to an archive-container file with all three hidden bits. 0.10.0 split the hidden bit only for a word below 128.
- `SceneRef::hidden_entities` and `active_section_planes` name one entity for a persistent id that two entities share: the model's own, else a definition's. 0.10.0 listed both.
- Both writers add a note when they replace a camera's up vector that is not finite.
- A stream-container write adds a note counting the arcs whose radius is not the length of their x axis. The container stores no radius, and it is left out.
- An archive-container write adds a note counting the colorized textures whose color has an alpha other than 255. `material.xml` does not hold that alpha, and it is left out.
- An archive-container write adds a note when it changes the name of the current-settings record. The name is the record's folder in the archive, so one that the active style's folder already has, or that holds a character a folder name cannot, is written changed (`Look` as `Look1`).
- **Breaking:** a model read from a file of 2021 to 2027 and written at that file's release is written as the file's own build, with its version label and layout, not as the build the release names. A file of `{24.0.553}` written with `Release::R2024` was `{24.0.594}` and is now `{24.0.553}`. This changes the bytes of such a write of every third-party save, and the values a file holds at its own build alone are kept instead of left out with a note. A build the table does not list takes the layout of the nearest listed build of its release and keeps its label and save history. A model built in code, and a write at any other release, is unchanged.
- **Breaking:** `MaterialRef::texture_average()` of a textured material that is not colorized is the average of its image, the first of the two colors a file stores. `color()` is the same value, alpha included, which is what SketchUp reports for the material. In 0.10.0 `texture_average()` gave the second stored color, which can differ from the first by rounding and in its alpha. `MaterialMut::set_color` and `set_texture_average` on such a texture set both stored colors, and `Document::set_material_color` on one in a file of 2021 or later sets `avgColor` too. No getter gives the second color, so a model rebuilt through the public API does not keep it; a file read and written does. A texture that stores no average reads its second color as `color()`. A stream-container write of a textured material without its image stores `color()` as the solid color. Solid materials and colorized textures are unchanged.
- **Breaking:** `FaceRef::holes` gives each hole clockwise about the face normal, as the file stores it and as SketchUp reports it. It gave holes counter-clockwise. `Model::add_face` takes a hole in either direction and keeps it clockwise, `recompute_normal` turns the holes clockwise about the new normal, and the rings of `mesh_json` and of the `unstable` `MeshFace` change the same way. Outer loops are unchanged.
- **Breaking:** `CurveRef::edges` gives a curve's members in chain order from the curve's first end, as SketchUp reports them, and gives the same order for a stream-container file and its conversion. It gave file order, which differed between the two. `Model::edges` still gives file order.
- An archive-container write of a curve that carries no first and last edge names the pair SketchUp's own conversions store: for a plain open curve the ends of the chain reached from the member stored first, for an arc the edges at its start and end angle. The writer ordered the chain by the direction of its edges and named another pair for a curve whose edges run both ways, 250 of the 11,225 curves of the converted corpus files. An arc whose start angle falls inside its open chain is written with the chain's ends.
- A camera's eye, target and parallel height, the axes origin, a pushpin leader's offset, a definition's point, a guide, a guide point, an anchor, a dimension's offset, an arc's center, axes and radius, a polyline's points, a font's height, the fog's distances and a snap's position read as the inches the file stores and are written back as those. They were converted through meters, which moved some values by one unit in the last place, on read and in a rewritten file. A getter of one of them can differ from 0.10.0 in its last bit.
- A watermark's load time is written as the file stores it. A stored 0 was replaced by the time of writing, and the watermark record of a 2021+ file took the time of the first style that lists the image. A new image without a time still has the time of writing.
- A file of release 3 or 4 reads an endpoints length of 5, and a dimension of releases 3 to 5 an arrow of 1, the values SketchUp gives for a file that stores neither. They read as 7 and 0. A write for release 3 or 4 notes an endpoints length other than 5, the 7 of a new model included, and a write for releases 3 to 5 notes a dimension arrow other than 1.
- **Breaking:** `SceneRef::saved()` holds the seven properties both containers share and the archive container's bits above them. The flags a stream scene of 2017 or earlier holds above the seven moved to `stream_flags()`. An archive-container write leaves them out with one note.
- **Breaking:** a read of an archive-container file takes each current display setting that has a style item from the current-settings document, which is the value SketchUp displays, where the document and the display record disagree. Eight committed saves hold the two apart (specification §16.14). The record's value is written back while the settings are as read.
- A write gives notes it did not give: one `CarriedValueReplaced` note per family of carried values that the target has no place for or whose owner changed. Converting `corpus/2024/startup_seed.skp` to 2026 reports two display records. Code that compares the list of notes with a fixed one must allow for them.
- Both writers keep the order of a container's entities as read. They wrote edges, then faces, then instances, then annotations, so every rewrite reordered the list.
- Both readers and both writers keep the persistent ids of materials, layers, saved styles, scenes, definitions, fonts, layer folders, line styles, matched photos, watermark images, environments and hatch patterns. An id two objects share goes to one owner by a fixed rule, in both containers.
- A stream write for releases 2018 to 2020 holds what every save of those releases holds: option sets of version 3 with an empty `PrintOptions`, a definition's own layer record with the opacity 0.5, items 4007, 7015 and 7016 in every style, and numbered section planes for a model read from an earlier release.
- Both writers derive the unused opacity of a layer's color the same way where none is stored: 0 for `Layer0` and 0.5 for any other layer. The archive writer wrote 0 for every layer.
- The archive writer derives a material's folder as SketchUp's saves hold it: a collision is numbered `_1`, `_2`, and the name is cut at 58 characters, or 60 for a layer's color material. A folder read from a file is kept while the owner's name is as read.
- A solid material's color alpha is written to a stream-container file as the model holds it, not worked out from the opacity.
- Both writers give a textured material without an applied size one inch by one, and refuse a model when a write needs a persistent id past the last one.
- `Diagnostic::NewerRevision::unknown_records` counts carried and skipped records together. A display-settings constant that holds another value, and an archive entry in a known folder that nothing names, are each a `Diagnostic::Skipped`.
- **Breaking** for callers of the `unstable` feature: `raw::MeshFace::texture` is replaced by `textures`, a boxed slice that is empty for a face with no placement. `RawModel::edge_textures` holds the placements of edges, and `Owner` is `Ord`.
- The stream reader takes a face's outer loop from the flag the file stores: the flagged loop is the outer one when exactly one loop has the flag, and area decides otherwise. In 14 files outside the corpus the outer loop and a hole were traded.
- Both readers read a face whose loop has two edge uses, and the stream reader one whose loop runs out and back along one edge. Each face was left out. `Model::to_json` and `mesh_json` hold the recovered faces. `validate` reports a loop without area as `FaceWithoutArea`. Both writers write a loop that uses one edge twice, in either direction, and a loop that uses an edge of no length twice. They refused both.
- The archive reader reads a loop whose edge uses do not chain by their direction bytes through the vertices they share, as the stream reader does. It gave such a loop a ring with a vertex twice in a row, and `validate` and a write refused the model with "has no edge between vertices". The edge uses of a loop whose corners do not give them are kept in both containers and through a conversion from one to the other, edge for edge and direction for direction, while the loop and its own edges are as read: an edit elsewhere in the container, or of another loop of the face, leaves them. A conversion replaced them and counted them in a note. A loop that does not close, its uses sharing no vertices to chain by, is kept the same way. A write refused a model read from an archive-container file that holds one. The stream reader left the face out, and now keeps a loop of three or more uses with the ring the archive reader gives. `validate` reports each such loop as `OpenLoop`. Once the loop or one of its edges is edited or removed, a write leaves the face out and counts it in a `CarriedValueReplaced(UndecodedField)` note; the model keeps the face. A loop built in code that does not close is refused, as in 0.10.0.
- A text or a dimension of a stream file belongs to the entity list its record is in. Where two annotations shared a persistent id, one was read into the other's definition.
- `Model::units()` of a stream file is read from the `UnitsOptions` set alone. Nine files outside the corpus repeat a unit key in `NamedOptions` with another value and read differently.
- `Model::relationships(Entities::Root)` is filled from a stream file. `Model::active_section_plane` answers for a definition of a stream file, and a write to the archive container stores it. `set_active_section_plane(within, None)` clears an active plane whose persistent id is 0.
- New diagnostics. A face with no loop, or with a loop of fewer than three uses that does not close, is a `Skipped` of class `face` in a stream file as in an archive file. A stream edge whose ends do not resolve is one of class `edge`, a placement record of an edge that does not read one of class `edge texture`, and a value the reader does not keep in an edge's placement or a face's second one of class `undecoded placement`. The dictionaries of a layer color's material and a watermark's background byte that disagrees with its list are kept and reported as `UnusualValue`; such dictionaries made a file read in part.
- A stream write to a release other than the one read, or to the archive container, adds a `CarriedValueReplaced(OptionSet)` note when the file held option sets or pairs the target is not given. The note counts sets.
- A model read from a desktop build of 2026 and written at release 2026 is written as that build, with its label, meta values and history numbers, not as `{26.2.0}`.
- The `compare` example accepts a file that reads with an `UnusualValue` under `--saved`.

### Fixed

- A read and a write at the file's own release no longer lose, in either container: a scene's thumbnail flag; a material's stored transparency and a layer color's opacity, flag and promo state; a full circle stored with equal angles, bit for bit (a start of 0.0 and an end of -0.0 were both written 0.0) and in the arc of a radial dimension too, and an arc's plane offset. A stream-container file keeps its loops' convexity bytes, a definition's own layer record and undecoded body bytes, a guide line's tail, a saved style's items and the current style's. An archive-container file keeps a curve's first and last edge, the color of a texture that is not colorized beside its average, its container flags and boxes, a face's undecoded flag bit, a text's `0x55fe`, the display records `0x7384` and `0x7387`, meta `0x77`, the dimension word `0x5fc5`, the GUID of the current-settings record and the entry name of a definition thumbnail.
- A stream-container write of a Match Photo model names the current view's photo, the selected scene's. It wrote a null pointer.
- A text attached where two edges meet keeps its second edge when read from a stream-container file.
- The archive writer resolves an annotation's anchor within the annotation's own container. A persistent id used in several containers could name the wrong entity.
- A scene thumbnail that is not a PNG is left out of an archive-container file with the scene's flag at 1. The flag was written 0.
- A stream-container write of a saved style that the writer derives (added, edited or read from an archive-container file) writes `edges_mode` to its item 1000. It wrote 0 or 1.
- A set modified flag written for releases 3 to 5, which hold no style, is noted. A stream scene flag above `0xFFF` that a newer scene word cannot hold is counted in the note.
- Rust: `current_style()` of a model read from the 2021+ container is `None` when the file's record is the plain copy of the active style, whether the modified flag is set or not. `style_modified()` holds the flag, `features_used()` lists it and every release with styles holds it.
- The stream writer writes an arc as one chain when its angles are not those of its edges: where ordering the member edges by parameter gives no directed chain and the model's own order is one, the model's order is kept.
- A face loop that bounds no area, such as a hole on collinear points, is written as the model holds it and reads back with the same winding. The stream writer could turn such a ring on the sign of a sum that was rounding noise.
- The flag that says the current settings differ from the active style no longer counts the active style's default section fill style, which an archive-container file never stores in a named style.
- A rewrite of a stream file at its own release no longer loses: the second and later texture placements of a face and every placement of an edge; an edge without ends and an edge that no entity list names; the pairs of `NamedOptions`, an `AxisOptions` set, and whether `PrintOptions` is present; the relationships of the model's own list; a watermark that differs from another in its load time alone; the instance path of an anchor that names no entity; a camera's up vector that leans into its line of sight; a scene word of 2018 to 2020 without the bits the writer derives; the name, GUID and strokes of the current-settings record where they are not the active style's; a definition's persistent id that another object holds too; a definition's layer with its ids, its name, a null active layer or an empty list; the 179-byte display block of the early build of release 7; and the stored background byte of a watermark. Two faces with the same vertices and plane no longer take each other's stored plane and loop bytes.
- A rewrite of a file of 2021 to 2027 at its own build no longer loses: a face's second placement and an edge's placement; a face's flag bit `0x40` at the desktop builds of 2026; meta `0x70`; the items a style document holds or lacks against its build, while the style is as read; the option sets the file held, an empty `PrintOptions` included, and their order; the dictionaries of a layer color's material; an empty style description beside a description record with text; and a model thumbnail or preview that is a JPEG, which was replaced by a placeholder outside the builds of 2025.
- A rewrite of a file of 2021 to 2027 at its own build keeps more of what the file holds, each while its owner is as read: the history numbers of every desktop build; a scene's thumbnail flag beside a thumbnail; the image mark of a material that no placed image has; the `file_name` of a texture's image where it differs from the texture name; and the absence of a container's `0x139e`, a definition's `0x1585` and a dimension's font.
- A rewrite of a stream file at its own release keeps the 8-bit form of its strings, where every character fits a byte, and the definitions that a definition's own space lists. A value that cannot be kept is counted in a `CarriedValueReplaced(UndecodedField)` note.
- A rewrite of a stream file at its own release keeps values that real files hold where the writer wrote its own: the second tail byte of a text, the drawing base of the model's space and of a definition's, with the material a definition's names, the tail count of releases 2018 to 2020, the third byte of a texture, a layer's internal name, a null view photo beside a selected scene with a photo, and a JPEG quality above 100. Each is kept while its owner is as read. The tail count goes by the section planes: after an edit of them the writer's own count is written, with a note.
- The stream writer writes two images as one object only when their bytes, subtype and quality are all equal. It compared the bytes alone, so one JPEG held at two qualities lost one of them. Records that are equal in all three and separate in the file read stay separate. A material that shares its image keeps the image's quality in its own right: it outlives the material that holds the image, and an archive-container file stores it, where the writer stored 70. The benchmark model written for 2026 now holds the qualities of SketchUp's own save of it.
- An image's subtype is kept while the image is as read. The writer took it from the image's first bytes, and wrote an image it did not know as a JPEG with a quality.
- A GIF is known by its signature. `add_textured_material` and `set_texture` take one. A stream-container file stores it as subtype 5 without a quality, as one file outside the corpus does; an archive-container file holds it as it holds a JPEG, in an entry whose name ends in `.jpg` whatever the texture name ends in, with a quality of 70 where none was read.
- An image whose first bytes tell no known format is still written as a JPEG of quality 70 where no subtype was read, and `NoteKind::UnknownImageFormat` counts such images.
- An active section plane with persistent id 0 stays active through a rewrite of a stream file while the section planes of its container, the model or the definition, are as read: their number, their order and each plane's values, the persistent id aside. An edit of the container's geometry or of another container keeps it.
- The stream writer counts the persistent id of a definition's own layer when it states the next id to give out. An entity added to a rewritten file could take an id the file already held.
- A write to a stream release without attribute containers counts the texture placements it leaves out, on faces and on edges. It counted faces.
- The archive reader gave a definition whose preview record names no image the preview of another definition, where the entry the other's record names is called after the first. Such a definition has no thumbnail. An entry is looked up by a definition's name only when the definition has no preview record, and only when no other record names the entry.
- A rewrite of a stream file at its own release keeps watermark records apart that are equal in every value, and the persistent id of each record where several have one name and image, a stored 0 included. The writer made one object of equal records, and gave the ids after the first as 0.
- A watermark image that a style document names with a path beginning `./` is read from the style's folder. It was not found, and a write left the watermark out of the style's list.
- An archive-container write notes a watermark it leaves out because the model holds no image for it, with `NoteKind::WatermarkWithoutImage`, as a stream-container write does.
- A rewrite of a file of 2021 to 2027 keeps an attribute record that holds no dictionary, while its owner has none.

### Known limits

- The writer does not yet write `edge_type` (style item 1001) or `dashes` (style item 1016) to a saved style. An edit to either on a saved style is lost, with a `StyleSettings` note.
- Some bytes of a written file come from neither the model nor the file it was read from, and a file that differs there loses the difference with no note: the fields of the ZIP headers and the order of the archive entries, the header's magic and version strings, the values the build table sets for the target release, the prefix and indentation of a dictionary's XML, and the style items written for every style. The header of `docs/UNDECODED.md` lists them.
- A value kept for an entity is dropped when an entity of its kind in the same group or component is added, removed or edited. The note counts it while an entity of that kind is still there.
- A record of fixed length is read with no check of its length.
- A carried record that the reader does not know may name an object by its id. A write that gives an id read from the file a new value leaves such records out and counts them; removing the object they name cannot be detected.
- When an owner or a section of an archive-container file fails to read, its whole folder is left out of the check for unknown entries.
- A saved style's `settings` hold display settings that the writer does not write. They are noted. `fog_uses_background` set on a saved style is never noted: both of its values are a default.
- A layer whose stored opacity is not a number loses its flag and promo state with no note.
- Two entities that cannot be told apart share one carried value: circles that share a persistent id, and, in a release without persistent ids, circles with the same center, radius and normal. A watermark is identified by its name and image, so two with the same of both share their carried values, but for the record and the persistent id a stream file gives each, and a renamed watermark loses its.
- A definition that places itself, or definitions nested more than 64 deep, are not walked alike by the two writers. `validate` reports the first.
- A scene thumbnail that is not a PNG can be set and is written to a stream-container file only. `validate` has no finding for it.
- Turning `set_colorized` on replaces the second stored color of a texture with its average, so turning it off again does not bring the second color back. The accessors report the same values before and after.
- Reading `corpus/third-party/theater-2026.skp` takes about 9.9% longer than before the values of faces, texts and containers were kept.
- Writing a file whose uncatalogued ZIP entries share their data copies the data once per name.
- Opening a file whose uncatalogued ZIP entries share their data takes time proportional to the number of names times the number of entries.
- Watermark elements of a style document that say the same are read as one, and a write holds one, with no note.
- Faces with the same vertices, normal and persistent id are told apart by their order in the model. After one of them is removed, the later ones can take each other's carried values, the edge uses of their loops aside.
- Which texture placement SketchUp applies where a face holds several is not known, and neither is what a placement on an edge does. `uv_map`, `Model::to_json`, the C ABI and the JavaScript and Python packages use a face's first placement and do not give the others or an edge's.
- The place of a placement among the dictionaries of its holder is not kept: placements are written after the dictionaries. A stream file stores at most four pins a side; `NoteKind::TexturePins` counts those a write leaves out.
- A face stored with no loop is not written back. A definition listed inside another definition's list is written in the model's list. An edge that no entity list names is listed once an edge of its container is edited, and an edge without ends is left out then, and out of every archive-container file. What SketchUp does with either edge is not observed.
- The `Print.*` pairs of `NamedOptions` and an `AxisOptions` set are kept at the stream release they were read from and nowhere else. They are not moved into the `NamedOptions` of an archive-container file, though saves of that container hold such pairs.
- A definition's layer list of two or more layers, or one whose layer has an attribute container or a line style, is replaced by the writer's own, with a note.
- A file of a build the table does not list and no confirmed save shows (`{21.0.0}`, `{21.0.394}`, `{24.0.598}`, `{26.0.433}`, `{26.1.0}`, `{27.0.277}`) is written at the nearest listed build of its release, so its meta values and the records that build adds can differ from the file's.
- A loop in the archive container that has two edge uses, or whose edge uses do not chain by their direction bytes, is read by a rule no file SketchUp saved witnesses. No file seen holds a loop that does not close, and what SketchUp does with one is not observed.
- Skpwright keeps a loop that encloses no area and SketchUp drops it on open. The web app dropped two such loops, one of two uses and one whose uses do not chain, from an archive-container file and from the stream-container file they came from.
- A loop written from its vertices names the first edge between each two of them. Of two edges that join the same two vertices the second is never named, and two different edges of no length at one vertex, in one ring, lose which edge each use named on a stream-container write.
- No image is rendered. A stored thumbnail or preview is kept while the image is as read, so an edited model is written with the picture of the model as it was read.

## [0.10.0] (2026-12-22)

`Model` has a new Rust API: no public field, a typed handle for every entity, one unit, and calls to add, remove and change everything the reader produces. A handle stays valid until its entity is removed, and no call leaves a reference to something that is gone. This release breaks every Rust caller that reads a field of `Model`; the tables under **Migrating from 0.9.0** give the call for each field. The struct of 0.9.0 is kept, unchanged, as `unstable::raw::RawModel`. A file read and written back at a named release is byte for byte what 0.9.0 writes. The command-line tool, the C ABI, the JSON output, the npm package and the Python package behave as in 0.9.0.

0.9.0 was not published, so this release also carries its changes, listed under 0.9.0 below. A caller moving from 0.8.0 applies **Migrating from 0.8.0** first, then **Migrating from 0.9.0**. The command-line tool, the C ABI, the npm package and the Python package behave as in 0.8.0, and every file of the corpus converts to the same content as with 0.8.0.

### Added

- Rust: Handles, one type per kind of entity: `MaterialId`, `LayerId`, `LayerFolderId`, `DefinitionId`, `InstanceId`, `ImageId`, `VertexId`, `EdgeId`, `FaceId`, `CurveId`, `SectionPlaneId`, `GuidePointId`, `PolylineId`, `GuideId`, `TextId`, `DimensionId`, `RadialDimensionId`, `SceneId`, `StyleId`, `FontId`, `WatermarkId`, `ClassificationId`, `HatchPatternId`, `EnvironmentId`, `SnapId` and `ProcedureId`. `EntityId` covers the handles of an entity list and `OwnerId` everything that can own attribute dictionaries. `Entities::Root` and `Entities::Definition(id)` name the two kinds of entity list.
- Rust: For each kind, an iterator of handles in file order (`materials()`, `faces(within)`), a view by handle with one accessor per property (`material(id)` gives a `MaterialRef`), an `add_` call, a mutator with one setter per property (`material_mut(id)` gives a `MaterialMut`) and a `remove_` call.
- Rust: `Model::new()` makes an empty model. `add_face` and `add_edge` take points in inches, weld them to the vertices at the same place and create the missing edges; `add_curve` joins edges into a curve or an arc. `FaceMut::reverse`, `recompute_normal` and `Model::set_point` change geometry that exists.
- Rust: Removal clears or removes whatever referred to the removed entity; the table is in `docs/SDK.md`, "Remove and move". `retain_faces` and `retain_edges` remove many in one pass. `clear`, `move_instance`, `remove_unused_materials`, `remove_unused_layers`, `remove_unplaced_groups` and `make_persistent_ids_unique` complete the set.
- Rust: `Model::walk(limit)` visits the placement tree without recursion and gives each placement's path and transform to the root. `placement_count`, `effective_material`, `layers_visible` and `uv_map` answer the questions the tree raises. They work on a model built or changed in code, which `scene()` of 0.9.0 did not.
- Rust: `Color` and `Transform`, and value structs in inches: `Camera`, `Axes`, `CurveArc`, `TextDefaults`, `DimensionDefaults`, `GuideData`, `TextData`, `DimensionData`, `RadialDimensionData`, `FontData`, `SnapData`, `ProcedureData`, `ProcedureResult`, `PageExtras` and `GeoLocation`. `Anchor` says what a text or a dimension is attached to. `METERS_PER_INCH` joins `INCHES_PER_METER`.
- Rust: `Capability`, `Release::holds(capability)` and `Release::holds_feature(feature)` say whether a file written for a release keeps a kind of content. Each answer comes from the rule the writer consults.
- Rust: `Model::set_thumbnail` and `set_preview`.
- Rust, with `unstable`: the module `unstable::raw` holds `RawModel` and the structs it is made of. `Model::from_raw`, `as_raw` and `into_raw` convert, and `RawModel::check_coherent` says whether every index, slot and id in a raw model names something.

### Changed

- **Breaking:** `Model` has no public field. Read with the accessors and views, change with the mutators.
- **Breaking:** Every length is `f64` inches, the unit the file stores. The fields ending in `_m` are gone from the stable API, and `Document::set_vertex` is the one stable call that still takes meters. A coordinate set through the API is written with exactly the bits given. Four values are not inches and say so on their items: the fog distances (meters), a text's leader offset, `Units::length_snap_length`, and the coordinate reference's numbers.
- **Breaking:** References are handles, not indices, slots or names. A layer of an instance is a `LayerId` and not a slot number; a scene's hidden entities are `EntityId`s and not persistent ids; a style of a scene is a `StyleId`.
- **Breaking:** The value structs the stable API keeps from 0.9.0 are `#[non_exhaustive]`: `RenderingOptions`, `ShadowInfo`, `Units`, `Animation`, `Behavior`, `Dictionary`, `FaceTexture`, `PbrMaterial`, `Watermark`, `HatchPattern`, `Environment`, `Classification`, `Crs` and the structs inside them. Make one with `Default::default()` or its constructor and assign its fields. `Color` and `Transform` take a literal.
- **Breaking:** `Document::model()` and `Document::from_model` give and take the new `Model`.
- `Model::to_json` and `mesh_json` of a model that was read and not changed are as in 0.9.0. Of a model changed through the API or built in code, they are the JSON of that model written as release 2027 and read back.
- Names of layers, materials, definitions, scenes, styles, hatch patterns and environments are made unique when added or set, by a `#n` suffix, and an empty name is replaced.
- An unset camera, shadow or display setting of a model built in code is written as the default document of the container written. The two containers' defaults differ in a few values.

### Removed

- **Breaking:** From the stable API, to `unstable::raw`: the structs with file-shaped fields (`Definition`, `Instance`, `PlacedInstance`, `GeometryRun`, `Topology`, `Mesh`, `MeshFace`, `MeshEdge`, `Layer`, `Material`, `Scene`, `Style`, `Font`, `Text`, `Dimension`, `RadialDimension`, `Guide`, `GuidePoint`, `Polyline`, `SectionPlane`, `Curve`, `Arc`, `ImagePlacement`, `Image`, `Attributes`, `Attribute`, `Features`, `LayerFolder`, `Snap`, `Procedure`, `Node`) and `Model::scene()`, which is `RawModel::scene()`.
- **Breaking:** `Model::default()` followed by field assignment. `Model::default()` is `Model::new()`.

### Known limits

- A length that is not a vertex coordinate (a camera's eye, a guide's point, an arc's center) reads back from a written file to within 8 units in the last place, not always to the bit: the readers keep such lengths in another unit.
- A snap's position can change in its last place when a file is read and written without setting it.
- A text attached where two edges meet reads from a stream file with one of its two edges.
- A named style's default section fill style is not kept by the archive container, and `add_style` and `StyleMut::set_settings` refuse a style that has it on.
- `add_curve` takes a circular arc only. An arc whose axes are not of equal length reads and writes back, and cannot be built.
- A file read by the byte-scan fallback writes its definitions empty, as in 0.9.0.
- `Anchor::OnFace` and `Anchor::EdgesMeet` hold points as stored, in a unit and frame that are not decoded.

### Migrating from 0.9.0

`within` is `Entities::Root` or `Entities::Definition(id)`. A name that starts with `unstable::` needs the feature `unstable`.

The model:

| 0.9.0 | 0.10.0 |
|---|---|
| `Model::default()`, then fields | `Model::new()`, then `add_` calls and setters |
| `model.version`, `model.container`, `model.model_guid` | `version()`, `container()`, `guid()` |
| `model.revision`, `model.save_history`, `model.diagnostics` | `revision()`, `save_history()`, `diagnostics()` |
| `model.thumbnail`, `model.preview` | `thumbnail()`, `preview()`; `set_thumbnail`, `set_preview` |
| `model.camera`, `rendering`, `shadows`, `units`, `axes`, `animation` | `camera()`, `rendering()`, `shadows()`, `units()`, `axes()`, `animation()`; `set_camera` and the like |
| `model.text_defaults`, `dimension_defaults`, `anti_aliased_textures` | the methods of those names, with `set_` forms |
| `model.active_layer`, `current_material`, `selected_scene`, `active_style` (indices) | `active_layer()`, `current_material()`, `selected_scene()`, `active_style()` (handles), with `set_` forms |
| `model.geo_located` and the six location entries of `attributes` | `geo_location()`, `set_geo_location` |
| `model.dictionaries` (`Attributes { owner, dictionaries }`) | `attributes(owner)` with an `OwnerId`; `set_attributes(owner, dictionaries)` |
| `model.materials`, `layers`, `definitions`, `scenes`, `styles`, `fonts`, `watermarks`, `classifications` | `materials()`, `material(id)`, `add_material`, `material_mut(id)`, `remove_material(id)`, and the same five for each kind |
| `model.features.hatch_patterns`, `environments`, `snaps`, `procedures`, `layer_folders` | `hatch_patterns()`, `environments()`, `snaps()`, `procedures()`, `layer_folders()`, each with its view, `add_`, mutator and `remove_` |
| `model.features.crs`, `render_hatch`, `current_environment`, `current_style`, `procedure_kinds` | `coordinate_reference()`, `render_hatch()`, `current_environment()`, `current_style()`, `procedure_kinds()` |
| `model.features.layer_line_styles`, `layer_page_behaviors` | `LayerRef::line_style()`, `page_behavior()`; `LayerMut::set_line_style`, `set_page_behavior` |
| `model.features.pbr_materials`, `material_hatches`, `instance_hatches`, `section_hatches` | `MaterialRef::pbr()` and `hatch()`, `InstanceRef::hatch()`, `SectionPlaneRef::hatch()`, with setters on the mutators |
| `model.features.page_extras`, `page_environments` | `SceneRef::page_extras()`, `environment()`, `saves_environment()`; `SceneMut::set_display_name`, `set_transition_s`, `set_delay_s`, `set_hidden_folders`, `set_environment` |
| `model.features.min_revision()` | `min_revision()` |
| `model.definitions.len()`, `model.geometry.len()` | `definition_count()`, `geometry_run_count()` |
| `model.scene()` (a `Vec<Node>`) | `walk(limit)`, with `Visit::path()`, `instance()` and `transform()`; `effective_material`, `layers_visible` |

Geometry and entity lists:

| 0.9.0 | 0.10.0 |
|---|---|
| `model.geometry` (a `GeometryRun` per list), `run.def_index` | `Entities::Root`, `Entities::Definition(id)`; `DefinitionRef::entities()`, `entities_of(entity)` |
| `run.topology.vertices`, `edges`, `faces` | `vertices(within).count()`, `edges(within).count()`, `faces(within).count()` |
| `run.mesh.vertices_m[i]` | `point(vertex)` or `VertexRef::point()`, inches; `set_point` |
| `run.mesh.vertex_pids[i]` | `VertexRef::persistent_id()` |
| `run.mesh.faces[i]` (`outer`, `holes` as vertex indices, `normal`, `front`, `back`, `texture`) | `FaceRef::outer()`, `holes()` (each a `Loop` of `VertexId`s), `normal()`, `front_material()`, `back_material()`, `texture()`; `FaceMut` |
| `run.mesh.edges[i]` | `EdgeRef::ends()`, `soft()`, `smooth()`, `curve()`; `EdgeMut` |
| pushing to `run.mesh` | `add_face(within, outer, holes)`, `add_edge(within, a, b)` |
| `run.curves`, `run.curve_members`, `Arc` | `curves(within)`, `CurveRef::edges()`, `arc()` (a `CurveArc`); `add_curve` |
| `run.placed` (`PlacedInstance`), `model.instances` (`Instance`) | `instances(within)`, `InstanceRef`; `add_instance`, `add_group`, `InstanceMut`, `move_instance` |
| `placed.defref`, `instance.definition` (a slot, a name) | `InstanceRef::definition()`, `InstanceMut::set_definition` |
| `placed.transform`, `instance.translation_m` | `InstanceRef::transform()`, a `Transform`; `Transform::apply` |
| `placed.material`, `placed.layer` (slots) | `InstanceRef::material()`, `layer()` (handles) |
| `placed.pid`, `instance.name` | `InstanceRef::persistent_id()`, `name()` |
| `run.sections`, `run.active_section` | `section_planes(within)`, `active_section_plane(within)`; `add_section_plane`, `set_active_section_plane` |
| `run.guide_points`, `run.polylines`, `run.images` | `guide_points(within)`, `polylines(within)`, `images(within)`, with `add_` calls and mutators |
| `model.guides`, `texts`, `dimensions`, `radial_dimensions` (each naming its list by `def_index`) | `guides(within)`, `texts(within)`, `dimensions(within)`, `radial_dimensions(within)`; `add_guide` and the like, with `GuideData`, `TextData`, `DimensionData`, `RadialDimensionData` |
| a text's or dimension's attachment (pids and paths) | `Anchor` |
| `UvXform`, `Mesh::uv` | `uv_map(face, side, material)`, `UvMap::apply(point)` |

Values and units:

| 0.9.0 | 0.10.0 |
|---|---|
| `Camera::eye_m`, `target_m` and the other `_m` fields | `Camera::eye`, `target`, inches |
| `[f64; 13]` transforms | `Transform`, with the array as its public field |
| `[u8; 4]` colors of materials and layers | `Color` |
| `Material::Solid { .. }`, `Material::Textured { .. }` | `MaterialRef::color()`, `opacity()`, `texture()` (a `TextureRef`); `add_material`, `add_textured_material` |
| `Layer { name, visible, rgba }` | `LayerRef::name()`, `visible()`, `color()` |
| `Scene::hidden_entities`, `hidden_layers`, `active_sections` (ids and slots) | `SceneRef::hidden_entities()`, `hidden_layers()`, `active_section_planes()` (handles); the `SceneMut` setters take `Option`, and set or clear the saved bit with the part |
| `Scene::style` (an index) | `SceneRef::style()`, `style_name()` |
| `Font` | `FontRef`, `FontData`, `add_font` |
| a struct literal of a value struct | `Default::default()` or the constructor, then assignment |

Fields with no stable call. Each is kept as read and written as before, and is reachable through `Model::as_raw()` under `unstable::raw`:

| field of `RawModel` | why it has no call |
|---|---|
| `Definition::flag`, `GuidePoint::flag`, `Dimension::undecoded`, `PageEnvironment::flag_a` and `flag_b` | the specification gives them no meaning |
| `Definition::point_m`, `RadialDimension::arc` | one container holds them and the other drops them; they are read with `DefinitionRef::point()` and `RadialDimensionRef::arc()` and have no setter |
| `images` | a summary of the embedded images, not content |
| `attributes` | the option sets' entries; `units()`, `animation()` and `geo_location()` cover what they mean |
| `app_session_count` | a counter the application keeps |
| `definition_links`, `layer_links`, `material_links` | the file's slot numbers, which handles replace |
| `carried` | the values kept for an unchanged round trip (`docs/WRITING.md`) |
| `GeometryRun::start`, `end`, `top_level`, `frame`, `resolved`, `relationships`, `container_flags`, `Instance::offset` and `slot` | positions and statistics of the file as read |

## 0.9.0 (not published)

This version was not published. Its changes ship in 0.10.0.

The Rust API of the core crate is smaller and typed, ahead of 1.0. Errors carry a kind, `Release` is the one way to name a target, one `Document` serves both kinds of file, and everything no outside caller needs moves behind an `unstable` feature. This release breaks Rust callers and has no deprecated aliases; the table under **Migrating from 0.8.0** gives the replacement for each removed name. The command-line tool, the C ABI, the npm package and the Python package behave as in 0.8.0.

The API now says *stream container* for the files of releases 3 to 2020 and *archive container* for those of releases 2021 to 2027. The format specification and the text of errors and notes still say "2026 container" for the second.

### Added

- Rust: `Error::kind()` returns an `ErrorKind`: `NotSketchUp`, `UnsupportedRelease`, `Truncated`, `Damaged`, `Limit`, `InvalidModel`, `NoSuchEntity`, `InvalidInput`, `Io` or `Internal`. `Error::io_kind()` returns the `std::io::ErrorKind` of a failed read or write. No message text changed.
- Rust: `Release::LATEST` (2027), `Release::name()`, and `Display` and `FromStr` for `Release`. `"2017".parse::<Release>()` takes exactly the 21 names; any other string is an error of kind `UnsupportedRelease` with the message `unknown release "<input>"`.
- Rust: `inspect(bytes)` returns a `FileInfo` (container, version string, release, model revision, GUID) without building a model.
- Rust: `WriteOptions` names the release of a write (2027 by default) and, optionally, a `WriteEnv`. `Model::to_bytes(&options)` returns a `Written` with `bytes` and `notes`. A note is a `Note`, with `message()` and `Display`. `WriteEnv::new(unix_time, seed)` is a `const fn`.
- Rust: `Document` opens a file of either container. `parse`, `read` and `from_model` make one; `container`, `version`, `release`, `revision`, `notes` and `model` describe it; `verify`, `repack`, `to_bytes` and `write` check and write it; `set_vertex`, `set_transform`, `set_hidden` and `set_material_color` edit it in place.
- Rust: The feature `unstable`, off by default, adds the module `skpwright::unstable` and a few methods on `Release`, `Model` and `Document`. It holds what left the stable API. Nothing behind it is covered by the stability statement, and any release can change it.
- Rust: `docs/SDK.md` states what a 1.x release will keep stable, and has sections on errors and on the `unstable` feature. Its Rust examples are complete programs, compiled by the test suite.
- Rust: The crate declares `rust-version = "1.100"` and forbids `unsafe` code. Its page on docs.rs shows the default features only.
- Pipeline: `scripts/ci.sh` tests the stable API from a crate built without `unstable` (`crates/skpwright-api-tests`), checks that the C ABI builds without it, builds the documentation with warnings as errors, and runs `cargo semver-checks` against the newest published version. The semver check compares nothing in a release that raises the 0.x minor version, this one included; it catches a break in any release that does not.

### Changed

- **Breaking:** `Model::write` takes the path and a `&WriteOptions` and returns the notes. With default options it writes release 2027 for every model; `Model::write(path)` chose between the builds `{26.2.0}` and `{27.0.267}` by the model's content. A file written for a named release is the same, byte for byte, as 0.8.0 wrote.
- **Breaking:** `Error` is opaque. It has no public field and no public constructor; read the message with `to_string()`.
- **Breaking:** `Release::ALL` lists all 21 releases, oldest first. It listed the fourteen stream-container releases, which are now `Release::STREAM`.
- **Breaking:** `Container::Zip` is `Container::Archive`. `Model::to_json` still writes `"container": "zip"`.
- **Breaking:** A model revision is a number. `Model::revision` (the field and the method) and `Document::revision()` are `Option<u16>`; `Model::min_revision()`, `Features::min_revision()` and `Feature::since()` return `u16`.
- **Breaking:** `Document` is the type for both containers. The type of that name in 0.8.0, for files of 2021 to 2027 only, is `unstable::ArchiveDocument`, and `StreamDocument` is `unstable::StreamDocument`.
- **Breaking:** `Document::from_model` takes a `&WriteOptions` and writes release 2027 by default; it chose the build by content.
- **Breaking:** `ErrorKind`, `Container`, `Diagnostic`, `FileInfo` and `Written` are `#[non_exhaustive]`. A `match` on `Container` or `Diagnostic` without a wildcard arm needs one.
- **Breaking:** `WriteEnv`'s fields are private; build one with `WriteEnv::new`.
- **Breaking:** The module `skpwright::ctx` is private. `Container` and `detect_container` remain at the crate root, and `Ctx` is `unstable::Ctx`.
- The library target of `skpwright-cli` (`skpwright_cli::run`) is hidden from its documentation. It exists for the binary and its tests and is not a supported API.
- The source files and tests named after 17 and 26 are named after the stream and archive containers (`file17.rs` is `stream_file.rs`, `read26.rs` is `archive_read.rs`). The documents that cite them follow.

### Removed

- **Breaking:** `Model::write_as`, `Model::write_as_with`, `Model::to_release` and `Model::to_release_with`. `Model::write` and `Model::to_bytes` replace them.
- **Breaking:** From the stable API, to `skpwright::unstable`: `ArchiveTarget`, `Revision`, `Build`, `Record`, `Body`, `StreamDocument`, `Stall`, `Ctx`, `header_info`, `records`, `inventory`, `is_8bit_form`, `geometry_runs`, `geometry_runs_with_diagnostics`, `mfc_strlen`, and with the feature `mutation` the modules `mutation` and `build_mutation`.
- **Breaking:** Public only with `unstable`: `Model::to_archive` and `to_archive_with`, and every function of `Release` except `name`, `of_name` and `container` (`number`, `version_string`, `version_map`, `of_version`, `grammar` and the layout questions).
- **Breaking:** The stable API no longer writes by content, at a revision by number or as a chosen build. `unstable::ArchiveTarget` still does.
- **Breaking:** The stable `Document` has no `rename_definition`, `set_layer_visible`, `set_camera`, `tree`, `set_tree`, `records`, `entry`, `entry_names`, `set_entry`, `remove_entry`, `foreign_streams` or `carried_streams`. They are on `unstable::ArchiveDocument`, reached through `Document::as_archive` and `as_archive_mut`.

### Migrating from 0.8.0

A name in the right column that starts with `unstable::` needs the feature `unstable`.

| 0.8.0 | 0.9.0 |
|---|---|
| `Model::to_release(r)` | `Model::to_bytes(&WriteOptions::new().release(r))` |
| `Model::to_release_with(r, env)` | `Model::to_bytes(&WriteOptions::new().release(r).env(env))` |
| `Model::write(path)` | `Model::write(path, &WriteOptions::default())`, which writes 2027 and not by content |
| `Model::write_as(path, r)` | `Model::write(path, &WriteOptions::new().release(r))` |
| `Model::write_as_with(path, r, env)` | `Model::write(path, &WriteOptions::new().release(r).env(env))` |
| `Model::to_archive(target)`, `to_archive_with(target, env)` | for a release, `Model::to_bytes`; else the same calls with `unstable` |
| `WriteEnv { unix_time, seed }` | `WriteEnv::new(unix_time, seed)` |
| the result `(bytes, notes)` | `written.bytes`, `written.notes`; a note's text is `note.message()` or `note.to_string()` |
| notes as `Vec<String>` | `Vec<Note>` |
| `error.0` | `error.to_string()` |
| a test on the text of an error | `error.kind()` |
| `Container::Zip` | `Container::Archive` |
| `skpwright::ctx::Container`, `skpwright::ctx::detect_container` | `skpwright::Container`, `skpwright::detect_container` |
| `Release::ALL` (the fourteen stream-container releases) | `Release::STREAM` |
| `Release::ALL.iter().chain(&Release::ARCHIVE)` | `Release::ALL` |
| an own table of release names, a default of `Release::R2027` | `Release::ALL`, `name()`, `str::parse`, `Release::LATEST` |
| `release.grammar() \|\| release.container() == Container::Zip` ("is it written") | remove the test: every release is written |
| `Release::number()`, `version_string()`, `grammar()`, a layout function | the same with `unstable` |
| `Release::of_version(v)`, filtered by container | `inspect(bytes)?.release`, or `Model::release()` |
| `header_info(bytes)` with `detect_container(bytes)` | `inspect(bytes)`, or `unstable::header_info` |
| `Revision`, `ArchiveTarget`, `Build`, `Record`, `Body` | `unstable::Revision` and so on |
| `model.revision.map(\|r\| r.number())`, `model.revision().map(\|r\| r.number())` | `model.revision`, `model.revision()` |
| `Model::min_revision()`, `Features::min_revision()`, `Feature::since()` returning a `Revision` | the same calls; they return `u16`, so drop `.number()` and compare with `17` or `18` in place of `Revision::R17` or `Revision::R18` |
| `Document::open(bytes)` | `Document::parse(bytes)`, or `unstable::ArchiveDocument::open` |
| `StreamDocument::open(bytes)` | `Document::parse(bytes)`, or `unstable::StreamDocument::open`. Both need the stream file to read exactly, so they refuse some files that `Model::parse` and `skpwright::verify` accept, as `StreamDocument::open` did |
| `StreamDocument::set_vertex`, `set_transform`, `set_hidden`, `set_material_color` | the methods of the same names on `Document`, with the same arguments |
| `StreamDocument::model()` | `Document::model()` |
| `StreamDocument::notes()` as `&[String]` | `Document::notes()`, an owned `Vec<Note>` |
| `Document::from_model(&m)` | `Document::from_model(&m, &WriteOptions::default())`, which writes 2027 and not by content |
| `Document::from_model_with(&m, env)`, `from_model_for(&m, target)` | `Document::from_model(&m, &options)` for a release; else `unstable::ArchiveDocument` |
| `StreamDocument::from_model(&m, r)`, `from_model_with(&m, r, env)` | `Document::from_model(&m, &WriteOptions::new().release(r))`, with `.env(env)` |
| `Document::write()` | `Document::to_bytes()` |
| `StreamDocument::write()`, which returned `Vec<u8>` | `Document::to_bytes()?`: it returns a `Result` for both containers |
| `Document::write_to(path)`, `StreamDocument::write_to(path)` | `Document::write(path)`; the stream form returned `std::io::Result<()>` and now returns `Result<(), skpwright::Error>` of kind `Io` |
| `Document::revision().map(\|r\| r.number())` | `Document::revision()` |
| `Document::notes()` as `&[String]` | `Document::notes()`, an owned `Vec<Note>` |
| `StreamDocument::verify()` | `Document::verify(original)`, or `skpwright::verify(bytes)` |
| `StreamDocument::repack()`, `Document::repack()` | `Document::repack()`, which returns a `Result` for both containers |
| `Document::records()`, `StreamDocument::records()`, `records(bytes)` | `unstable::records(bytes)` |
| `Document::rename_definition`, `set_layer_visible`, `set_camera`, `tree`, `set_tree`, `entry`, `set_entry` | the same on the `&mut ArchiveDocument` that `doc.as_archive_mut()` returns, with `unstable`. It returns an `Option`, `None` for a stream document |
| `inventory`, `is_8bit_form`, `geometry_runs`, `geometry_runs_with_diagnostics`, `mfc_strlen`, `Stall`, `Ctx` | `unstable::inventory` and so on |
| `skpwright::mutation`, `skpwright::build_mutation` | `unstable::mutation`, `unstable::build_mutation` |
| `cargo test -p skpwright --test <name>`, `cargo run -p skpwright --example <name>` | the same with `--features unstable` |

## [0.8.0] (2026-12-21)

### Added

- CLI: `convert` takes a directory and converts every `.skp` file under it to the release `--to` names, each at the same relative path under an output directory (default `<dir>-<release>` beside the input). A file that fails is reported and the run continues; the last line counts the files converted and failed. No output is written inside the input directory or onto an input.
- CLI: `convert --dry-run` (`-n`) converts in memory, prints the name of the output and then the notes, and writes nothing.
- C ABI: `skpwright_write_target(m, path, target)` writes a file for a release named as text, and `skpwright_write_buffer(m, target, &out, &len)` writes the same bytes to memory, freed with `skpwright_buffer_free`. `skpwright_last_notes(m)` returns the notes of the last successful write through a handle, which were not available over the C ABI before. `skpwright_last_error()` returns the message of the calling thread's last failed call, `skpwright_source(m)` the release a file names itself as, and `skpwright_version()` the library's version. `skpwright.pc.in` is the template of a pkg-config file.
- JavaScript: The npm package `skpwright` (`bindings/wasm`), the library compiled to WebAssembly for Node 22 or later, bundlers and browsers: `inspect`, `open`, `targets`, and a `Model` with `convert`, `toJson`, `meshJson`, `thumbnail` and `defaultTarget`.
- Python: The package `skpwright` (`bindings/python`), a native module for Python 3.10 and later: `inspect`, `open`, `convert`, `TARGETS`, and a `Model` with `convert`, `save`, `to_json`, `mesh_json`, `thumbnail` and `default_target`.
- Distribution: A release carries prebuilt files: the command-line tool for Linux (x86_64 and arm64, static musl), macOS (Apple silicon and Intel, signed and notarized) and Windows (x86_64 and arm64, not signed), a `.deb` and an `.rpm` of the Linux tool, the C library for the same platforms with its header and `skpwright.pc`, the npm tarball, and Python wheels with a source distribution. Each file has a `.sha256`. The tool's manifest tells `cargo binstall` where the archives are.
- Distribution: A tag builds a draft release; publishing the draft sends the crates to crates.io, the package to npm and the wheels to PyPI, and updates the Homebrew formula, the Scoop manifest and winget. `scripts/dist/` holds the build logic and runs on a developer machine (`scripts/dist/host.sh`); `docs/DEVELOPMENT.md` describes the procedure.
- Windows: The tool, the C library and the Python wheels are built for Windows.
- Site: A website in `site/`, a static Astro project. Its front page converts a file between any two releases in the browser, with the library compiled to WebAssembly; the file is not sent anywhere. The site sets no cookie, loads nothing from another origin and has no analytics, and its response headers allow the page's code to fetch only from its own origin. `site.yml` builds and tests it and deploys it to Cloudflare.

### Changed

- **Breaking:** The default target is the latest release, 2027, for every input. `skpwright convert` without `--to` writes 2027 (it wrote 2017 for a 2026-container file and by content as 2026 for any other), and `skpwright_write` writes 2027 as `skpwright_write_target` does with `"2027"` (it chose the revision by content). `Model.defaultTarget()` (JavaScript) and `Model.default_target()` (Python) return `"2027"` for every file. A directory given to `convert` also defaults to 2027 and no longer needs `--to`.
- **Breaking:** The CLI, the C ABI, the JavaScript package and the Python package take exactly the 21 release names: `3` to `8` and `2013` to `2027`. The short forms `13` to `20` are refused (the C ABI's `skpwright_write_release` takes `3` to `8` and `2013` to `2027` as numbers). `Release::of_name` in the library takes the same 21 names and returns `None` for `13` to `27` and any other number; it took `13` to `20` before.
- C ABI: `examples/smoke.c` takes the output path as a second argument and writes the converted file there.

## [0.7.1] (2026-12-19)

### Fixed

- Writing a 2021+ file slowed down sharply on a model with many groups: above a few thousand groups, each doubling of the count doubled the time spent per group, so 16,000 groups took about 10.6 times as long as 4,000. The time now grows with the group count, about 4.5 times for those four times as many groups, and the written bytes are unchanged. (7b0feb3)

## [0.7.0] (2026-12-17)

Skpwright now writes every SketchUp release from 3 to 2027, so a file of any release converts to any other. This version adds releases 2021 to 2025, keeps nested attribute dictionaries, and reads several kinds of real file that 0.6.1 refused. The Rust API has breaking changes, listed first under **Changed**.

SketchUp changed its file layout in 2021. Below, an *older file* is one of releases 3 to 2020 and a *2021+ file* is one of releases 2021 to 2027.

### Added

#### Releases 2021 to 2027

- A model writes as any SketchUp release from 2021 to 2027. With releases 3 to 8 and 2013 to 2020 that makes 21 releases, and a file of any one converts to any other. (6370976)
- Each written file is the file one build of that year saves, and its header names that build: `{21.1.332}`, `{22.0.354}`, `{23.1.315}`, `{24.0.594}`, `{25.0.634}`, `{26.2.0}` or `{27.0.267}`. (6370976, 4fe5c30)
- What the target release does not hold is left out, with a note for each kind. The CLI prints the notes on stderr. (6370976)
- Reading releases 2021 to 2025 rests on real saves: `corpus/2021` to `corpus/2025` hold 25 unmodified files by third parties, each with its origin, author, license and hash. An opt-in test reads 267 more, pinned by hash and not committed. (6370976)
- CLI: `skpwright convert --to 2023 in.skp out.skp` writes a 2023 file. `--to` takes every year from 2021 to 2027. (6370976, a8d537e)
- CLI: `id` prints the release of a 2021+ file, and `convert` names the year of its source. (6370976)
- Rust: `Release::R2021` to `Release::R2027` name the new releases. `Model::write_as` and `Model::to_release` take them, and so does `ArchiveTarget::Release` for `Model::to_archive` and `Document::from_model_for`. (6370976)
- Rust: `Release::ARCHIVE` lists the seven 2021+ releases, and `Release::container()` says which of the two file layouts a release uses. `Release::ALL` still lists only the fourteen older releases. (6370976)
- C: `skpwright_write_release` writes 2021 to 2027. (6370976)
- A 2021+ file that is read and written again keeps settings the public model has no field for, such as material and layer previews, print settings and the order of the option sets. Each is kept while the object it belongs to is unedited; `docs/WRITING.md` lists them. (6370976, 4fe5c30, 0433deb)

#### Attribute dictionaries

- An attribute dictionary nested inside another is read and written at every level, in older and 2021+ files, as `Dictionary::children`. (e4a4a59)
- Nested dictionaries survive a conversion in either direction, and an edit, a move or a rename of their owner. They were not read from an older file, and a 2021+ file lost them when converted to an older release. (e4a4a59)
- Nesting is read and written 16 levels deep. Deeper levels are left out, with a diagnostic on reading and a note on writing; real files reach 3. (e4a4a59)
- An attribute value that holds a time, eight raw bytes, a vector or a direction is read from and written to a 2021+ file. It used to read as `Value::Nil` and was left out on writing. (0433deb)
- `Value::Transform([f64; 13])` is a value type of older files: nine matrix values, three of translation and a scalar. It is read at every older release, written from release 8, and is `["transform", [13 numbers]]` in JSON. (f3da96e)

#### Files that now read

- Five kinds of real file that were refused or read in part now read whole and copy byte for byte: an older-layout file labelled release 21, a 2020 build with no layer-folder list, an early build of release 7, a release 8 file with a transform attribute, and a release 3 file with 8-bit strings. (f3da96e)
- A file that holds two whole 2021+ files back to back is read from the last one, with `Diagnostic::EarlierCopy`. It was refused. (6370976)
- A physically based material can use an image stored in another material's folder. The reader skipped it. (0433deb)
- The 8-bit strings of such a release 3 file are kept and written back as read. Their code page is unknown, so `Diagnostic::UnknownCodePage` counts the bytes of 0x80 and above. (f3da96e)
- `Diagnostic::UnreadValue` marks an attribute value of a 2021+ file that the reader does not take. The value reads as `Value::Nil`. (f3da96e)

#### Checks

- The reader read 8,515 `.skp` files from a local collection with no failure: 7,947 older files and 568 2021+ files. (672f45b)
- The opt-in `external_models` test behind that count reads every `.skp` under `SKPWRIGHT_EXTERNAL_MODELS` and reports an outcome for each. It used to stop at the first file it could not read. (672f45b)
- SketchUp Make 2017 opened files written for releases 3 to 2017 from 2021+ sources, and the SketchUp web app opened files written for 2021 to 2027 from older sources, with no error.
- A second mutation test makes each value of each year's build wrong and requires a committed save to detect it. (6370976)
- The spec tabulates what each build of 2021 to 2027 writes (§16.27) and describes the unusual builds and the 8-bit string form (§2, §14.6). (6370976, f3da96e)
- `corpus/2017/attr-nested.skp` holds nested dictionaries on the model, a face and a material. `corpus/2027/attr-nested.skp` is the SketchUp web app's conversion of it, and `corpus/3/attr-nested.skp` is SketchUp Make 2017's release 3 save. (e4a4a59, 92bee97)
- `tools/skp26_dump.py` prints the entries, history and style items of a 2021+ file, and the `compare` example lists every difference with `--list`. (4fe5c30)

### Changed

#### Breaking changes in the Rust API

- `Dictionary` has a new public field, `children`. A struct literal that names every field no longer compiles: use `Dictionary::new(name)` or end the literal with `..Default::default()`. (e4a4a59)
- `Model` has a new hidden field, so a literal that names every field needs `..Default::default()` too. (6370976)
- Six enums have new variants, and none is `#[non_exhaustive]`, so an exhaustive `match` needs new arms: `Diagnostic` (`EarlierCopy`, `DictionaryNesting`, `UnknownCodePage`, `UnreadValue`), `Value` (`Transform`), `Release` (`R2021` to `R2027`), `ArchiveTarget` and `Feature` (`OcclusionMaps`). (6370976, e4a4a59, f3da96e, a8d537e)
- `Model::attributes` holds only the entries of the document's option sets, such as units and animation. It also held the entries of attribute dictionaries, which are in `Model::dictionaries`. (0cbcc2d)
- `Model::release()`, `Release::of_version` and `Release::of_name` answer for 2021+ files. A model read from a `{26.2.0}` file reports `Some(Release::R2026)` where it reported `None`. (6370976)
- `Model::write_as` and `Model::to_release` write a file for a release 2021 to 2027, where they returned an error. `skpwright_write_release` returns 0 for those years, where it returned 3. (6370976)
- `Release::has_pids` and the other layout questions about older files panic for a 2021+ release. (6370976)
- `Model::write`, which picks the release from the model's content, picks 2026 unless the model uses a feature only SketchUp 2027 saves. It picked 2027 for layer folders, layer line styles and physically based materials, and `Feature::since` now reports revision 17 for those. (6370976)
- `Model::geo_located` is set when a dictionary at any depth holds `UsesGeoReferencing` set. It was read from the flat attribute list. (0cbcc2d)
- Six public names take American spelling: `Behavior` (was `Behaviour`), `Definition::behavior`, `Features::layer_page_behavior`, `Feature::LayerPageBehavior`, `StyleValue::Color` and the coordinate reference system's `map_unit_meters`.

#### CLI

- `convert --to 2026` always writes a `{26.2.0}` file. It wrote a `{27.0.267}` file for a model with a feature first saved by 2027. (a8d537e)
- A 2026 file leaves out a material's occlusion map, which only 2027 holds, with a note. (a8d537e)
- `id` prints `classes   not counted (8-bit string form)` for a release 3 file with 8-bit strings, and `model` prints a note for `UnknownCodePage` and `UnreadValue`. (f3da96e)

#### JSON output

- The `attributes` array holds option-set entries only, so it shrinks for every file: `corpus/2017/box.skp` gives 14. Keys such as `Latitude` and `IsLive` are under `dictionaries`. (0cbcc2d)
- A dictionary that holds nested dictionaries has a `children` array of dictionaries of the same shape. A dictionary without them has no such key. (e4a4a59)
- A material's attribute dictionaries from a 2021+ file appear in `dictionaries` under the owner `["material", i]`, and `styles[].description` holds the style's description. Both were missing. (4fe5c30, e4a4a59)
- A time, bytes, vector or direction value from a 2021+ file is `["time", …]`, `["bytes", …]`, `["vector", …]` or `["direction", …]`, where it was `["nil"]`. (0433deb)
- A number that is infinite or not a number is `null`. It was printed as `inf` or `NaN`, which no JSON parser accepts. (0433deb)
- `features.material_pbr` no longer lists a material that has only an attribute dictionary. (6370976)
- The keys `behaviour` and `layer_page_behaviour` are now `behavior` and `layer_page_behavior`.

#### Written files

- Files written for 2021 to 2027 follow real saves more closely, so the bytes written for a given model differ from 0.6.1. `docs/WRITING.md` and spec §16.27 list what each release holds. (4fe5c30)
- A material's attribute dictionaries are written into its `material.xml`, where SketchUp keeps them. They were written into `model.dat`. (4fe5c30)
- An unedited 2021+ document is written as the bytes it was opened from. `copy` and `Document::write` used to rewrite the ZIP headers of a file another ZIP tool had laid out. (0433deb)
- A file written as an older release from a 2021+ model holds its style descriptions and material dictionaries. (4fe5c30)
- A `Value::Transform` is left out, with a note, of a 2021+ file, a material's `material.xml` and an older file before release 8. (f3da96e)
- Write notes, CLI help and error messages use American spelling, such as "color" and "behavior". Code that matches the text of a note must follow.
- The note for radial dimensions left out of a 2021+ file says they name no edge. It said they hold their arc, which is wrong for some. (672f45b)
- A model whose `dictionaries` were emptied and whose `geo_located` is set is written with a `GeoReference` dictionary that holds `UsesGeoReferencing` alone. The writers used to add latitude, longitude and translations from the attribute list. (0cbcc2d)

#### Reading

- A release 3 file with 8-bit strings that cannot be read whole is an error from `Model::parse` and `StreamDocument::open` that names the form. (f3da96e)
- An older-layout file labelled release 21 that is not the known build is still read by the fallback reader, and its diagnostics now start with `WholeFileRefused`. (f3da96e)
- A 2021+ file with an attribute value the reader does not take lists `UnreadValue`, where it listed no diagnostic. (f3da96e)
- An option value of 1,000,000 or more, or one that is not a number, is listed in `Model::attributes` of an older file, and a boolean byte other than 0 or 1 reads as true. (0cbcc2d)
- `corpus/saves-2021-2025.sha256` holds one SHA-256 per line and no path. The opt-in test finds each save by hash in `MANIFEST.tsv` of the collection `SKPWRIGHT_SAVES21_DIR` names. (672f45b)

### Fixed

#### Curves

- A file written as release 3 lost some curves when SketchUp opened it, because each curve named the wrong two edges as its ends. The writer stores the pair SketchUp's own release 3 saves store. (1d6f6c8)
- SketchUp Make 2017 still drops one kind of open curve from a release 3 file, its own saves included; `docs/WRITING.md` describes it. (92bee97)
- An arc whose edges run against its sweep, or a full circle stored from another start, was written with the wrong end edges, and SketchUp dropped the curve. (6370976)

#### Styles

- An older file whose style holds a four-byte float, as the ambient occlusion settings do, was refused whole and read by a byte scan. (eb3db91)
- Style colors stored as one of two variant types were not read, so the style read black. (6370976)
- A 2021+ model that was read and written lost the stored settings of its active style and its working style. (6370976)
- An active style without a style document was written with every setting off and black. (6370976)
- A style's description was written empty, and an apostrophe in one was escaped again on each rewrite. (4fe5c30)
- An edit of the active style's own settings did not mark the style modified. (4fe5c30)
- The stroke images of a sketchy-edge style were not read from files before 2025. (6370976)
- A style setting with no form in an older release was noted twice on writing. (a8d537e)

#### Materials and images

- A material with an attribute dictionary was reported as physically based. (6370976)
- Two materials with identical images of their own were written sharing one image. (4fe5c30)
- Two watermarks of one image were written to a 2021+ file with a copy each; they share one, as in SketchUp's saves. (0433deb)
- Two different watermark images with the same CRC-32 were written to an older file as one. (0433deb)
- A texture named without an extension lost the extension of its image, and a texture named `material.xml` overwrote the material's document. (4fe5c30)
- A physically based image could be written with the id of the material's texture image. (0433deb)
- A model preview that is a JPEG was replaced by a placeholder. It is kept when writing 2025, whose saves hold one. (6370976)
- An image path that climbs out of its folder with `..` read with no diagnostic, and the next write refused the model. It is reported as `Skipped` and left out. (0433deb)

#### Text and names

- Control characters U+007F to U+009F in a material's text were lost, and line ends and tabs in a dictionary name did not survive. (4fe5c30)
- A character XML 1.0 cannot carry was left out of the text of a style, environment, watermark, texture or hatch pattern with no note. The write now notes how many. (0433deb)
- A material or environment attribute name given twice was written twice. Such a model is refused, as is one with two names that differ by case alone. (4fe5c30)
- The unit in a 2021+ file was written as `Millimeters`, `Centimeters` or `Meters`; SketchUp writes the singular. (6370976)

#### Scenes, camera and layers

- A model with scenes and none selected was written with its last scene selected. (0433deb)
- A scene of a file before 2025 could read as saving an environment, and an empty scene display name as an override. (6370976)
- A camera whose up vector is a rounding step off square to its line of sight was squared up. It is kept as read. (6370976)
- A layer with a line style outside the twelve stock styles made `convert` fail. The style is left out with a note that names the layer. (6370976)
- Writing an older release reported scene environments as dropped for a model that uses none. (6370976)

#### Geometry

- A face's plane was computed anew on every write, which moved most planes by a rounding step. It is written back bit for bit while the face's vertices and normal are as read. (0433deb)

#### Editing a file

- An edit of a 2021+ file with one thumbnail was refused. (4fe5c30)
- `corpus/2027/n-attr-environments.skp` and `n-attr-hatchpatterns.skp` read with a skipped record. Both read whole. (4fe5c30)
- A 2026 file kept the dictionaries of the hatch-pattern and environment lists, which only 2027 holds. Both are left out with a note. (6370976)
- A dictionary flag record longer than four bytes read as 0 with no report. It is read from the low four bytes and reported as `Skipped`. (0cbcc2d)
- An empty coordinate-reference description or map zone was written as an empty record; SketchUp's saves leave it out. (4fe5c30)

#### Speed

- Reading or writing a model with thousands of materials of one name took time that grew with the square of their number. (0433deb)

## [0.6.1] (2026-11-15)

### Added

- `Diagnostic::SlackAfterLastRecord { at, len }` (JSON kind `slack_after_last_record`), informational. `Diagnostic` is not `#[non_exhaustive]`, so an exhaustive `match` on it needs the new arm.

### Fixed

- A file of release 7 that ends on a 4096-byte boundary with the remnant of a longer earlier save after its last record was refused; the bytes are now kept as read, reported as a note, and written back.
- The save history of the files of 2021 and 2022 (entries without a build word) is no longer reported as damaged.
- Files of releases 7 to 2016 whose current view lists a watermark were refused: the 3-byte word shortened before 2017 is the one that precedes the watermark list, not the one after it.

## [0.6.0] (2026-11-06)

SketchUp releases 3 to 2020 are now read and written through the one grammar that held release 2017, and the 2026 container (observed as `{26.2.0}` and `{27.0.267}`) reads and writes as before, with the features it gained after 2017. Releases 2021 to 2025 are supported through the 2026 container (see the support matrix in the README). The public API names the container a file is in, not one release of it.

### Added

- **Reader:** Files of releases 3 to 8, 2013 to 2016 and 2018 to 2020 read whole by the grammar that reads release 2017. `Release` describes each release with one named predicate per measured layout difference, and every release-dependent decision of the grammar, the model reader and the writer goes through it. Each file reproduces byte for byte, and the model of a file of 3 to 2016 is equivalent to the model of the same file saved as 2017, with persistent ids synthesised from store-map slots where a release stores none.
- **Writer:** Any model writes as a file of any release 3 to 2020: `Model::write_as` and `Model::to_release`, with `_with` forms that take a `WriteEnv` for reproducible output, return notes on what the target release cannot hold. `Model::release()` names a stream-container model's release. Every written release up to 2017 was opened and re-saved by SketchUp Make 2017 without a dialog, with matching content, and the files written as 2018, 2019 and 2020 by SketchUp 2027, with matching content apart from the thumbnails it regenerates; `docs/DEVELOPMENT.md` records the method.
- **CLI:** `convert --to` takes a release by year (2013 to 2020) or number (3 to 8, 13 to 20) as well as 2026, and refuses anything else with a usage error. `id` names the release of a stream-container file and whether it reads as a model.
- **C ABI:** `skpwright_write_release(m, path, release)`, returning 3 for a release that is not written.
- **Corpus:** Every release other than 2017 and 2026 has ten committed files (eleven from 2018): the nine-file checkpoint set that covers every feature the 2017 corpus exercises, and `render-aa-off.skp` (2018 to 2020 add `section-plane.skp`). Each was written by SketchUp Make 2017 saving to that release, or by SketchUp 2027 for 2018 to 2020. `corpus/model` holds SketchUp's content dump of every 2017 file as a second oracle beside the COLLADA exports. `corpus/years-run.sha256` pins the same-session saves of the whole 2017 corpus in every release, which stay outside the repository and are read when `SKPWRIGHT_YEARS_DIR` names them.
- **Tests:** A mutation test (`cargo test --release -p skpwright --features mutation --test mutation`) flips each per-release rule at each release other than 2017 and requires a committed file to detect it.
- **Spec:** §14 specifies releases 3 to 2016 as delta rules on the 2017 layout: numbered rules for 2013 to 2016, per-transition rules from release 3 up to 8, a per-release summary, and Appendix C, the schema-by-release class table. The Kaitai grammar gains version-conditional fields.
- **Reader and writer:** Releases 2018, 2019 and 2020 (`{18.0.1}`, `{19.0.1}`, `{20.0.1}`) are the 2017 layout plus a section plane's name and symbol, a count that ends the file, bytes in the display settings (2018, 2019, 2020), a line-style pointer on every layer and the twelve built-in dash patterns (2019), and the layer-folder list with fixed bytes after the active layer (2020). `Release::R2018`, `R2019` and `R2020` join `Release::ALL`, six more predicates carry the rules, and the section planes of those releases read with their names. Spec §14.5; Appendix C lists their version maps.
- **Features:** `Model::features` (`Features`) holds what only files saved after 2017 contain, read from and written to the 2026 container: hatch patterns (and the materials, section planes, instances and display settings that use them), layer folders, layer line styles and page behavior, physically based material properties, environments and the page environments, the coordinate reference system, snaps, Solid Tools results, and the newer page settings. It is empty for every other file. Spec §16.17 to §16.26.
- **Reader:** Rendering options gain ambient occlusion (`ambient_occlusion`, `_distance`, `_intensity`, `_multiplier`, `_color_enabled`, `_color`), `horizon_color` and `default_section_fill_style`; `SceneProperties` gains `ENVIRONMENT` and `POINT_CLOUD_DATA`; `SectionPlane` gains `hatch`; a text's anchor reads kind 7 (a point on a face).
- **Writer:** The encoder reproduces zlib level 9 (the hatch pattern definitions SketchUp 2027 writes) byte for byte, so a changed definition is written back at that level; `Document::carried_streams` now lists only entries at the unobserved flag `0x0004`. Writing a model with features to a stream-container release returns a note for each kind it drops.
- **Writer:** The 2026 container's header carries an integrity word that SketchUp 2027 verifies; `Document::write` computes it for a document that was built or edited (spec §16.15), so files Skpwright writes open in SketchUp 2027 with no warning. The word's `meta.dat` term follows the last four bytes of `meta.dat`, not the version label, so an edited file with any label keeps a valid word.
- **Reader and writer:** The 2026 container's model revision (spec §16.27), the gate SketchUp 2027 applies on opening (the revisions tried, 0 to 18, opened under any version label tried; a hand-edited file of 19 or above was refused by the desktop app and accepted by the web app; no real file above 18 exists). `Model::revision()` and `Document::revision()` give it (`Revision`, with `R17` and `R18`); a newer revision reads as 18 with `Diagnostic::NewerRevision`, and a header byte that disagrees with `meta/meta.dat` is `Diagnostic::RevisionMismatch`. `Model::save_history()` reads the save history (`SaveEntry`: `app`, `time`, `build`), and the writer carries it and records its own save. `Feature` names each kind of post-2017 content with the revision that holds it (`Feature::since`); `Features::used`, `Model::features_used` and `Features::min_revision` / `Model::min_revision` derive the lowest revision a model needs. `Model::to_archive` / `to_archive_with` and `Document::from_model_for` take an `ArchiveTarget`: `ByContent` (what `Model::write` writes: the lowest revision that holds the model, and no lower than the one it was read with) or `Revision(r)` for exactly 17 (`{26.2.0}`, leaving out what only 18 holds, with a note per kind) or 18 (`{27.0.267}`); any other revision is an error. The header byte of a written file equals its `0x74`.
- **Corpus:** `corpus/2027/rev-*.skp`: `f-hatch-pattern.skp` and `corpus/2026/box.skp` with one version field changed (the revision, the header byte, the header label, `0x76`, `0x77`), each recorded with what SketchUp 2027 does on opening it, and SketchUp 2027's re-saves of both; `crates/skpwright/examples/stamp.rs` is the instrument that made them.
- **Reader and writer:** Layer line styles and layer folders read and write in the stream releases that hold them (2019, 2020); a layer's page behavior, a page's own transition and delay times, a camera's image width and a guide's dash pattern (2018 on) in every stream release that stores them; the display-settings block's inserted bytes are placed and typed (the section fill color and switch from 2018, hidden objects from 2020). Guides gain `stipple`, cameras `image_width`; rendering options gain `display_text`, `display_dimensions`, `profiles_only`, `edge_type` and `edges_mode`; `Crs` gains the datums, projection, map unit and unit size, `tgl_id` and calibration file name; `Features` gains `current_style` (the current-settings style record when it is not the plain copy of the active style); attribute dictionaries are read and written on the current style, axes, shadow settings, line styles, scenes, scenes' display settings, layer folders and hatch patterns (new `Owner` variants).
- **Corpus:** Copy Along and Follow Me procedures, one-change files for every field above, and SketchUp 2027's 2018, 2019 and 2020 saves of every 2017 model stay outside the repository (`SKPWRIGHT_POST2017_DIR`, `SKPWRIGHT_TWINS27_DIR`).
- **Tooling:** `catch_unwind` around every C ABI function, a mutation-fuzz robustness test, `fuzz/` targets for cargo-fuzz, a CI workflow, and the `modeldump` example that prints a whole model for comparing files.
- **Corpus:** `corpus/2027` holds files saved by SketchUp 2027, each adding one post-2017 feature or changing one setting of a base model; `corpus/2018`, `corpus/2019` and `corpus/2020` hold the checkpoint sets of those releases.
- **Reader and writer:** `TextDefaults` gains `leader` (Model Info ▸ Text ▸ Leader, view based or pushpin) and `DimensionDefaults` gains `radius_prefix`, `hide_foreshortened` and `hide_small` (Expert Dimension Settings), in both containers and every stream release; `RenderingOptions` gains `dashes` (Edge Settings ▸ Dashes, the byte 2019 adds to the stream's display settings and the 2026 record `0x734c`): both containers read `Some(on)` (a release before 2019 reads `None`) and write `None` as on.
- **Reader and writer:** Attribute dictionaries read and write on the styles of the list, the scenes' shadow and axes settings and on the material, layer, definition, scene, style, line-style, hatch-pattern and environment lists themselves (new `Owner` variants), and the stream container now reads and writes the dictionaries of every settings owner it holds: the list preambles, styles, axes, shadow settings, line styles, scenes and their copies, and layer folders. A stream write notes only the owners no stream record holds. SketchUp 2027 opens the 2019, 2020 and 2026-container files written with them and reads every dictionary back, but a 2019 line style's.
- **Corpus:** `corpus/2027/n-*.skp` (annotation defaults, the dashes switch, the style's modified flag, a diffusion image and an overlay, the dictionaries of the lists); `settings-dictionaries.skp`, `edge-dashes-off.skp` and `annotation-defaults.skp` join the 2019 and 2020 checkpoint sets; `corpus/pairs/save2020` holds the 2020 saves of `n-base`, `n-diffusion-image` and `n-overlay`.
- **Tests:** `post2017_hatch.rs`, `post2017_layers_render.rs`, `post2017_pbr_env.rs` and `post2017_pages_misc.rs` check the files of `corpus/2027` and the model-to-file-to-model round trip of every feature.

### Changed

- **Grammar:** The material, layer, scene, line-style and style lists of the stream container open with entity preambles (§4), which the grammar read as zero runs and a byte of the document's shadow record; the `model_shadow_tail_len` release rule is gone. In 2019 and 2020 the current view's matched-photo pointer follows the line-style list, as `match-photo.skp` of those releases shows; it was read from the bytes in front of the list.
- **Name:** The project is named Skpwright, not OpenSKP. The crates are `skpwright`, `skpwright-cli` and `skpwright-capi`; the command is `skpwright`; the C library is `libskpwright`, its header `include/skpwright.h`, and every C function and type takes the `skpwright_` prefix in place of `openskp_`; the environment variables the tests read start with `SKPWRIGHT_`. Nothing else about any of them changes. The versions already published stay on crates.io as the `openskp` crates.
- **API:** `Document17` is `StreamDocument`, a file of any release 3 to 8 or 2013 to 2020, and its constructors take the release: `StreamDocument::from_model(model, release)` and `from_model_with(model, release, env)`. `Container::Carchive2017` is `Container::Stream`, and `Model::to_json` reports `"stream"` where it reported `"carchive2017"`. `Document` and `Model::write` stay the 2026 defaults.
- **API:** `Model` gains the field `features`, and `RenderingOptions` the eight fields above, so a struct literal that names every field of either stops compiling; `SectionPlane` gains `hatch` (it has a `Default`). The ambient occlusion distance, intensity and multiplier are `f32`, as stored: the 2026 record `0x7386`, undecoded as a `u32` before, is the intensity.
- **API:** `Model` gains `revision` and `save_history`, and `Diagnostic` the variants `RevisionMismatch`, `NewerRevision` and `MalformedMeta` (all informational, and listed in the JSON `diagnostics` of the file that has them), so a struct literal that names every field of `Model` or an exhaustive `match` on `Diagnostic` stops compiling. A model that was read from a 2026-container file is written at the revision of that file unless it needs a newer one; one with a `{27.` version label but read at revision 17 is written as `{26.2.0}` when nothing in it needs 18.
- **Spec:** `meta/meta.dat` `0x78` is the save history, one entry per application that saved the model, not a fixed table; `0x67` is a preview image record, not an entry table (§16.1, §16.27).
- **Reader and writer:** a missing or damaged `meta/meta.dat` is a `Diagnostic::MalformedMeta`, not silence; `Document::write` of an edited document whose `meta/meta.dat` is no longer the third entry (after `remove_entry` of an earlier one) is an error, as the integrity word is not known for that layout.
- **JSON:** `Model::to_json` and `skpwright json` gain `revision` (a number for a 2026-container model, else `null`).
- **JSON:** `Model::to_json` and `skpwright json` gain a `features` object, present only while the model uses a post-2017 feature, and print the `f32` rendering options as the shortest decimal that reads back.
- **C ABI:** `skpwright_write_release` writes releases 2018 to 2020 too (years or numbers 18 to 20) and returns 3 from 2021 on.
- **Format:** Two corrections to the 2017 base layout: the five bytes before the style list are a pointer to the current view's matched photo followed by a three-byte run, and the classification-schema object is the last object of a file.
- **Corpus:** The corpus is laid out by release: `corpus/3` to `corpus/8` and `corpus/2013` to `corpus/2016` beside `corpus/2017` and `corpus/2026`. The COLLADA exports moved from `corpus/2017` to `corpus/model`.
- **Docs:** Every document presents releases 3 to 8 and 2013 to 2020 and the observed 2026 container files as supported, with a support matrix of the evidence per release, names the two containers as the stream container (releases 3 to 2020, spec §2–§14) and the 2026 container (`{26.2.0}`, `{27.0.267}`, §16), and calls the walk for damaged files the byte-scan fallback rather than "legacy". The specification's title drops its two-year parenthetical. The clean-room policy admits SketchUp's Ruby console as an instrument that operates SketchUp, never as evidence for a byte layout.

### Removed

- **API:** `Model::write_2017` (use `write_as(path, Release::R2017)`), `Document17::from_model` and `from_model_with` without a release, `from_model_for` and `from_model_for_with`, `Container::Carchive2017`, and the C ABI's `openskp_write_2017` (use `skpwright_write_release(m, path, 2017)`).

### Fixed

- **Grammar:** A radial dimension that names no edge holds the measured arc after its diameter byte, as the 14 f64 of a `CArcCurve` (spec §10.12, **candidate**, from one third-party 2017 model). The grammar refused a file holding one, and the model fell to the byte-scan fallback with most of its geometry lost; such a file now reads whole and writes back byte for byte. `RadialDimension` gains `arc` (`Option<Arc>`, `None` when `edge` names one; the struct has a `Default`), the JSON a radial dimension's `arc`, and the stream writer writes the arc of a dimension without an edge. The 2026 writer leaves such a dimension out with a note, its 2026 form being unobserved.
- **CLI:** `convert` to the 2026 container prints the writer's notes on what the file could not take, as a conversion to a stream release does.
- **Tests:** The opt-in `external_models` test requires every stream-container model to read whole by the grammar and to write back byte for byte, and every radial dimension to name an edge or hold an arc.

## [0.5.0] (2026-10-11)

OpenSKP writes as well as reads, in both containers. A 2026 file opens as a lossless document and writes back byte for byte, any model writes as a 2026 or a 2017 file that SketchUp opens, and a 2017 file is read by a whole-file grammar that reproduces it byte for byte.

### Added

- **Writer:** A 2026 file opens as a lossless `Document`: the header bytes, every archive entry with its original DEFLATE stream, and `model.dat` as an editable record tree. Writing it back reproduces the file byte for byte, also after every entry is re-encoded, through a zlib-exact encoder. Any `Model` authors a 2026 file with `Document::from_model` or `Model::write`, with persistent ids kept so scenes still name their entities.
- **Writer:** A 2017 file is written whole by a symmetric codec that holds each record layout once. Any `Model` authors a 2017 file with `Document17::from_model` or `Model::write_2017`; `Document17::verify` checks that a file reproduces from its records and `Document17::records` prints them. What the file could not take from the model is listed in `Document17::notes`. `Model::default` starts a model that writes to both containers.
- **Writer:** Surgical edits that change one record and nothing else: vertex coordinates, instance transforms, the hidden flag, layer visibility, definition names, the camera and a solid material's color and opacity. `Document17` offers the same-length subset in place on a 2017 file.
- **Writer:** `WriteEnv` carries the save time and a seed, and `Document::from_model_with` and `Document17::from_model_with` use them, so two writes of one model compare byte for byte and a target without a clock, such as `wasm32-unknown-unknown`, writes instead of panicking. `RenderingOptions::sketchup_default` and `Units::sketchup_default` stand in where a model built in code gives none, so it opens as SketchUp opens a new one.
- **Reader:** A release 17 file is read once, from its header to its last byte, by the grammar that reproduces SketchUp's files. The continuous walk stays for a file the grammar refuses; which reader served a file is a diagnostic (`WholeFile` or `WholeFileRefused` with the reason). The strokes of a sketchy-edge style and a scene's matched photo have layouts and read whole.
- **Model:** What a 2017 file holds is carried through the model and written by both writers: the active layer; the drawing base (layer, material, hidden flag, shadow flags) of texts, dimensions, guides, guide points and section planes; attribute dictionaries of the model, definitions, materials, layers, faces, edges, curves, instances, image placements, section planes, guides, texts, dimensions, vertices and the display settings; previews of the model, each definition and each scene; classification schemas; the definition flag; a placement's GUID and its shadow and lock flags; the current paint material; every style item; relationships between entities; each vertex's inches as the file stores them; the selected scene; a watermark's load time.
- **Model:** Radial dimensions (`Model::radial_dimensions`) and 3D polylines (`GeometryRun::polylines`), read and written in both containers. Curves and arcs, guide points, image placements and definition kinds; vertex persistent ids and curve membership on an edge; guide ids and bounds; section plane names and symbols; text and dimension owners; anchor instance paths; watermark image bytes; texture JPEG quality. The camera's Match Photo aspect ratio and two-point-perspective pan and zoom; a font's model-units height; a text's hidden leader. Attribute values of type `0x09` (seconds since 1970) and `0x12` (a direction) as `Value::Time` and `Value::Direction`.
- **CLI:** `write`, `copy` (`--repack` writes a file anew from its content), `convert` (either container to the other) and `verify` (`--records` prints the records). Help pages, global options and documented exit statuses. An output is written beside its destination and moved into place, so a failure leaves no partial file; a file whose name is not UTF-8 is read and written like any other.
- **C ABI:** `openskp_write` and `openskp_write_2017`.
- **Corpus:** `corpus/pairs` holds the one-change pairs the specification cites: SketchUp Make 2017 pairs, their web-app conversions, the web-app edit chain and the written-and-re-saved probes. Sixteen Make 2017 pairs and their conversions join `corpus/2017` and `corpus/2026`, each isolating one of the new fields.
- **Docs:** `docs/WRITING.md`: what a written file carries, what it leaves behind, what SketchUp requires of a file, and what is unknown.

### Changed

- **API:** A material's opacity reads one minus the stored value, which is its transparency; every writer stores one minus the opacity. Only a value of 0.5 read the same either way, which is why the corpus never showed the difference.
- **API:** Guide coordinates, applied texture sizes and attribute values keep the precision of the file; the JSON output rounds them as before. `MeshFace`, `MeshEdge`, `SectionPlane`, `GuidePoint`, `Mesh`, `ShadowInfo` and the other element types gain fields and a `Default`, so code that builds one by listing every field must name the new ones or use the default. A face whose normal is not a unit vector is refused by both writers.
- **Reader:** Texts and dimension anchors are walked as they stand instead of located by a signature that assumed the default arrow. Attributes that were strings followed by a byte that looked like a value type are no longer read. A file whose first pointer is null has no version map and is refused.
- **Spec:** The grammar corrects the specification: the header offsets; the JPEG quality belongs to the image object; a definition is an entity container like the model; drawbase material and layer are object pointers; a loop carries an outer and a convex flag and its uses run head to tail; anchors name two entities with a path each; styles hold RGBA values of type 5; attribute values of type 5 are f32; release 17.0 declares the definition class with schema 11.
- **CLI:** A model of a 2017 file that only the run-based path could read is no longer written, since that path leaves out what it cannot place. A file of SketchUp 2013 to 2016 or 2018 to 2020 is named as such rather than reported as damaged.
- **Docs:** The descriptions, READMEs, crate docs and SDK guide say that OpenSKP writes as well as reads, in both containers. The C example links `-lopenskp`. Each crate ships the license text.
- **Build:** Clippy is clean on the current stable toolchain and the tree is formatted with rustfmt. `scripts/verify.sh` runs with the system `python3` when no project venv exists.

### Fixed

- **Reader:** Resolving a run's back-reference base on the continuous walk voted every sampled constraint against every entity of its class, which took over a minute on a file of thirty thousand lists. The vote stays exact within a budget and samples beyond it, so every run the corpus has seen resolves bit-identically.
- **Reader:** A shadow study's attributes (two value types the reader did not know) made the grammar give up on a 3D Warehouse bedroom, leaving it to the heuristic walk with no definition names and no placements. Both types are read and written.
- **Writer:** Dimensions keep what they are attached to. The 2017 reader decodes each anchor's instance path and both readers decode the second entity of an anchor where two edges meet, without which the SketchUp web app does not open the file. Both writers register curves by id, so a dimension on an arc's center keeps its target, and write the switch that marks dimensions not anchored to vertices, which every rewrite had lost.
- **Writer:** The 2026 writer emits each definition after the definitions it places, since the web app drops a definition that places one written after it.

## [0.4.1] (2026-09-28)

### Added

- **Reader:** The active section plane of an entity list, on both containers, as `GeometryRun::active_section`: the pid of the plane cutting that run, so a consumer can tell the cutting plane from planes merely placed. A definition's own active plane is not decoded on 2017 and reads `None` there.

## [0.4.0] (2026-09-28)

OpenSKP reads the 2026 container, the one every current SketchUp release saves, into the same model as a 2017 file.

### Added

- **Reader:** The 2026 container (spec §16): the two header strings followed by a ZIP whose `model.dat` is a tree of `u16 tag | u32 length | payload` records, with materials as XML files beside their textures. `read26.rs` builds the same `Model` as the 2017 path, so the CLI, JSON, mesh output and C ABI read 2026 files unchanged. The ZIP reader checks every CRC-32 and refuses entries claiming more than 1 GiB or 100:1 compression. A damaged record keeps everything before it and records the loss as `Diagnostic::Skipped`; a tag the reader does not know is reported, not dropped.
- **Model:** Document settings as typed fields on both paths: camera, rendering options, shadows, units, styles with their watermarks, fonts, texts, dimensions, axes, text and dimension defaults, animation and geo-location. Scenes carry their saved parts, definitions their behavior and timestamp. `model_guid` identifies the model from the header (2017) or `meta/meta.dat` (2026).
- **Model:** `Instance` and `PlacedInstance` carry their persistent id and global map slot, `GeometryRun::sections` lists a run's section planes, `Scene::hidden_layers` resolves the hidden-layer list, a text or dimension `Anchor` names its entity, and `Guide` names its owning definition.
- **Corpus:** `corpus/2026`: every 2017 corpus file converted in the SketchUp web app, plus the benchmark model, so the COLLADA, UV, curve, guide, scene and settings oracles run on both containers. `feature-pack.skp` puts a guide line, a guide point, a section plane, leader and screen text, a dimension and a placed image back to back, so each body length is pinned by the record that follows it.
- **Tests:** An opt-in integration test over a directory named by `OPENSKP_EXTERNAL_MODELS`: every 2017 file there must read on the continuous walk without a desync, and every 2026 conversion beside its original must read equivalent to it.
- **Tools:** `tools/skp26.py` decodes the 2026 container and `tools/skp26_check.py` compares it with the 2017 reader.

### Changed

- **API:** `Container` gains a `Zip` variant and `Model::parse` returns a model for 2026 files instead of an error. `Model::format_guid` is `Model::model_guid: Option<String>` (JSON `"model_guid"`). `Model::scenes` is `Vec<Scene>`, and the settings that lived in the attribute list are typed fields. `Instance` and `PlacedInstance` gain `pid` and `slot`, `GeometryRun` gains `sections`, `Scene` gains `hidden_layers`, `Guide` gains `def_index`.
- **Dependencies:** `miniz_oxide` is the core crate's first runtime dependency, for DEFLATE.
- **Reader:** Materials are walked as the tagged list records they are, which yields exact absolute slots and replaces the byte-scan anchor solve as the first linking tier. The store map takes 64 bytes per slot instead of 256, is sized from the model section and released before textures are copied, and grows fallibly, so a host that cannot hold the model gets an error naming its size instead of an abort.
- **Corpus:** The loose texture images the COLLADA exporter wrote beside the `.dae` files are gone; the texture bytes under test are the ones in the `.skp` files. The third-party theater model is re-authored without its screen image and with generic material names (78 materials, from 81). The corpus README states that embedded textures are third-party content outside the GPL grant.
- **Docs:** The READMEs, SDK guide, spec front matter, crate metadata and CLI describe a reader of current (2026) SketchUp files that also reads the 2017 format.

### Fixed

- **Reader:** Three third-party 2017 files, among them a 464 MB furnished house, dropped the continuous walk into the lossy byte scan. Each failure was a record whose extent had only been pinned at the end of a list: `CRelationship` is a chain node with a nullable next pointer, a definition prelude may declare index 0, `CLayer` ends in a hidden byte, a u16 and a masked pid, `CSkFont` carries a full entity preamble, the root tail opens with a small u32 and two nullable pointers, scene and inline style records carry a pid, and attribute type `0x11` is a 3 × f64 point.
- **Reader:** `CConstructionPoint` ends in one byte after its anchor and `CSectionPlane` at its fourth plane coefficient. With another entity behind either, every later root entity vanished without a diagnostic. The walk now requires the root tail's shape exactly where the root list ends and otherwise falls back with a `ContinuousFallback` diagnostic.
- **Reader:** Guides on the 2017 path are collected from the store map per run; the byte scan only ever found the first guide in a file.

## [0.3.0] (2026-08-07)

### Added

- **Model:** `PlacedInstance::is_group` and `Node::is_group` carry whether the placing entity is a group or a component instance, threaded through `scene()` and reaching `Model::to_json` and `Model::mesh_json`, so the C ABI and CLI see the distinction too. `None` on the byte-scan path, which cannot tell the classes apart.
- **Diagnostics:** `Diagnostic::UnresolvedSharedTexture` records a shared-texture back-reference that could not be resolved to its owning material's image bytes, on every path that can lose it, instead of leaving `image_bytes` silently `None`.

### Changed

- **API:** `PlacedInstance` and `Node` gain `is_group`, and `Diagnostic` gains a variant, so code that builds the structs by listing every field or matches `Diagnostic` exhaustively must name them.

## [0.2.0] (2026-07-08)

### Added

- **Model:** `Material::Textured` gains `opacity`, decoded from the textured record's tail with the same rule as solids: the stored slider value applies only when the use-opacity flag is set.
- **Docs:** Each crate ships a README for its crates.io page.

### Changed

- **API:** The `opacity` field on `Material::Textured` changes the public enum.

### Fixed

- **Reader:** A shared-texture material's back-reference, which names the owning material's image slot, is resolved on the continuous path, so the sharing material carries the owner's image bytes instead of none. The byte-scan path has no global anchor and leaves it unresolved.

## [0.1.4] (2026-07-07)

### Fixed

- **Reader:** A solid material's opacity applies only when the flag byte after it is set. The stored value is the opacity slider's last position, so materials routinely carry a stale 0.0 or 0.5 with the flag off and imported invisible or half-transparent.

## [0.1.3] (2026-07-07)

### Fixed

- **Reader:** Face-material links on production models are exact. The material region is walked as the record sequence it is, replacing slot arithmetic that painted every face of a model with texture-placement holders or renderer dictionaries with the wrong material or none.

## [0.1.2] (2026-07-07)

### Fixed

- **Reader:** Records pinned on a single minimal-corpus instance broke on a 57 MB production model: typed attribute arrays are per-element typed; a `CImage` carries a layer pointer and a placement block and ends at its GUID; `CRelationship` is a full provenance record; a `CComponentDefinition` tail's provenance block is optional when a relationship carries it; `CDimensionLinear`'s tail is structural, not fixed; a `CConstructionLine` tail is 4 bytes, not 7. The continuous walk completes on that model with no desyncs.

## [0.1.1] (2026-07-06)

### Security

- **Reader:** A crafted `.skp` could crash or exhaust memory in the parser: a `CFace` loop count drove an allocation directly, NaN vertex coordinates panicked the outer-ring comparison, and the continuous walk pre-padded its store map from an unbounded file-controlled count. All three are bounded, with a regression test for the allocation guard.

## [0.1.0] (2026-07-06)

The first release: a clean-room specification and reader for the SketchUp 2017 `.skp` format, with the evidence behind both.

### Added

- **Spec:** `docs/SKP_FORMAT.md`: the container and header, the MFC `CArchive` object layer with its single shared store map, the document layout, entity structure, the half-edge geometry kernel, components and transforms, materials and textures, the projective UV model, scale escalations and version scope. Every claim cites corpus evidence; single-instance findings are marked as candidates. `ksy/skp.ksy` parses the header and catalogues every decoded record type, and `scripts/verify.sh` checks it and the reference parser against the corpus.
- **SDK:** The `openskp` crate, a zero-dependency Rust reader: the `CArchive` tag protocol, the continuous single-archive walk with slot-base calibration, per-class body readers with tiered degradation, mesh materialisation with per-corner UVs, and world-space scene composition. Anomalies are recorded as diagnostics, never silent.
- **CLI:** `openskp id | model | json | mesh`: header identification for any SketchUp file, a model summary with diagnostics, and JSON output of the model and meshes.
- **C ABI:** `libopenskp`, a handle-based API declared in `include/openskp.h`, with JSON surfaces for any other language.
- **Corpus:** Minimal-pair `.skp` files authored in SketchUp 2017 with typed exact dimensions and their COLLADA exports as ground truth; the same box saved by SketchUp 2013 to 2016 and by a post-2017 release; and a full-scale home-theater benchmark with its export and entity statistics.
- **Tools:** The Python instruments the format was decoded with, standard library only, including the frozen reference parser that serves as the differential oracle.
- **Docs:** The SDK guide and the development retrospective and roadmap.

[Unreleased]: https://github.com/hew3d/skpwright/compare/v0.11.0...HEAD
[0.11.0]: https://github.com/hew3d/skpwright/compare/v0.10.0...v0.11.0
[0.10.0]: https://github.com/hew3d/skpwright/compare/v0.8.0...v0.10.0
[0.8.0]: https://github.com/hew3d/skpwright/compare/v0.7.1...v0.8.0
[0.7.1]: https://github.com/hew3d/skpwright/compare/v0.7.0...v0.7.1
[0.7.0]: https://github.com/hew3d/skpwright/compare/v0.6.1...v0.7.0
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

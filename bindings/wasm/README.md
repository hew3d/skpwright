<img src="https://raw.githubusercontent.com/hew3d/skpwright/main/brand/banner.png" alt="Skpwright" width="560">

# skpwright

Reads SketchUp `.skp` files and writes them for any release: 3 to 8 and
2013 to 2027. The package is the
[Skpwright](https://github.com/hew3d/skpwright) library compiled to
WebAssembly. It is clean-room: no SketchUp code or SDK is involved. It
has no dependencies and runs in Node 22 or later and in browsers. A
file is read and converted in memory; nothing is sent anywhere.

The package has the whole API of the library: read a file, build or
change a model, check it, write it, and print it as a JSON document
that loads back as the same model.

```
npm install skpwright
```

```js
import { readFileSync, writeFileSync } from "node:fs";
import { inspect, open, targets } from "skpwright";

const bytes = readFileSync("chair.skp");
inspect(bytes);        // { container: "archive", target: "2026", version: "{26.2.0}", revision: 17 }
targets();             // ["3", …, "8", "2013", …, "2027"]

const model = open(bytes);
const { bytes: out, notes, target } = model.convert("2017");
writeFileSync(`chair-${target}.skp`, out);
for (const note of notes) console.warn(note);
model.free();
```

## Build and change a model

```js
import { readFileSync, writeFileSync } from "node:fs";
import { Model, open } from "skpwright";

const model = open(readFileSync("house.skp"));
for (const layer of model.layers()) console.log(layer.id(), layer.name());

const red = model.addMaterial("Red", { r: 200, g: 30, b: 30, a: 255 });
const face = model.addFace("root", [[0, 0, 0], [40, 0, 0], [40, 40, 0], [0, 40, 0]], []);
model.face(face).setFrontMaterial(red);

const { bytes, notes } = model.toBytes({ release: "2017" });
writeFileSync("house-2017.skp", bytes);
model.free();
```

Every call of the Rust API has the same name here in camel case, and
`types/skpwright.d.ts` declares each with its description. The
[guide](https://github.com/hew3d/skpwright/blob/main/docs/SDK.md)
describes them by task.

- `new Model()` is an empty model. `open(bytes)` and
  `Model.parse(bytes)` read a file.
- A kind of entity is a class: `Material`, `Layer`, `Face`.
  `model.material(id)` returns one or `undefined`, and
  `model.materials()` returns them all. Its getters and setters are
  methods: `layer.name()`, `layer.setName("Walls")`.
- A handle is its text, `"material:7"` or `"face:4/3"`. An entity list
  is `"root"` or `"definition:4"`.
- A struct is a plain object with the keys of the JSON document:
  `{ r, g, b, a }`.
- `model.validate()` returns what SketchUp would refuse or change.
  `toBytes` checks the model first; `{ unchecked: true }` skips the
  check.
- `Transform`, `Color`, `Release` and the other value types are objects
  that hold their functions: `Transform.translation([1, 0, 0])`,
  `Release.latest()`.

Lengths are in inches. `INCHES_PER_METER` converts.

## JSON

```js
const text = model.toJson();
const { model: again, notes, labels } = Model.fromJson(text);
```

`toJson()` prints the model as one JSON document, in inches, with every
image inside as base64. `Model.fromJson(text)` loads it back: the
loaded model writes the same file. `labels` maps each `"id"` of the
document to the handle made for it. The schema is
`skpwright/skpwright.schema.json`.

- A document can be edited or written by hand. One that does not fit
  the schema throws with the place in it:
  `/materials/0: the key "name" is missing`.
- `toJsonWith({ binary: false })` prints each byte value as its length.
  That document does not load.
- The document's `carried` string holds what the file had that no key
  shows. It is for the version of the package that wrote it, and a
  load ignores it, with a note, once an element is added, removed or
  moved.
- A JavaScript string holds about 512 million characters. For a larger
  document use `toJsonBytes()` and pass a `Uint8Array` to `fromJson`.

## Interface

The calls of the first versions are unchanged.

| | |
|---|---|
| `version()` | the package version |
| `targets()` | the name of every release a file can be written for, oldest first |
| `inspect(bytes)` | a `FileInfo`, without building a model |
| `open(bytes)` | a `Model` |
| `model.info` | the `FileInfo` of the file it was read from; `null` in each place for a model that was not read from a file |
| `model.defaultTarget()` | `"2027"`, the default target, whatever the file |
| `model.convert(target, env?)` | `{ bytes, notes, target }` |
| `model.toJson()` | the model as a JSON document |
| `model.meshJson()` | meshes and the composed scene as JSON text, in meters; throws when the scene passes a limit or the text is longer than the engine's longest string |
| `model.thumbnail()` | the file's thumbnail, or its preview image when it has none, as stored; `undefined` when it has neither |
| `model.free()` | release the model's memory now; every later call on it and on its entity objects throws. Without it the memory is released when the garbage collector finalizes the object, at a time it chooses |

`bytes` is a `Uint8Array`; a Node `Buffer` is one.

A `FileInfo` is `{ container, target, version, revision }`:

- `container` is `"stream"` for releases up to 2020 and `"archive"` for
  2021 and later.
- `target` is the release the file names itself as, or `null`.
- `version` is the file's version string, such as `{17.3.116}`.
- `revision` is the model revision of an archive file, and `null` for a
  stream file.

`FileInfo` and the result of `convert` are plain objects and pass
through `postMessage`.

## Convert

`model.convert(target)` returns the file's bytes, the notes, and the
target's name. A target name is one of `targets()` and nothing else. Releases 3 to 8 and 2013 to 2020 are written as
the stream container, and 2021 to 2027 as the archive container, each as
one build of its year.

The notes say what the release could not hold, one string per item: for
example persistent ids in a release before 2017, or a feature added
after 2017 in a stream release.

`convert` takes an optional second argument, `{ unixTime, seed }`: the
save time in whole seconds, which must fit an unsigned 32-bit integer,
and a `bigint` seed. With both given, the same model and target write
the same bytes. Without them the save time is the current time and the
seed comes from `crypto.getRandomValues`.

`model.toBytes(options?)` is the same write with typed notes: each has
a `kind`, a `count`, a `subject` and the `message`. Its options are
`{ release, env: { unix_time, seed }, unchecked }`, each optional.

## Errors

Every failure throws a `SkpwrightError`, an `Error` with a `kind`:
`"not_sketch_up"`, `"unsupported_release"`, `"truncated"`, `"damaged"`,
`"limit"`, `"invalid_model"`, `"no_such_entity"`, `"invalid_input"`,
`"io"` or `"internal"`. An unknown target name gives
`unknown target "<name>"`. Bytes that are not a SketchUp file give
`not a SketchUp file`. Any other message is the library's.

`open`, `Model.parse` and `Model.fromJson` take
`{ work, memory }` as a last argument: limits on the work and the
memory of a read. A read that passes one throws with kind `"limit"`.

A read counts its work and its memory and stops at a limit, 8 GiB of
memory in WebAssembly, so that no file can run without end. A read or a
write past a limit throws an `Error` whose message names it.

A file near the 4 GiB a WebAssembly instance can address can end the
instance with a `WebAssembly.RuntimeError`. Make a new instance after
one: the old one is not reliable. In Node, a 395 MB file converts and a
465 MB file does not.

## Builds

The package has three builds with one interface.

- **Node.** `import` and `require` of `skpwright` both resolve to it.
- **Bundler.** Outside Node, `skpwright` resolves to a build that
  imports its `.wasm` file as a module, which needs a bundler that
  supports that. This build has not been run in a bundler.
- **Web.** `skpwright/web` runs in a browser without a bundler. Its
  default export is an async initializer that must resolve before any
  other call:

  ```js
  import init, { open } from "skpwright/web";

  await init();          // fetches the .wasm beside the module
  const model = open(new Uint8Array(await file.arrayBuffer()));
  ```

The entry points are declared through `exports` only. TypeScript finds
the types with `moduleResolution` set to `node16`, `nodenext` or
`bundler`.

## Related

The command-line tool, the Rust crate, the C library, the Python
package and the format specification are in the
[repository](https://github.com/hew3d/skpwright). This package is a
library and does not install the command-line tool.

Skpwright is an independent project, not affiliated with or endorsed by
Trimble. SketchUp is a trademark of Trimble Inc.

## License

GPL-3.0-only.

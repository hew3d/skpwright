<img src="https://raw.githubusercontent.com/hew3d/skpwright/main/brand/banner.png" alt="Skpwright" width="560">

# skpwright

Reads SketchUp `.skp` files and writes them for any release: 3 to 8 and
2013 to 2027. The package is the
[Skpwright](https://github.com/hew3d/skpwright) library compiled to
WebAssembly. It is clean-room: no SketchUp code or SDK is involved. It
has no dependencies and runs in Node 22 or later and in browsers. A
file is read and converted in memory; nothing is sent anywhere.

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

## Interface

| | |
|---|---|
| `version()` | the package version |
| `targets()` | the name of every release a file can be written for, oldest first |
| `inspect(bytes)` | a `FileInfo`, without building a model |
| `open(bytes)` | a `Model` |
| `model.info` | the `FileInfo` of the file it was read from |
| `model.defaultTarget()` | `"2027"`, the default target, whatever the file |
| `model.convert(target, env?)` | `{ bytes, notes, target }` |
| `model.toJson()` | the whole model as JSON text |
| `model.meshJson()` | meshes and the composed scene as JSON text |
| `model.thumbnail()` | the file's thumbnail, or its preview image when it has none, as stored; `undefined` when it has neither |
| `model.free()` | release the model's memory now; without it the memory is released when the garbage collector finalizes the object, at a time it chooses |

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

## Errors

Every failure throws an `Error`. An unknown target name gives
`unknown target "<name>"`. Bytes that are not a SketchUp file give
`not a SketchUp file`. Any other message is the library's.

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

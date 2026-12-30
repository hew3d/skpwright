<img src="https://raw.githubusercontent.com/hew3d/skpwright/main/brand/banner.png" alt="Skpwright" width="560">

# skpwright

Reads SketchUp `.skp` files and writes them for any release: 3 to 8 and
2013 to 2027. The package is the
[Skpwright](https://github.com/hew3d/skpwright) library as a native
module. It is clean-room: no SketchUp code or SDK is involved. It needs
Python 3.10 or later and has no dependencies.

The package has the whole API of the library: read a file, build or
change a model, check it, write it, and print it as a JSON document
that loads back as the same model.

```
pip install skpwright
```

```python
import skpwright

skpwright.inspect("chair.skp")
# FileInfo(container='archive', target='2026', version='{26.2.0}', revision=17)

# One call: read, convert, write. Returns the notes.
notes = skpwright.convert("chair.skp", "chair-2017.skp", "2017")

# Or keep the model and write it more than once.
model = skpwright.open("chair.skp")
data, notes = model.convert("2024")          # bytes, list[str]
model.save("chair-8.skp", "8", force=True)
```

## Build and change a model

```python
import skpwright

model = skpwright.open("house.skp")
for layer in model.layers():
    print(layer.id(), layer.name())

red = model.add_material("Red", {"r": 200, "g": 30, "b": 30, "a": 255})
face = model.add_face("root", [(0, 0, 0), (40, 0, 0), (40, 40, 0), (0, 40, 0)], [])
model.face(face).set_front_material(red)

notes = model.write("house-2024.skp", {"release": "2024"})
```

Every call of the Rust API has the same name here, and the package's
type stubs declare each with its description. The
[guide](https://github.com/hew3d/skpwright/blob/main/docs/SDK.md)
describes them by task.

- `skpwright.Model()` is an empty model. `skpwright.open(source)`,
  `Model.read(path)` and `Model.parse(data)` read a file.
- A kind of entity is a class: `Material`, `Layer`, `Face`.
  `model.material(id)` returns one or `None`, and `model.materials()`
  returns them all. Its getters and setters are methods:
  `layer.name()`, `layer.set_name("Walls")`.
- A handle is its text, `"material:7"` or `"face:4/3"`. An entity list
  is `"root"` or `"definition:4"`.
- A struct is a `dict` with the keys of the JSON document, typed as a
  `TypedDict`. Lengths are in inches;
  `skpwright.INCHES_PER_METER` converts.
- `model.validate()` returns what SketchUp would refuse or change. A
  write checks the model first; `{"unchecked": True}` skips the check.
- `model.write(path, options)` replaces a file that exists and returns
  typed notes: each is a `dict` with `kind`, `count`, `subject` and
  `message`. `model.to_bytes(options)` returns `{"bytes", "notes"}`.
  The options are `{"release", "env", "unchecked"}`, each optional; an
  `env` is `{"unix_time", "seed"}` and makes the bytes repeatable.
- The functions of a value type are in a submodule:
  `skpwright.transform.translation((1, 0, 0))`,
  `skpwright.release.latest()`.

## JSON

```python
text = model.to_json()
loaded = skpwright.Model.from_json(text)
again, notes, labels = loaded["model"], loaded["notes"], loaded["labels"]
```

`to_json()` prints the model as one JSON document, in inches, with
every image inside as base64. `Model.from_json(text)` loads it back:
the loaded model writes the same file. `labels` maps each `"id"` of the
document to the handle made for it. The schema is in the package as
`skpwright.schema.json`.

- A document can be edited or written by hand. One that does not fit
  the schema raises `skpwright.Error` with the place in it:
  `/materials/0: the key "name" is missing`.
- `to_json_with({"binary": False})` prints each byte value as its
  length. That document does not load.
- The document's `carried` string holds what the file had that no key
  shows. It is for the version of the package that wrote it, and a
  load ignores it, with a note, once an element is added, removed or
  moved.
- `to_json_bytes()` gives the document as `bytes`, and `from_json`
  takes `bytes` too.

## Interface

The calls of the first versions are unchanged.

| | |
|---|---|
| `skpwright.__version__` | the package version |
| `skpwright.TARGETS` | the name of every release a file can be written for, oldest first |
| `skpwright.inspect(source)` | a `FileInfo`, without building a model |
| `skpwright.open(source)` | a `Model` |
| `skpwright.convert(source, dest, to, *, force=False)` | read `source`, write it to `dest` for the release `to`, return the notes |
| `model.info` | the `FileInfo` of the file it was read from; `None` in each place for a model that was not read from a file |
| `model.default_target()` | `"2027"`, the default target, whatever the file |
| `model.convert(to)` | `(bytes, notes)` |
| `model.save(path, to, *, force=False)` | write the file, return the notes |
| `model.to_json()` | the model as a JSON document |
| `model.mesh_json()` | meshes and the composed scene as JSON text, in meters; raises `skpwright.Error` when the scene passes a limit |
| `model.thumbnail()` | the file's thumbnail, or its preview image when it has none, as stored; `None` when it has neither |

`source` is a path (`str` or `os.PathLike`) or the file's content as
`bytes`. Only `bytes` is taken as content: a `bytearray` or a
`memoryview` raises `TypeError`.

A `FileInfo` has four attributes:

- `container` is `"stream"` for releases up to 2020 and `"archive"` for
  2021 and later.
- `target` is the release the file names itself as, or `None`.
- `version` is the file's version string, such as `{17.3.116}`.
- `revision` is the model revision of an archive file, and `None` for a
  stream file.

## Convert

`to` is one of `skpwright.TARGETS` and nothing else. Releases 3 to 8 and 2013 to 2020 are written as the stream
container, and 2021 to 2027 as the archive container, each as one build
of its year.

The notes say what the release could not hold, one string per item: for
example persistent ids in a release before 2017, or a feature added
after 2017 in a stream release.

`save` and the module-level `convert` refuse to replace anything that
exists at the destination unless `force=True`.

## Errors

`skpwright.Error` has a `kind`: `"not_sketch_up"`,
`"unsupported_release"`, `"truncated"`, `"damaged"`, `"limit"`,
`"invalid_model"`, `"no_such_entity"`, `"invalid_input"`, `"io"` or
`"internal"`. `open`, `Model.read`, `Model.parse` and `Model.from_json`
take `{"work", "memory"}` as a last argument: limits on the work and
the memory of a read. A read that passes one raises with kind
`"limit"`.

`convert`, `save` and the module-level functions also raise these:

| exception | raised when |
|---|---|
| `ValueError` | `to` names no release; checked before anything is read or written |
| `FileExistsError` | the destination exists and `force` is not set |
| `OSError` and its subclasses | a file cannot be read or written (`FileNotFoundError`, `PermissionError`, …) |
| `skpwright.Error` | the bytes are not a SketchUp file, a read or a write passed a limit, or the library fails |

A read counts its work and its memory and stops at a limit, so that no
file can run without end. The package uses the library's defaults. They
are sized so that no real file measured reaches them, not to protect a
machine with little memory. The message names the limit.

## Threads

A `Model` can be used from several threads. Calls that read it may
overlap. A call that changes it while another call on it runs raises
`RuntimeError`. Reading, loading, converting and writing release the
global interpreter lock.

## Related

The command-line tool, the Rust crate, the C library, the JavaScript
package and the format specification are in the
[repository](https://github.com/hew3d/skpwright). This package is a
library and does not install the command-line tool.

Skpwright is an independent project, not affiliated with or endorsed by
Trimble. SketchUp is a trademark of Trimble Inc.

## License

GPL-3.0-only.

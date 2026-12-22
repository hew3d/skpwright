<img src="https://raw.githubusercontent.com/hew3d/skpwright/main/brand/banner.png" alt="Skpwright" width="560">

# skpwright

Reads SketchUp `.skp` files and writes them for any release: 3 to 8 and
2013 to 2027. The package is the
[Skpwright](https://github.com/hew3d/skpwright) library as a native
module. It is clean-room: no SketchUp code or SDK is involved. It needs
Python 3.10 or later and has no dependencies.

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

## Interface

| | |
|---|---|
| `skpwright.__version__` | the package version |
| `skpwright.TARGETS` | the name of every release a file can be written for, oldest first |
| `skpwright.inspect(source)` | a `FileInfo`, without building a model |
| `skpwright.open(source)` | a `Model` |
| `skpwright.convert(source, dest, to, *, force=False)` | read `source`, write it to `dest` for the release `to`, return the notes |
| `model.info` | the `FileInfo` of the file it was read from |
| `model.default_target()` | `"2027"`, the default target, whatever the file |
| `model.convert(to)` | `(bytes, notes)` |
| `model.save(path, to, *, force=False)` | write the file, return the notes |
| `model.to_json()` | the whole model as JSON text |
| `model.mesh_json()` | meshes and the composed scene as JSON text |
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

| exception | raised when |
|---|---|
| `ValueError` | `to` names no release; checked before anything is read or written |
| `FileExistsError` | the destination exists and `force` is not set |
| `OSError` and its subclasses | a file cannot be read or written (`FileNotFoundError`, `PermissionError`, …) |
| `skpwright.Error` | the bytes are not a SketchUp file, or the library fails |

## Threads

A `Model` does not change after it is read and can be used from several
threads. Reading, converting and saving release the global interpreter
lock.

## Related

The command-line tool, the Rust crate, the C library, the JavaScript
package and the format specification are in the
[repository](https://github.com/hew3d/skpwright). This package is a
library and does not install the command-line tool.

Skpwright is an independent project, not affiliated with or endorsed by
Trimble. SketchUp is a trademark of Trimble Inc.

## License

GPL-3.0-only.

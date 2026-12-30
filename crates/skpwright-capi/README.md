<img src="https://raw.githubusercontent.com/hew3d/skpwright/main/brand/banner.png" alt="Skpwright" width="560">

# skpwright-capi

C ABI for [skpwright](https://crates.io/crates/skpwright), the clean-room reader
and writer for SketchUp `.skp` files of every release: 3 to 8 and 2013
to 2027. Builds `libskpwright` as a static and a shared library with a
plain-C header
([`include/skpwright.h`](https://github.com/hew3d/skpwright/blob/main/crates/skpwright-capi/include/skpwright.h)).
Any language with a C FFI and a JSON parser can read, build, change and
write `.skp` files through it.

The library has every call of the Rust API, declared in
`include/skpwright_api.h`, which `skpwright.h` includes:

```c
skpwright_model *m = NULL;
if (skpwright_model_read("house.skp", &m) != 0) {
    fprintf(stderr, "%d: %s\n", skpwright_last_error_kind(), skpwright_last_error());
    return 1;
}

skpwright_material_id_t red;
skpwright_model_add_material(m, "Red", "{\"r\":200,\"g\":30,\"b\":30,\"a\":255}", &red);

const double square[] = {0, 0, 0,  40, 0, 0,  40, 40, 0,  0, 40, 0};
skpwright_face_id_t face;
skpwright_model_add_face(m, "root", square, 4, NULL, NULL, 0, &face);
skpwright_face_set_front_material(m, face, &red);

char *notes = NULL;
skpwright_model_write(m, "house-2017.skp", "{\"release\":\"2017\"}", &notes);
skpwright_string_free(notes);
skpwright_free(m);
```

- **Results.** A function returns 0, or 100 plus the number of a
  `skpwright_error_kind_t`, and gives its value through its last
  parameters. `skpwright_last_error` has the message.
- **Handles** are small structs passed by value, one type per kind:
  `skpwright_face_id_t`, `skpwright_material_id_t`. An entity list is
  the text `"root"` or `"definition:4"`.
- **Structured values and options** are JSON text in the shape of the
  JSON document: a color, a camera, `{"release":"2017"}`.
- **Memory.** Free a string with `skpwright_string_free`, a list with
  `skpwright_list_free` and bytes with `skpwright_buffer_free`.
- **JSON.** `skpwright_model_to_json` prints a model as a JSON document
  and `skpwright_model_from_json` loads one back as the same model. The
  schema is `skpwright.schema.json`, at the top level of a release
  archive.

The head of `skpwright_api.h` states the rules in full, and the
[guide](https://github.com/hew3d/skpwright/blob/main/docs/SDK.md)
describes the calls by task.

The functions of the first versions are unchanged:

- **Read:** `skpwright_open` and `skpwright_parse` give a model handle;
  `skpwright_model_json` gives the model as a JSON document and
  `skpwright_mesh_json` its meshes as JSON, each owned by the handle
  and valid until the next call that changes or frees the model;
  `skpwright_source` names the release the file
  came from.
  `skpwright_mesh_json` returns `NULL` when the scene passes a limit.
- **Write:** `skpwright_write_target` writes a file for a release named
  as text (`"8"`, `"2017"`, `"2024"`), `skpwright_write_release` takes
  the release as a number, and `skpwright_write_buffer` writes to
  memory. Releases up to 2020 are written as the stream container, and
  2021 to 2027 as the 2026 container, each as one build of its year.
  `skpwright_write` writes release 2027, the default target.
- **Notes and errors:** `skpwright_last_notes` lists what the last
  write could not hold, and `skpwright_last_error` gives the message of
  the calling thread's last failed call.

The header documents return codes, pointer lifetimes and threading.

```sh
cargo build -p skpwright-capi --release
cc crates/skpwright-capi/examples/smoke.c \
   -I crates/skpwright-capi/include \
   -L target/release -lskpwright \
   -o skpwright_smoke
LD_LIBRARY_PATH=target/release \
   ./skpwright_smoke corpus/2017/box.skp smoke-out.skp
```

The smoke test prints what the library reads from the first file,
converts it in memory to a 2026 file and saves that at the second path.

This is the build in the source tree. On Linux and macOS, with both
libraries in `target/release`, `-lskpwright` links the shared one. On
Linux it is found at run time through `LD_LIBRARY_PATH`; on macOS its
install name is its build path. Link `libskpwright.a` directly for a
binary that runs anywhere.

A release archive carries `skpwright.pc` at its top level, beside
`include/` and `lib/`, so an unpacked archive works with pkg-config:

```sh
export PKG_CONFIG_PATH=/absolute/path/to/unpacked-archive
cc app.c $(pkg-config --cflags --libs skpwright) -o app
```

Give `PKG_CONFIG_PATH` as an absolute path. On Linux and macOS the
flags link the shared library when both are present, and record the
archive's `lib/` directory as an rpath, so the program runs without
`LD_LIBRARY_PATH` or `DYLD_LIBRARY_PATH`. With a relative
`PKG_CONFIG_PATH` the rpath is relative too, and the program finds the
library only when run from the directory it was built in.

The program can be moved on the same machine. It stops finding the
library when the archive's `lib/` directory is moved or is absent, as
on another machine: install the shared library where the loader looks,
or give the program an rpath of its own.

For a static link on Linux and macOS, name `lib/libskpwright.a` itself
and add the system libraries that `pkg-config --static --libs
skpwright` lists after `-lskpwright`.

A Windows archive holds `lib/skpwright.lib` (the static library),
`lib/skpwright.dll` and `lib/skpwright.dll.lib` (the DLL's import
library): name the one to link. A program linked to the DLL needs
`skpwright.dll` beside it or on `PATH`.

No Trimble SDK anywhere in its lineage; the format specification and
evidence corpus live in the
[repository](https://github.com/hew3d/skpwright).

## License

GPL-3.0-only.

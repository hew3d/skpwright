<img src="https://raw.githubusercontent.com/hew3d/skpwright/main/brand/banner.png" alt="Skpwright" width="560">

# skpwright-capi

C ABI for [skpwright](https://crates.io/crates/skpwright), the clean-room reader
and writer for SketchUp `.skp` files of every release: 3 to 8 and 2013
to 2027. Builds `libskpwright` as a static and a shared library with a
plain-C header
([`include/skpwright.h`](https://github.com/hew3d/skpwright/blob/main/crates/skpwright-capi/include/skpwright.h)).
Any language with a C FFI and a JSON parser can read and write `.skp`
files through it.

- **Read:** `skpwright_open` and `skpwright_parse` give a model handle;
  `skpwright_model_json` and `skpwright_mesh_json` give the model and
  its meshes as JSON; `skpwright_source` names the release the file
  came from.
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

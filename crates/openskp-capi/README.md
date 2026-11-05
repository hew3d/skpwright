# openskp-capi

C ABI for [openskp](https://crates.io/crates/openskp), the clean-room
reader and writer for SketchUp `.skp` files: stream-container releases
3 to 8 and 2013 to 2020, and the 2026 container as saved by SketchUp 2026
and 2027 (releases 2021 to 2025 are unobserved). Builds `libopenskp` as a static and shared library
with a plain-C header
([`include/openskp.h`](https://github.com/hew3d/openskp/blob/main/crates/openskp-capi/include/openskp.h)),
exposing model parsing, JSON output of the model and its meshes, and
writing a model as a file: `openskp_write` (2026 container) and
`openskp_write_release` (any stream release 3 to 2020). Any language with a C
FFI and a JSON parser can read and write `.skp` files through it.

```sh
cargo build -p openskp-capi --release
cc crates/openskp-capi/examples/smoke.c \
   -I crates/openskp-capi/include \
   -L target/release -lopenskp \
   -o openskp_smoke
./openskp_smoke corpus/2017/box.skp
```

With both libraries in `target/release`, `-lopenskp` links the shared
one, whose install name is its build path; link `libopenskp.a` directly
for a binary that runs anywhere.

No Trimble SDK anywhere in its lineage; the format specification and
evidence corpus live in the
[repository](https://github.com/hew3d/openskp).

## License

GPL-3.0-only.

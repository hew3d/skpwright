# openskp-capi

C ABI for [openskp](https://crates.io/crates/openskp), the clean-room
reader and writer for SketchUp `.skp` files of every release: 3 to 8,
2013 to 2017 and 2026. Builds `libopenskp` as a static and shared library
with a plain-C header
([`include/openskp.h`](https://github.com/hew3d/openskp/blob/main/crates/openskp-capi/include/openskp.h)),
exposing model parsing, JSON output of the model and its meshes, and
writing a model as a file of any release: `openskp_write` (2026) and
`openskp_write_release` (any release 3 to 2017). Any language with a C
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

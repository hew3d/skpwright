# openskp-capi

C ABI for [openskp](https://crates.io/crates/openskp), the clean-room
reader and writer for SketchUp `.skp` files (the SketchUp 2026 container
and the 2017 format). Builds `libopenskp` as a static and shared library
with a plain-C header
([`include/openskp.h`](https://github.com/hew3d/openskp/blob/main/crates/openskp-capi/include/openskp.h)),
exposing model parsing, JSON output of the model and its meshes, and
writing a model as a 2026 or 2017 file — any language with a C FFI and
a JSON parser can read `.skp` files through it.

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

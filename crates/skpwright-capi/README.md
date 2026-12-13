# skpwright-capi

C ABI for [skpwright](https://crates.io/crates/skpwright), the clean-room reader
and writer for SketchUp `.skp` files: releases 3 to 8 and 2013 to 2020 (the
stream container) and 2021 to 2027 (the 2026 container). Builds `libskpwright` as a static and shared
library with a plain-C header
([`include/skpwright.h`](https://github.com/hew3d/skpwright/blob/main/crates/skpwright-capi/include/skpwright.h)),
exposing model parsing, JSON output of the model and its meshes, and writing a
model as a file: `skpwright_write` (the 2026 container, by content) and
`skpwright_write_release` (any release 3 to 8 or 2013 to 2027). Any language with a C
FFI and a JSON parser can read and write `.skp` files through it.

```sh
cargo build -p skpwright-capi --release
cc crates/skpwright-capi/examples/smoke.c \
   -I crates/skpwright-capi/include \
   -L target/release -lskpwright \
   -o skpwright_smoke
./skpwright_smoke corpus/2017/box.skp
```

With both libraries in `target/release`, `-lskpwright` links the shared
one, whose install name is its build path; link `libskpwright.a` directly
for a binary that runs anywhere.

No Trimble SDK anywhere in its lineage; the format specification and
evidence corpus live in the
[repository](https://github.com/hew3d/skpwright).

## License

GPL-3.0-only.

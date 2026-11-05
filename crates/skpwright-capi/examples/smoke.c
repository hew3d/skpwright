/* Minimal C consumer of libskpwright.
 *
 * Build (from repo root):
 *   cargo build -p skpwright-capi --release
 *   cc crates/skpwright-capi/examples/smoke.c \
 *      -I crates/skpwright-capi/include \
 *      -L target/release -lskpwright \
 *      -o /tmp/skpwright_smoke
 *   /tmp/skpwright_smoke corpus/2017/box.skp
 *
 * On macOS you may need: -framework CoreFoundation (not required for this crate).
 */
#include <stdio.h>
#include "skpwright.h"

int main(int argc, char **argv) {
    if (argc < 2) {
        fprintf(stderr, "usage: %s <file.skp>\n", argv[0]);
        return 2;
    }
    skpwright_model *m = skpwright_open(argv[1]);
    if (!m) {
        fprintf(stderr, "failed to open %s\n", argv[1]);
        return 1;
    }
    printf("definitions:   %zu\n", skpwright_definition_count(m));
    printf("geometry runs: %zu\n", skpwright_geometry_run_count(m));
    printf("json:\n%s\n", skpwright_model_json(m));
    skpwright_free(m);
    return 0;
}

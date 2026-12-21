/* Minimal C consumer of libskpwright.
 *
 * Build (from repo root):
 *   cargo build -p skpwright-capi --release
 *   cc crates/skpwright-capi/examples/smoke.c \
 *      -I crates/skpwright-capi/include \
 *      -L target/release -lskpwright \
 *      -o target/skpwright_smoke
 *   LD_LIBRARY_PATH=target/release \
 *      target/skpwright_smoke corpus/2017/box.skp target/smoke-out.skp
 *
 * Against an installed library, take the compiler and linker flags from
 * `pkg-config --cflags --libs skpwright`.
 *
 * It prints what the library reads from the first file, then converts it in
 * memory to a 2026 file and saves that buffer to the second path.
 *
 * On macOS you may need: -framework CoreFoundation (not required for this crate).
 */
#include <stdio.h>
#include "skpwright.h"

int main(int argc, char **argv) {
    if (argc != 3) {
        fprintf(stderr, "usage: %s <in.skp> <out.skp>\n", argv[0]);
        return 2;
    }
    skpwright_model *m = skpwright_open(argv[1]);
    if (!m) {
        fprintf(stderr, "failed to open %s: %s\n", argv[1], skpwright_last_error());
        return 1;
    }
    const char *source = skpwright_source(m);
    printf("library:       %s\n", skpwright_version());
    printf("source:        %s\n", source ? source : "unknown");
    printf("definitions:   %zu\n", skpwright_definition_count(m));
    printf("geometry runs: %zu\n", skpwright_geometry_run_count(m));
    printf("json:\n%s\n", skpwright_model_json(m));

    unsigned char *buf = NULL;
    size_t len = 0;
    int code = skpwright_write_buffer(m, "2026", &buf, &len);
    if (code != 0) {
        fprintf(stderr, "failed to convert (%d): %s\n", code, skpwright_last_error());
        skpwright_free(m);
        return 1;
    }
    const char *notes = skpwright_last_notes(m);
    if (notes && notes[0] != '\0') {
        fprintf(stderr, "notes:\n%s\n", notes);
    }
    skpwright_free(m);

    int status = 0;
    FILE *f = fopen(argv[2], "wb");
    if (!f) {
        perror(argv[2]);
        status = 1;
    } else {
        size_t written = fwrite(buf, 1, len, f);
        if (fclose(f) != 0 || written != len) {
            perror(argv[2]);
            status = 1;
        } else {
            printf("wrote:         %s (%zu bytes)\n", argv[2], len);
        }
    }
    skpwright_buffer_free(buf, len);
    return status;
}

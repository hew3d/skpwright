/* skpwright.h — C ABI for reading and writing SketchUp .skp files of every
 * release: 3 to 8 and 2013 to 2027. Releases up to 2020 use the stream
 * container, and 2021 to 2027 the 2026 container.
 *
 * Link against libskpwright, the static library (libskpwright.a) or the
 * shared one, built from crates/skpwright-capi. All decoding and encoding
 * lives in the Rust core; this is a binding only. With pkg-config, take the
 * flags from `pkg-config --cflags --libs skpwright`. On Linux and macOS,
 * where both libraries are present, -lskpwright links the shared one; for
 * a static link there, name libskpwright.a itself and add the system
 * libraries that `pkg-config --static --libs skpwright` lists after
 * -lskpwright. A Windows archive holds skpwright.lib (the static library),
 * skpwright.dll and skpwright.dll.lib (the DLL's import library): name the
 * one to link.
 *
 * Lifecycle:
 *   skpwright_model *m = skpwright_open("model.skp");   // or skpwright_parse(buf, len)
 *   if (m) {
 *       const char *json = skpwright_model_json(m);   // owned by m
 *       ...
 *       skpwright_free(m);
 *   } else {
 *       fprintf(stderr, "%s\n", skpwright_last_error());
 *   }
 *
 * Threads: a handle is used by one thread at a time. A caller that hands a
 * handle to another thread must synchronize the hand-over. Different
 * threads may use their own handles at once. The error message is per
 * thread.
 *
 * Errors: a function that fails sets the calling thread's error message,
 * read with skpwright_last_error. A NULL handle is a failure for every
 * function that takes one except skpwright_free, the accessors and the
 * counts included. Successful calls leave the message alone, so read it
 * only after a failure. A NULL return that is an answer rather than a
 * failure (skpwright_last_notes before any write, skpwright_source for a
 * model that names no release) does not set it.
 *
 * Return codes of the write functions:
 *   0  written
 *   1  a NULL argument, or a path that is not UTF-8
 *   2  an I/O error, or a model that cannot be written
 *   3  a release or target name that is not one (a target name that is not
 *      UTF-8 is 3 as well)
 *
 * Pointers and lifetimes:
 *   - Strings from skpwright_model_json and skpwright_mesh_json are owned by
 *     the handle and valid until the next call that changes the model, or
 *     skpwright_free. The calls that change it are those of skpwright_api.h
 *     that take a skpwright_model * without const. One that is refused leaves
 *     the strings valid, unless its kind is SKPWRIGHT_ERROR_KIND_LIMIT or
 *     SKPWRIGHT_ERROR_KIND_INTERNAL: it may have changed something before it
 *     failed. Such a string may be an argument of a call that changes the
 *     model.
 *   - The string from skpwright_last_notes is owned by the handle and valid
 *     until the next successful write through that handle, or skpwright_free.
 *   - skpwright_source and skpwright_version return static strings, valid for
 *     the life of the program, even after skpwright_free.
 *   - The string from skpwright_last_error is owned by the calling thread and
 *     valid until that thread's next call into the library.
 *   - A buffer from skpwright_write_buffer belongs to the caller, outlives the
 *     handle, and is freed with skpwright_buffer_free.
 */
#ifndef SKPWRIGHT_H
#define SKPWRIGHT_H

#include <stddef.h>

#ifdef __cplusplus
extern "C" {
#endif

/* Opaque parsed-model handle. */
typedef struct SkpwrightModel skpwright_model;

/* The version of the library, e.g. "0.6.1". Static. */
const char *skpwright_version(void);

/* The message of the most recent failed call on the calling thread, by any
 * function of the library, skpwright_open and skpwright_parse included.
 * Empty before any failure. Valid until the calling thread's next call into
 * the library. */
const char *skpwright_last_error(void);

/* Parse from a filesystem path (NUL-terminated UTF-8). NULL on error. */
skpwright_model *skpwright_open(const char *path);

/* Parse from an in-memory buffer of len bytes. NULL on error. */
skpwright_model *skpwright_parse(const unsigned char *data, size_t len);

/* The release the model names itself as: "3" to "8", or "2013" to "2027",
 * from its container and version string. Static. NULL if the model names
 * no release, which is not a failure. NULL for a NULL m, which is. */
const char *skpwright_source(const skpwright_model *m);

/* Whole model as NUL-terminated UTF-8 JSON, owned by m (valid until the next
 * call that changes m, or skpwright_free): definitions, instances, geometry-run topology, materials,
 * layers, scenes, guides, attributes, images, document settings (camera,
 * rendering options, shadows, units, styles, watermarks, fonts, texts,
 * dimensions), and any desync diagnostics. See docs/SDK.md for the full key
 * list. NULL if m is NULL. */
const char *skpwright_model_json(skpwright_model *m);

/* Concrete mesh as NUL-terminated UTF-8 JSON, owned by m (valid until the next
 * call that changes m, or skpwright_free): per-run vertices (meters) / edges / faces (ordered rings),
 * plus the composed "scene" leaves (run index + row-major 4x4 world matrix
 * + inherited material slot) for world-space assembly. NULL if m is NULL,
 * and also when the mesh cannot be produced (a limit was reached): the error
 * is then set, as skpwright_last_error reports, and nothing is kept, so a
 * later call tries again. */
const char *skpwright_mesh_json(skpwright_model *m);

/* Write the model as a SketchUp 2027 .skp file, the latest release and the
 * default target, whatever release the model was read from. It is the same
 * as skpwright_write_target with "2027". skpwright_write_release and
 * skpwright_write_target write a given release instead.
 *
 * Returns 0 on success, 1 for a NULL argument or a path that is not UTF-8,
 * 2 for an I/O error or a model that cannot be written. The notes of a
 * successful write are kept on the handle (skpwright_last_notes). */
int skpwright_write(const skpwright_model *m, const char *path);

/* Write the model as a .skp file of a SketchUp release: `release` is a year,
 * 2013 to 2020 for the stream container or 2021 to 2027 for the 2026
 * container (that year's row, with what the row does not hold left out); a
 * stream release may also be given as 3 to 8. 2017 gives the file SketchUp
 * 2017 and every later release open. Any other value is refused, the numbers
 * 9 to 27 included.
 *
 * Returns 0 on success, 1 for a NULL argument or a path that is not UTF-8,
 * 2 for an I/O error or a model that cannot be written, 3 for a release
 * that is not written. The notes of a successful write are kept on the
 * handle (skpwright_last_notes). They say what the release could not hold,
 * such as persistent ids before 2017 or features added after 2017. */
int skpwright_write_release(const skpwright_model *m, const char *path,
                            unsigned int release);

/* Write the model as a .skp file of the release target names at path.
 * `target` is "3" to "8" or "2013" to "2027", and nothing else. "3" to
 * "2020" write the stream container. "2021" to "2027" write the 2026
 * container as that year's row. skpwright_write is the same with "2027".
 *
 * Returns 0 on success, 1 for a NULL argument or a path that is not UTF-8,
 * 2 for an I/O error or a model that cannot be written, 3 for a target name
 * that is not one (one that is not UTF-8 included). The notes of a
 * successful write are kept on the handle (skpwright_last_notes). */
int skpwright_write_target(const skpwright_model *m, const char *path,
                           const char *target);

/* Write the model, for the target named as in skpwright_write_target, to a
 * buffer instead of a file. On success, returns 0, *out points to the bytes
 * and *len is their count. Free the buffer with skpwright_buffer_free(*out,
 * *len). The buffer belongs to the caller and outlives the handle.
 *
 * Returns 0 on success, 1 for a NULL argument (m, target, out or len), 2 for
 * a model that cannot be written, 3 for a target name that is not one. On
 * any failure *out is set to NULL and *len to 0; when only one of out and
 * len is NULL, the other is still set. The notes of a successful write are
 * kept on the handle (skpwright_last_notes). */
int skpwright_write_buffer(const skpwright_model *m, const char *target,
                           unsigned char **out, size_t *len);

/* Free a buffer from skpwright_write_buffer, with the length it gave. A NULL
 * buf does nothing. */
void skpwright_buffer_free(unsigned char *buf, size_t len);

/* The notes of the last successful write through m by any of the four write
 * functions, one note per line, an empty string when there were none. NULL
 * before any successful write, which is not a failure. NULL for a NULL m,
 * which is. Valid until the next successful write through m, or
 * skpwright_free. */
const char *skpwright_last_notes(const skpwright_model *m);

/* Number of component/group definitions. 0 if m is NULL. */
size_t skpwright_definition_count(const skpwright_model *m);

/* Number of decoded geometry runs. 0 if m is NULL. */
size_t skpwright_geometry_run_count(const skpwright_model *m);

/* Release a handle from skpwright_open/skpwright_parse. NULL is ignored. */
void skpwright_free(skpwright_model *m);

#ifdef __cplusplus
} /* extern "C" */
#endif

/* The calls that read, build and change a model. */
#include "skpwright_api.h"

#endif /* SKPWRIGHT_H */

/* skpwright.h — C ABI for reading and writing SketchUp .skp files of every
 * release: 3 to 8, 2013 to 2020 and the 2026 container (2021 to 2027).
 *
 * Link against libskpwright (staticlib or cdylib) built from
 * crates/skpwright-capi. All decoding lives in the Rust core; this is a binding
 * only.
 *
 * Lifecycle:
 *   skpwright_model *m = skpwright_open("model.skp");   // or skpwright_parse(buf, len)
 *   if (m) {
 *       const char *json = skpwright_model_json(m);   // owned by m
 *       ...
 *       skpwright_free(m);
 *   }
 */
#ifndef SKPWRIGHT_H
#define SKPWRIGHT_H

#include <stddef.h>

#ifdef __cplusplus
extern "C" {
#endif

/* Opaque parsed-model handle. */
typedef struct SkpwrightModel skpwright_model;

/* Parse from a filesystem path (NUL-terminated UTF-8). NULL on error. */
skpwright_model *skpwright_open(const char *path);

/* Parse from an in-memory buffer. NULL on error. */
skpwright_model *skpwright_parse(const unsigned char *data, size_t len);

/* Whole model as NUL-terminated UTF-8 JSON, owned by m (valid until
 * skpwright_free): definitions, instances, geometry-run topology, materials,
 * layers, scenes, guides, attributes, images, document settings (camera,
 * rendering options, shadows, units, styles, watermarks, fonts, texts,
 * dimensions), and any desync diagnostics. See docs/SDK.md for the full key
 * list. NULL if m is NULL. */
const char *skpwright_model_json(skpwright_model *m);

/* Concrete mesh as NUL-terminated UTF-8 JSON, owned by m (valid until
 * skpwright_free): per-run vertices (metres) / edges / faces (ordered rings),
 * plus the composed "scene" leaves (run index + row-major 4x4 world matrix
 * + inherited material slot) for world-space assembly. NULL if m is NULL. */
const char *skpwright_mesh_json(skpwright_model *m);

/* Write the model as a SketchUp 2026 .skp file, the format current SketchUp
 * saves, by content: the lowest revision that holds the model, and never
 * lower than the revision the model was read with (a model read from any
 * other release is converted). 0 on success, nonzero on error.
 * skpwright_write_release writes a given release instead. */
int skpwright_write(const skpwright_model *m, const char *path);

/* Write the model as a .skp file of a SketchUp release: `release` is a year,
 * 2013 to 2020 for the stream container or 2021 to 2027 for the 2026
 * container (that year's row, with what the row does not hold left out); a
 * stream release may also be its version-string number (3 to 8, 13 to 20).
 * 2017 gives the file SketchUp 2017 and every later release open. Any other
 * value is refused, the numbers 21 to 27 included. Returns 0 on success, 1
 * for a NULL argument or a path that is not UTF-8, 2 for an I/O or model
 * error, 3 for a release that is not written. Notes about what the release
 * cannot hold (persistent ids before 2017, features after 2017) are not
 * returned; the CLI prints them. */
int skpwright_write_release(const skpwright_model *m, const char *path,
                          unsigned int release);

/* Number of component/group definitions. 0 if m is NULL. */
size_t skpwright_definition_count(const skpwright_model *m);

/* Number of decoded geometry runs. 0 if m is NULL. */
size_t skpwright_geometry_run_count(const skpwright_model *m);

/* Release a handle from skpwright_open/skpwright_parse. NULL is ignored. */
void skpwright_free(skpwright_model *m);

#ifdef __cplusplus
} /* extern "C" */
#endif

#endif /* SKPWRIGHT_H */

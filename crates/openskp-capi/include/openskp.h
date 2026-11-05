/* openskp.h — C ABI for reading and writing SketchUp .skp files of every
 * release: 3 to 8, 2013 to 2020 and the 2026 container (2021 to 2027).
 *
 * Link against libopenskp (staticlib or cdylib) built from crates/openskp-capi.
 * All decoding lives in the Rust core; this is a binding only.
 *
 * Lifecycle:
 *   openskp_model *m = openskp_open("model.skp");   // or openskp_parse(buf, len)
 *   if (m) {
 *       const char *json = openskp_model_json(m);   // owned by m
 *       ...
 *       openskp_free(m);
 *   }
 */
#ifndef OPENSKP_H
#define OPENSKP_H

#include <stddef.h>

#ifdef __cplusplus
extern "C" {
#endif

/* Opaque parsed-model handle. */
typedef struct OpenSkpModel openskp_model;

/* Parse from a filesystem path (NUL-terminated UTF-8). NULL on error. */
openskp_model *openskp_open(const char *path);

/* Parse from an in-memory buffer. NULL on error. */
openskp_model *openskp_parse(const unsigned char *data, size_t len);

/* Whole model as NUL-terminated UTF-8 JSON, owned by m (valid until openskp_free):
 * definitions, instances, geometry-run topology, materials, layers, scenes,
 * guides, attributes, images, document settings (camera, rendering options,
 * shadows, units, styles, watermarks, fonts, texts, dimensions), and any
 * desync diagnostics. See docs/SDK.md for the full key list. NULL if m is NULL. */
const char *openskp_model_json(openskp_model *m);

/* Concrete mesh as NUL-terminated UTF-8 JSON, owned by m (valid until
 * openskp_free): per-run vertices (metres) / edges / faces (ordered rings),
 * plus the composed "scene" leaves (run index + row-major 4x4 world matrix
 * + inherited material slot) for world-space assembly. NULL if m is NULL. */
const char *openskp_mesh_json(openskp_model *m);

/* Write the model as a SketchUp 2026 .skp file, the format current SketchUp
 * saves (a model read from any other release is converted). 0 on success,
 * nonzero on error. */
int openskp_write(const openskp_model *m, const char *path);

/* Write the model as a .skp file of a SketchUp release from 3 to 2020:
 * `release` is the year (2013 to 2020) or the number of its version string
 * (3 to 8, 13 to 20); 2017 gives the file SketchUp 2017 and every later
 * release open. Any other value is refused. Returns 0 on success, 1 for a
 * NULL argument or a path that is not UTF-8, 2 for an I/O or model error,
 * 3 for a release that is not written. Notes about what the release cannot
 * hold (persistent ids before 2017, features after 2017) are not returned; the CLI prints them. */
int openskp_write_release(const openskp_model *m, const char *path,
                          unsigned int release);

/* Number of component/group definitions. 0 if m is NULL. */
size_t openskp_definition_count(const openskp_model *m);

/* Number of decoded geometry runs. 0 if m is NULL. */
size_t openskp_geometry_run_count(const openskp_model *m);

/* Release a handle from openskp_open/openskp_parse. NULL is ignored. */
void openskp_free(openskp_model *m);

#ifdef __cplusplus
} /* extern "C" */
#endif

#endif /* OPENSKP_H */

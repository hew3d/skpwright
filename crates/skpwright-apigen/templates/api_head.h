/* skpwright_api.h: every call that reads, builds or changes a model. Include
 * skpwright.h, which includes this file.
 *
 * Results. A function returns 0, or 100 plus the number of a
 * skpwright_error_kind_t. skpwright_last_error() has the message and
 * skpwright_last_error_kind() the number. What a call gives goes through its
 * last parameters, the ones named out. They are set to zero or NULL before
 * anything else, so that after a failure there is nothing to free. An out
 * parameter may be NULL for a value that is not wanted.
 *
 * Handles are structs of numbers, passed by value. `within` is the number of
 * the definition the entity is in, or SKPWRIGHT_ROOT. A handle whose entity
 * is gone gives the kind SKPWRIGHT_ERROR_KIND_NO_SUCH_ENTITY.
 * skpwright_id_format and skpwright_id_parse turn one into text, "edge:4/3"
 * or "material:7", and back. An argument that names a container, an entity or
 * an owner of attributes is such a text: "root" or "definition:4" for a
 * container; "model", "scene_rendering:3" and the like for an owner.
 *
 * Strings are UTF-8. A string the library gives is freed with
 * skpwright_string_free, bytes with skpwright_buffer_free, and a list, a list
 * of strings with its strings included, with skpwright_list_free. A string
 * passed in stays the caller's.
 *
 * Structured values, such as a color or a camera, are JSON text in the shape
 * they have in the document skpwright_model_json gives:
 * {"r":255,"g":0,"b":0,"a":255}. A key left out of an argument has its
 * default, an unknown key is refused, a 64-bit integer is a decimal string,
 * and bytes are base64. Options are the same: {"release":"2017"}, or NULL for
 * the defaults.
 *
 * Optional values. NULL stands for a value that is absent. One that is no
 * pointer comes back with a flag beside it, out_present.
 *
 * Points are doubles in a row, three to a point, and their count is the
 * number of points. A transform is 13 doubles, and a matrix is row by row.
 */
#ifndef SKPWRIGHT_API_H
#define SKPWRIGHT_API_H

#include <stdbool.h>
#include <stddef.h>
#include <stdint.h>

#ifdef __cplusplus
extern "C" {
#endif

/* The model's own entities, as the container of a handle. */
#define SKPWRIGHT_ROOT UINT32_MAX

/* The number of the skpwright_error_kind_t of the most recent failed call on
 * the calling thread; 0 before any failure. */
int skpwright_last_error_kind(void);

/* Free a string an out parameter gave. NULL does nothing. */
void skpwright_string_free(char *text);

/* Free a list an out parameter gave, whatever it is of. NULL does nothing. */
void skpwright_list_free(void *list);

/* The text of a handle. `kind` is the word it starts with, such as "edge".
 * `within` counts only for a kind whose struct has it. */
int skpwright_id_format(const char *kind, uint32_t within, uint32_t n,
    char **out);

/* The numbers of the handle a text names, which has to be of `kind`.
 * out_within is SKPWRIGHT_ROOT for a kind whose struct does not have it. */
int skpwright_id_parse(const char *kind, const char *text,
    uint32_t *out_within, uint32_t *out_n);


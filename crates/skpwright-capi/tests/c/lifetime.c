/* How long the texts of skpwright_model_json and skpwright_mesh_json last:
 * a refused call leaves them, and an argument of a call that changes the
 * model can point into one. scripts/capi-test.sh runs it. Built with
 * -fsanitize=address, it also shows a read of freed memory that happens to
 * find the old bytes. */
#include <stdio.h>
#include <stdlib.h>
#include <string.h>

#include "skpwright.h"

#define CHECK(c)                                                             \
    do {                                                                     \
        if (!(c)) {                                                          \
            fprintf(stderr, "%s:%d: %s (last error: %s)\n", __FILE__,        \
                __LINE__, #c, skpwright_last_error());                       \
            exit(1);                                                         \
        }                                                                    \
    } while (0)

static char *copy(const char *text)
{
    CHECK(text != NULL);
    size_t size = strlen(text) + 1;
    char *held = malloc(size);
    CHECK(held != NULL);
    memcpy(held, text, size);
    return held;
}

int main(void)
{
    skpwright_model *m = NULL;
    CHECK(skpwright_model_new(&m) == 0);
    skpwright_layer_id_t layer;
    CHECK(skpwright_model_add_layer(m, "Walls", &layer) == 0);

    /* A refused call leaves both texts. */
    const char *json = skpwright_model_json(m);
    const char *mesh = skpwright_mesh_json(m);
    char *json_was = copy(json), *mesh_was = copy(mesh);
    skpwright_layer_id_t gone = layer;
    gone.n += 1000;
    CHECK(skpwright_model_set_active_layer(m, gone)
        == 100 + SKPWRIGHT_ERROR_KIND_NO_SUCH_ENTITY);
    CHECK(strcmp(json, json_was) == 0);
    CHECK(strcmp(mesh, mesh_was) == 0);

    /* The text of the model as an argument of a change to it. */
    char *name;
    CHECK(skpwright_layer_set_name(m, layer, json) == 0);
    CHECK(skpwright_layer_name(m, layer, &name) == 0);
    CHECK(strcmp(name, json_was) == 0);
    skpwright_string_free(name);
    mesh = skpwright_mesh_json(m);
    CHECK(mesh != NULL);
    CHECK(skpwright_model_add_layer(m, mesh, &layer) == 0);
    CHECK(skpwright_layer_name(m, layer, &name) == 0);
    CHECK(strcmp(name, mesh_was) == 0);
    skpwright_string_free(name);

    free(json_was);
    free(mesh_was);
    skpwright_free(m);
    printf("lifetime: ok\n");
    return 0;
}

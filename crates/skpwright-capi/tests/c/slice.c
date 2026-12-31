/* One call of each form through the generated header: a handle, getters and
 * setters, values as JSON, an enum, optional values, lists, points, the
 * errors, and what is freed. scripts/capi-test.sh runs it. */
#include <math.h>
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
#define OK(call) CHECK((call) == 0)
#define FAILS(call, kind)                                                    \
    do {                                                                     \
        CHECK((call) == 100 + SKPWRIGHT_ERROR_KIND_##kind);                  \
        CHECK(skpwright_last_error_kind() == SKPWRIGHT_ERROR_KIND_##kind);   \
    } while (0)

/* The text, which it frees, is `want`. */
static void text_is(char *text, const char *want)
{
    if (text == NULL || strcmp(text, want) != 0) {
        fprintf(stderr, "%s, not %s\n", text ? text : "NULL", want);
        exit(1);
    }
    skpwright_string_free(text);
}

/* An image of one pixel. */
static const uint8_t PIXEL[] = {
    0x89, 0x50, 0x4e, 0x47, 0x0d, 0x0a, 0x1a, 0x0a, 0x00, 0x00, 0x00, 0x0d,
    0x49, 0x48, 0x44, 0x52, 0x00, 0x00, 0x00, 0x01, 0x00, 0x00, 0x00, 0x01,
    0x08, 0x02, 0x00, 0x00, 0x00, 0x90, 0x77, 0x53, 0xde, 0x00, 0x00, 0x00,
    0x0c, 0x49, 0x44, 0x41, 0x54, 0x78, 0xda, 0x63, 0x38, 0x21, 0x27, 0x02,
    0x00, 0x02, 0xac, 0x00, 0xfb, 0x08, 0x39, 0xff, 0x49, 0x00, 0x00, 0x00,
    0x00, 0x49, 0x45, 0x4e, 0x44, 0xae, 0x42, 0x60, 0x82,
};

int main(void)
{
    skpwright_model *m = NULL;
    OK(skpwright_model_new(&m));

    /* Add, and a value as JSON. */
    skpwright_material_id_t brick, slate;
    const char *red = "{\"r\":200,\"g\":30,\"b\":20,\"a\":255}";
    OK(skpwright_model_add_material(m, "Brick", red, &brick));
    OK(skpwright_model_add_material(m, "Slate", "{\"r\":1,\"g\":2,\"b\":3,\"a\":255}",
        &slate));
    CHECK(brick.n != slate.n);

    /* Getters: a string, a value, a number. */
    char *text;
    OK(skpwright_material_name(m, brick, &text));
    text_is(text, "Brick");
    OK(skpwright_material_color(m, brick, &text));
    text_is(text, "{\"a\":255,\"b\":20,\"g\":30,\"r\":200}");

    /* Setters, and a value that is not wanted. */
    double opacity;
    OK(skpwright_material_set_opacity(m, brick, 0.5));
    OK(skpwright_material_opacity(m, brick, &opacity));
    CHECK(fabs(opacity - 0.5) < 0.01);
    OK(skpwright_material_opacity(m, brick, NULL));
    OK(skpwright_material_set_name(m, brick, "Red brick"));
    OK(skpwright_material_name(m, brick, &text));
    text_is(text, "Red brick");

    /* A setter ends the texts skpwright_model_json gave: this is a new one. */
    CHECK(strstr(skpwright_model_json(m), "Red brick") != NULL);
    OK(skpwright_material_set_name(m, brick, "Clay"));
    CHECK(strstr(skpwright_model_json(m), "Red brick") == NULL);

    /* A list of handles, and a handle as text. */
    skpwright_material_id_t *ids;
    size_t count;
    OK(skpwright_model_materials(m, &ids, &count));
    CHECK(count == 2 && ids[0].n == brick.n && ids[1].n == slate.n);
    skpwright_list_free(ids);
    uint32_t within, n;
    OK(skpwright_id_format("material", 0, slate.n, &text));
    OK(skpwright_id_parse("material", text, &within, &n));
    CHECK(within == SKPWRIGHT_ROOT && n == slate.n);
    FAILS(skpwright_id_parse("edge", text, &within, &n), INVALID_INPUT);
    skpwright_string_free(text);

    /* Points in a row, and rings; a kind of handle that has a container. */
    const double square[] = {0, 0, 0, 40, 0, 0, 40, 40, 0, 0, 40, 0};
    const double hole[] = {10, 10, 0, 10, 20, 0, 20, 20, 0, 20, 10, 0};
    const size_t lengths[] = {4};
    skpwright_face_id_t face;
    OK(skpwright_model_add_face(m, "root", square, 4, hole, lengths, 1, &face));
    CHECK(face.within == SKPWRIGHT_ROOT);
    OK(skpwright_id_format("face", face.within, face.n, &text));
    CHECK(strncmp(text, "face:", 5) == 0);
    skpwright_string_free(text);

    /* An enum in, optional pointers in, an optional value out. */
    const double at[] = {5, 5, 0}, size[] = {10, 20};
    double uv[2];
    bool present;
    OK(skpwright_model_uv_at(m, face, SKPWRIGHT_SIDE_FRONT, NULL, at, size, uv,
        &present));
    CHECK(present && fabs(uv[0] - 0.5) < 1e-9 && fabs(uv[1] - 0.25) < 1e-9);
    FAILS(skpwright_model_uv_at(m, face, SKPWRIGHT_SIDE_FRONT, NULL, at, NULL,
        uv, &present), INVALID_INPUT);
    CHECK(!present);
    FAILS(skpwright_model_uv_at(m, face, (skpwright_side_t)9, &brick, at, NULL,
        uv, &present), INVALID_INPUT);

    /* What is refused. */
    skpwright_material_id_t none = {7};
    FAILS(skpwright_model_add_material(m, "X", "{\"r\":1}", &none), INVALID_INPUT);
    CHECK(none.n == 0 && strstr(skpwright_last_error(), "color") != NULL);
    FAILS(skpwright_model_add_material(m, "X", "{", NULL), INVALID_INPUT);
    FAILS(skpwright_model_add_material(m, NULL, red, NULL), INVALID_INPUT);
    FAILS(skpwright_material_set_name(m, brick, "\xff"), INVALID_INPUT);
    FAILS(skpwright_material_set_name(NULL, brick, "x"), INVALID_INPUT);

    /* A tuple of two arguments, absent without the first. */
    OK(skpwright_material_set_texture(m, brick, NULL, 0, NULL));
    const uint8_t image[] = {0};
    FAILS(skpwright_material_set_texture(m, brick, image, 1, NULL), INVALID_INPUT);

    const double tile[] = {4, 4};
    OK(skpwright_material_set_texture(m, brick, PIXEL, sizeof PIXEL, tile));

    /* The setters the generated tests leave out. */
    bool colorized;
    OK(skpwright_material_set_colorized(m, brick, true));
    OK(skpwright_material_colorized(m, brick, &colorized));
    CHECK(colorized);
    FAILS(skpwright_material_set_colorized(m, slate, false), INVALID_INPUT);
    OK(skpwright_material_set_color_alpha(m, brick, 128));
    OK(skpwright_material_color(m, brick, &text));
    CHECK(strstr(text, "\"a\":128") != NULL);
    skpwright_string_free(text);
    FAILS(skpwright_material_set_color_alpha(m, slate, 255), INVALID_INPUT);
    skpwright_scene_id_t scene;
    skpwright_layer_folder_id_t folder;
    uint32_t flags;
    OK(skpwright_model_add_scene(m, "Front", &scene));
    OK(skpwright_model_add_layer_folder(m, "Site", NULL, &folder));
    /* The scene has to save its layers. */
    OK(skpwright_scene_set_saved(m, scene, "32"));
    OK(skpwright_scene_set_hidden_folders(m, scene, &folder, 1));
    OK(skpwright_scene_page_extras(m, scene, &text));
    CHECK(text != NULL && strstr(text, "layer_folder:") != NULL);
    skpwright_string_free(text);
    OK(skpwright_scene_set_stream_flags(m, scene, 0x80));
    OK(skpwright_scene_stream_flags(m, scene, &flags));
    CHECK(flags == 0x80);
    FAILS(skpwright_scene_set_stream_flags(m, scene, 1), INVALID_INPUT);

    /* Remove; the handle is then of nothing. */
    OK(skpwright_model_remove_material(m, brick));
    FAILS(skpwright_material_name(m, brick, &text), NO_SUCH_ENTITY);
    CHECK(text == NULL);

    /* Options, and the bytes of a file. */
    uint8_t *bytes;
    size_t len;
    OK(skpwright_model_to_bytes(m, "{\"release\":\"2017\"}", &bytes, &len, &text));
    CHECK(len > 100 && text != NULL);
    skpwright_string_free(text);
    skpwright_buffer_free(bytes, len);
    FAILS(skpwright_model_to_bytes(m, "{\"release\":\"1\"}", &bytes, &len, NULL),
        INVALID_INPUT);
    FAILS(skpwright_model_to_bytes(m, "{\"zz\":1}", &bytes, &len, NULL),
        INVALID_INPUT);

    skpwright_free(m);
    puts("slice: ok");
    return 0;
}

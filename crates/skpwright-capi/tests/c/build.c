/* The built models of crates/skpwright/examples/acceptance.rs, call for call,
 * written for 2017 and for the latest release with a write environment of
 * time 0 and seed 0 into the directory the one argument names, where
 * scripts/capi-test.sh compares them with the files of the example. Then what
 * no generated test drives: removing, moving and retaining, the setters that
 * refuse an entity's own value, a placement with both a size and a material,
 * and a model nested to the depth limit through JSON. */
#include "d9_support.h"

#define CHECK(c)                                                             \
    do {                                                                     \
        if (!(c))                                                            \
            d9_die("line %d: %s", __LINE__, #c);                             \
    } while (0)
#define OK D9_OK
#define FAILS(call, kind)                                                    \
    CHECK((call) == 100 + SKPWRIGHT_ERROR_KIND_##kind)

static const uint8_t PNG[69] = {
    0x89, 0x50, 0x4e, 0x47, 0x0d, 0x0a, 0x1a, 0x0a, 0x00, 0x00, 0x00, 0x0d,
    0x49, 0x48, 0x44, 0x52, 0x00, 0x00, 0x00, 0x01, 0x00, 0x00, 0x00, 0x01,
    0x08, 0x02, 0x00, 0x00, 0x00, 0x90, 0x77, 0x53, 0xde, 0x00, 0x00, 0x00,
    0x0c, 0x49, 0x44, 0x41, 0x54, 0x78, 0xda, 0x63, 0x38, 0x21, 0x27, 0x07,
    0x00, 0x02, 0xb6, 0x01, 0x05, 0x0a, 0x5b, 0xa6, 0x06, 0x00, 0x00, 0x00,
    0x00, 0x49, 0x45, 0x4e, 0x44, 0xae, 0x42, 0x60, 0x82,
};
static const uint8_t PNG2[69] = {
    0x89, 0x50, 0x4e, 0x47, 0x0d, 0x0a, 0x1a, 0x0a, 0x00, 0x00, 0x00, 0x0d,
    0x49, 0x48, 0x44, 0x52, 0x00, 0x00, 0x00, 0x01, 0x00, 0x00, 0x00, 0x01,
    0x08, 0x02, 0x00, 0x00, 0x00, 0x90, 0x77, 0x53, 0xde, 0x00, 0x00, 0x00,
    0x0c, 0x49, 0x44, 0x41, 0x54, 0x78, 0xda, 0x63, 0x90, 0x93, 0x3b, 0x01,
    0x00, 0x01, 0x62, 0x01, 0x05, 0x2f, 0xe6, 0x70, 0x8d, 0x00, 0x00, 0x00,
    0x00, 0x49, 0x45, 0x4e, 0x44, 0xae, 0x42, 0x60, 0x82,
};

/* One metre in inches, and the angles of a turn. */
#define METRE 39.37007874015748
#define TURN 6.283185307179586
#define QUARTER 1.5707963267948966

static const char *out_dir;

static skpwright_model *new_model(void)
{
    skpwright_model *m;
    OK(skpwright_model_new(&m));
    return m;
}

/* The text of a handle; it is kept until the program ends. */
static const char *text_of(const char *kind, uint32_t within, uint32_t n)
{
    char *text;
    OK(skpwright_id_format(kind, within, n, &text));
    return text;
}

static const char *definition(skpwright_definition_id_t id)
{
    return text_of("definition", 0, id.n);
}

static void translation(double x, double y, double z, double out[13])
{
    const double by[3] = {x, y, z};
    OK(skpwright_transform_translation(by, out));
}

/* The six faces of a box, each wound to face outward; the face at -Z first,
 * then +Z, -Y, +X, +Y and -X. */
static void add_box(skpwright_model *m, const char *within, const double at[3],
    const double size[3], skpwright_face_id_t faces[6])
{
    static const int loops[6][4][3] = {
        {{0, 0, 0}, {0, 1, 0}, {1, 1, 0}, {1, 0, 0}},
        {{0, 0, 1}, {1, 0, 1}, {1, 1, 1}, {0, 1, 1}},
        {{0, 0, 0}, {1, 0, 0}, {1, 0, 1}, {0, 0, 1}},
        {{1, 0, 0}, {1, 1, 0}, {1, 1, 1}, {1, 0, 1}},
        {{1, 1, 0}, {0, 1, 0}, {0, 1, 1}, {1, 1, 1}},
        {{0, 1, 0}, {0, 0, 0}, {0, 0, 1}, {0, 1, 1}},
    };
    int f, v, a;
    for (f = 0; f < 6; f++) {
        double ring[12];
        skpwright_face_id_t face;
        for (v = 0; v < 4; v++)
            for (a = 0; a < 3; a++)
                ring[3 * v + a] = at[a] + size[a] * loops[f][v][a];
        OK(skpwright_model_add_face(m, within, ring, 4, NULL, NULL, 0, &face));
        if (faces != NULL)
            faces[f] = face;
    }
}

static const double ORIGIN[3] = {0, 0, 0};

static skpwright_model *built_box(void)
{
    skpwright_model *m = new_model();
    const double size[3] = {METRE, METRE, METRE};
    add_box(m, "root", ORIGIN, size, NULL);
    return m;
}

static skpwright_model *built_louver(void)
{
    skpwright_model *m = new_model();
    const double post_size[3] = {2, 4, 48}, slat_size[3] = {30, 3, 0.5};
    skpwright_definition_id_t post, slat;
    double t[13];
    int i;
    OK(skpwright_model_add_definition(m, "Post",
        SKPWRIGHT_DEFINITION_KIND_COMPONENT, &post));
    add_box(m, definition(post), ORIGIN, post_size, NULL);
    OK(skpwright_model_add_definition(m, "Slat",
        SKPWRIGHT_DEFINITION_KIND_COMPONENT, &slat));
    add_box(m, definition(slat), ORIGIN, slat_size, NULL);
    for (i = 0; i < 2; i++) {
        translation(i * 32.0, 0, 0, t);
        OK(skpwright_model_add_instance(m, "root", post, t, NULL));
    }
    for (i = 0; i < 12; i++) {
        translation(2.0, 0.5, 2.0 + 3.75 * i, t);
        OK(skpwright_model_add_instance(m, "root", slat, t, NULL));
    }
    return m;
}

static const char *CAMERA =
    "{\"eye\":[100,100,100],\"up\":[0,0,1],\"perspective\":true,"
    "\"fov_deg\":35,\"scale_2d\":1}";

/* The handles of built_every_kind that the removals name. */
typedef struct {
    skpwright_material_id_t red, brick;
    skpwright_layer_folder_id_t folder;
    skpwright_layer_id_t walls;
    skpwright_definition_id_t part, inner, image_definition;
    skpwright_instance_id_t placed, boxed;
    skpwright_image_id_t image;
    skpwright_guide_id_t guide;
    skpwright_guide_point_id_t guide_point;
    skpwright_section_plane_id_t plane;
    skpwright_polyline_id_t polyline;
    skpwright_font_id_t font;
    skpwright_text_id_t text;
    skpwright_dimension_id_t dimension;
    skpwright_style_id_t style;
    skpwright_scene_id_t scene;
    skpwright_watermark_id_t watermark;
    skpwright_classification_id_t classification;
    skpwright_hatch_pattern_id_t hatch;
    skpwright_environment_id_t environment;
    skpwright_snap_id_t snap;
    skpwright_procedure_id_t procedure;
} every;

static skpwright_model *build_every_kind(every *k)
{
    skpwright_model *m = new_model();
    const double ten[2] = {10, 10}, five[2] = {5, 5};
    const double one[3] = {1, 1, 1}, two[3] = {2, 2, 2};
    const double at[3] = {1, 2, 3}, up[3] = {0, 0, 1}, mark[3] = {4, 5, 6};
    const double plane[4] = {0, 0, 1, -20};
    const double line[9] = {0, 0, 0, 1, 0, 0, 1, 1, 0};
    double t[13];
    char data[512], *rendering;
    d9_text image = {0};

    OK(skpwright_model_add_material(m, "Red",
        "{\"r\":200,\"g\":30,\"b\":30,\"a\":255}", &k->red));
    OK(skpwright_model_add_textured_material(m, "Brick", PNG, sizeof PNG, ten,
        &k->brick));
    OK(skpwright_model_add_layer_folder(m, "Folder", NULL, &k->folder));
    OK(skpwright_model_add_layer(m, "Walls", &k->walls));
    OK(skpwright_layer_set_folder(m, k->walls, &k->folder));
    OK(skpwright_model_add_definition(m, "Part",
        SKPWRIGHT_DEFINITION_KIND_COMPONENT, &k->part));
    OK(skpwright_model_add_guide_point(m, definition(k->part), one, NULL));
    translation(10, 0, 0, t);
    OK(skpwright_model_add_instance(m, "root", k->part, t, &k->placed));
    OK(skpwright_instance_set_name(m, k->placed, "Placed"));
    OK(skpwright_instance_set_layer(m, k->placed, k->walls));
    OK(skpwright_instance_set_material(m, k->placed, &k->red));
    translation(20, 0, 0, t);
    OK(skpwright_model_add_group(m, "root", "Boxed", t, &k->inner, &k->boxed));
    OK(skpwright_model_add_guide_point(m, definition(k->inner), two, NULL));
    translation(30, 0, 0, t);
    OK(skpwright_model_add_image(m, "root", PNG2, sizeof PNG2, five, t,
        &k->image_definition, &k->image));
    OK(skpwright_model_add_guide(m, "root", at, up, "{}", &k->guide));
    OK(skpwright_model_add_guide_point(m, "root", mark, &k->guide_point));
    OK(skpwright_model_add_section_plane(m, "root", plane, &k->plane));
    OK(skpwright_section_plane_set_name(m, k->plane, "Cut"));
    OK(skpwright_model_add_polyline(m, "root", line, 3, &k->polyline));
    OK(skpwright_model_add_font(m, "{\"family\":\"Arial\",\"size_pt\":12}",
        &k->font));
    snprintf(data, sizeof data, "{\"font\":\"%s\"}",
        text_of("font", 0, k->font.n));
    OK(skpwright_model_add_text(m, "root", "note",
        "{\"type\":\"point\",\"value\":[7,8,9]}", data, &k->text));
    OK(skpwright_model_add_dimension(m, "root",
        "{\"type\":\"point\",\"value\":[0,0,0]}",
        "{\"type\":\"point\",\"value\":[10,0,0]}", "{}", &k->dimension));
    OK(skpwright_rendering_options_sketchup_default(&rendering));
    OK(skpwright_model_add_style(m, "Look", rendering, &k->style));
    skpwright_string_free(rendering);
    OK(skpwright_model_set_active_style(m, &k->style));
    OK(skpwright_model_add_scene(m, "View", &k->scene));
    OK(skpwright_scene_set_camera(m, k->scene, CAMERA));
    OK(skpwright_scene_set_style(m, k->scene, &k->style));
    OK(skpwright_scene_set_hidden_layers(m, k->scene, &k->walls, 1));
    {
        const char *hidden[1];
        hidden[0] = text_of("instance", 0, k->placed.n);
        OK(skpwright_scene_set_hidden_entities(m, k->scene, hidden, 1));
    }
    t_raw(&image, "{\"name\":\"Mark\",\"scale\":1,\"image_bytes\":");
    t_bytes(&image, PNG, sizeof PNG);
    t_raw(&image, "}");
    OK(skpwright_model_add_watermark(m, image.p, &k->watermark));
    free(image.p);
    OK(skpwright_model_add_classification(m,
        "{\"name\":\"IFC\",\"data\":\"AQID\"}", &k->classification));
    OK(skpwright_model_add_hatch_pattern(m, "{\"name\":\"Cross\"}",
        &k->hatch));
    OK(skpwright_material_set_hatch(m, k->red, &k->hatch));
    OK(skpwright_model_add_environment(m, "{\"name\":\"Dawn\"}",
        &k->environment));
    OK(skpwright_model_set_current_environment(m, &k->environment));
    OK(skpwright_model_add_snap(m, &k->part, "{}", &k->snap));
    OK(skpwright_model_add_procedure(m, k->part, "{\"name\":\"proc\"}",
        &k->procedure));
    return m;
}

static skpwright_model *built_every_kind(void)
{
    every k;
    return build_every_kind(&k);
}

/* A 1 m box with a texture positioned on the front of its top face, and a
 * second material on that face's back. */
static skpwright_model *build_textured(skpwright_face_id_t *top,
    skpwright_material_id_t *brick)
{
    skpwright_model *m = new_model();
    const double size[2] = {10, 10};
    const double box[3] = {METRE, METRE, METRE};
    const double up[3] = {0, 0, 1};
    const double pairs[15] = {
        0, 0, METRE, 0.25, 0.25,
        METRE, 0, METRE, 0.25 + METRE / 20.0, 0.25,
        0, METRE, METRE, 0.25, 0.25 + METRE / 20.0,
    };
    skpwright_material_id_t blue;
    skpwright_face_id_t faces[6];
    double front[9];
    bool present;
    d9_text placed = {0};

    OK(skpwright_model_add_textured_material(m, "Brick", PNG, sizeof PNG, size,
        brick));
    OK(skpwright_model_add_material(m, "Blue",
        "{\"r\":30,\"g\":60,\"b\":200,\"a\":255}", &blue));
    add_box(m, "root", ORIGIN, box, faces);
    *top = faces[1];
    OK(skpwright_face_texture_fit(up, pairs, 3, size, front, &present));
    CHECK(present);
    t_raw(&placed, "{\"front\":");
    t_numbers(&placed, front, 9);
    t_raw(&placed, ",\"flags\":[1,0]}");
    OK(skpwright_face_set_front_material(m, *top, brick));
    OK(skpwright_face_set_back_material(m, *top, &blue));
    OK(skpwright_face_set_texture(m, *top, placed.p));
    free(placed.p);
    return m;
}

static skpwright_model *built_textured(void)
{
    skpwright_face_id_t top;
    skpwright_material_id_t brick;
    return build_textured(&top, &brick);
}

static void arc_point(const double center[3], double radius, double end,
    int i, int segments, double out[3])
{
    double a = end * i / segments;
    /* A product on its own, so that no compiler fuses it with the sum. */
    volatile double x = radius * cos(a), y = radius * sin(a);
    out[0] = center[0] + x;
    out[1] = center[1] + y;
    out[2] = center[2];
}

/* An arc of `segments` edges about `center` in the XY plane, from angle 0 to
 * `end`. An `end` of a full turn closes the chain. */
static void add_arc(skpwright_model *m, const double center[3], double radius,
    double end, int segments)
{
    skpwright_edge_id_t edges[24];
    double numbers[14];
    d9_text arc = {0};
    int i;
    for (i = 0; i < segments; i++) {
        double a[3], b[3];
        int next = end == TURN && i + 1 == segments ? 0 : i + 1;
        arc_point(center, radius, end, i, segments, a);
        arc_point(center, radius, end, next, segments, b);
        OK(skpwright_model_add_edge(m, "root", a, b, &edges[i]));
    }
    memset(numbers, 0, sizeof numbers);
    t_raw(&arc, "{\"center\":");
    t_numbers(&arc, center, 3);
    t_raw(&arc, ",\"normal\":[0,0,1],\"x_axis\":");
    numbers[0] = radius;
    t_numbers(&arc, numbers, 3);
    t_raw(&arc, ",\"y_axis\":");
    numbers[4] = radius;
    t_numbers(&arc, numbers + 3, 3);
    t_raw(&arc, ",\"radius\":");
    t_number(&arc, radius);
    t_raw(&arc, ",\"start_rad\":0,\"end_rad\":");
    t_number(&arc, end);
    t_raw(&arc, "}");
    OK(skpwright_model_add_curve(m, "root", edges, (size_t)segments, arc.p,
        NULL));
    free(arc.p);
}

static skpwright_model *built_arcs(void)
{
    skpwright_model *m = new_model();
    const double second[3] = {60, 0, 0};
    add_arc(m, ORIGIN, 20, TURN, 24);
    add_arc(m, second, 20, QUARTER, 6);
    return m;
}

/* The file of a release, unchecked and so named where the check refuses. */
static void write_file(const skpwright_model *m, const char *name,
    const char *suffix, const char *release)
{
    char options[160], path[1024];
    const char *unchecked = "";
    uint8_t *bytes;
    size_t len;
    FILE *f;
    snprintf(options, sizeof options,
        "{\"release\":\"%s\",\"env\":{\"unix_time\":0,\"seed\":\"0\"}}",
        release);
    if (skpwright_model_to_bytes(m, options, &bytes, &len, NULL) != 0) {
        unchecked = "-UNCHECKED";
        snprintf(options, sizeof options,
            "{\"release\":\"%s\",\"env\":{\"unix_time\":0,\"seed\":\"0\"},"
            "\"unchecked\":true}", release);
        OK(skpwright_model_to_bytes(m, options, &bytes, &len, NULL));
    }
    snprintf(path, sizeof path, "%s/%s-%s%s.skp", out_dir, name, suffix,
        unchecked);
    f = fopen(path, "wb");
    CHECK(f != NULL);
    CHECK(fwrite(bytes, 1, len, f) == len);
    CHECK(fclose(f) == 0);
    skpwright_buffer_free(bytes, len);
}

static void write_both(const char *name, skpwright_model *m)
{
    write_file(m, name, "2017", "2017");
    write_file(m, name, "latest", "2027");
    skpwright_free(m);
}

/* How many entities a list call gives. */
#define COUNT(into, type, call)                                              \
    do {                                                                     \
        type *ids;                                                           \
        size_t held;                                                         \
        OK(call);                                                            \
        skpwright_list_free(ids);                                            \
        (into) = held;                                                       \
    } while (0)

/* The handle names nothing after its entity is removed. */
#define GONE(remove, read)                                                   \
    do {                                                                     \
        OK(remove);                                                          \
        FAILS(read, NO_SUCH_ENTITY);                                         \
    } while (0)

/* What the calls left can still be written, and comes back through JSON. */
static void still_whole(const skpwright_model *m)
{
    uint8_t *bytes;
    size_t len;
    char *json, *notes, *labels, *again;
    skpwright_model *back;
    OK(skpwright_model_to_bytes(m, "{\"release\":\"2027\",\"unchecked\":true}",
        &bytes, &len, NULL));
    skpwright_buffer_free(bytes, len);
    OK(skpwright_model_to_json_with(m, "{}", &json));
    OK(skpwright_model_from_json(json, &back, &notes, &labels));
    OK(skpwright_model_to_json_with(back, "{}", &again));
    CHECK(strlen(again) > 0);
    skpwright_free(back);
    skpwright_string_free(json);
    skpwright_string_free(again);
    skpwright_string_free(notes);
    skpwright_string_free(labels);
}

/* Every remove_, move_ and retain_ call. */
static void removing(void)
{
    every k;
    skpwright_model *m = build_every_kind(&k);
    const double ten[2] = {10, 10};
    const double a[3] = {0, 0, 0}, b[3] = {0, 50, 0}, c[3] = {50, 50, 0};
    const double side[3] = {4, 4, 4}, away[3] = {100, 0, 0};
    skpwright_edge_id_t first, second;
    skpwright_curve_id_t curve;
    skpwright_radial_dimension_id_t radial;
    skpwright_face_id_t faces[6];
    skpwright_material_id_t spare;
    skpwright_layer_id_t unused;
    skpwright_definition_id_t group;
    skpwright_instance_id_t instance;
    double numbers[13], t[13];
    char *text;
    uint32_t n32;
    size_t n, before;

    /* A placement and an image go to another container. */
    OK(skpwright_model_move_instance(m, k.boxed, definition(k.part)));
    COUNT(n, skpwright_instance_id_t,
        skpwright_model_instances(m, definition(k.part), &ids, &held));
    CHECK(n == 1);
    OK(skpwright_model_move_image(m, k.image, definition(k.part)));
    COUNT(n, skpwright_image_id_t,
        skpwright_model_images(m, definition(k.part), &ids, &held));
    CHECK(n == 1);

    /* A box in a group of its own: its faces and edges are retained, then
     * one of each removed. */
    translation(0, 0, 0, t);
    OK(skpwright_model_add_group(m, "root", "Cube", t, &group, &instance));
    add_box(m, definition(group), away, side, faces);
    OK(skpwright_model_retain_faces(m, definition(group), faces, 2));
    COUNT(n, skpwright_face_id_t,
        skpwright_model_faces(m, definition(group), &ids, &held));
    CHECK(n == 2);
    GONE(skpwright_model_remove_face(m, faces[0]),
        skpwright_face_persistent_id(m, faces[0], &n32));
    {
        skpwright_edge_id_t *ids;
        OK(skpwright_model_edges(m, definition(group), &ids, &before));
        CHECK(before > 2);
        first = ids[0];
        second = ids[1];
        OK(skpwright_model_retain_edges(m, definition(group), ids, 2));
        skpwright_list_free(ids);
    }
    COUNT(n, skpwright_edge_id_t,
        skpwright_model_edges(m, definition(group), &ids, &held));
    CHECK(n == 2);
    GONE(skpwright_model_remove_edge(m, first),
        skpwright_edge_persistent_id(m, first, &n32));
    OK(skpwright_edge_persistent_id(m, second, &n32));

    OK(skpwright_model_add_edge(m, "root", a, b, &first));
    OK(skpwright_model_add_edge(m, "root", b, c, &second));
    {
        skpwright_edge_id_t both[2];
        both[0] = first;
        both[1] = second;
        OK(skpwright_model_add_curve(m, "root", both, 2, NULL, &curve));
    }
    GONE(skpwright_model_remove_curve(m, curve),
        skpwright_curve_persistent_id(m, curve, &n32));
    /* A radial dimension measures the edge of an arc. */
    add_arc(m, away, 5, QUARTER, 2);
    {
        skpwright_edge_id_t *ids;
        OK(skpwright_model_edges(m, "root", &ids, &before));
        first = ids[before - 1];
        skpwright_list_free(ids);
    }
    OK(skpwright_model_add_radial_dimension(m, "root", first, "{}", &radial));
    GONE(skpwright_model_remove_radial_dimension(m, radial),
        skpwright_radial_dimension_persistent_id(m, radial, &n32));

    GONE(skpwright_model_remove_dimension(m, k.dimension),
        skpwright_dimension_persistent_id(m, k.dimension, &n32));
    GONE(skpwright_model_remove_text(m, k.text),
        skpwright_text_content(m, k.text, &text));
    GONE(skpwright_model_remove_font(m, k.font),
        skpwright_font_family(m, k.font, &text));
    GONE(skpwright_model_remove_guide(m, k.guide),
        skpwright_guide_persistent_id(m, k.guide, &n32));
    GONE(skpwright_model_remove_guide_point(m, k.guide_point),
        skpwright_guide_point_persistent_id(m, k.guide_point, &n32));
    GONE(skpwright_model_remove_section_plane(m, k.plane),
        skpwright_section_plane_persistent_id(m, k.plane, &n32));
    GONE(skpwright_model_remove_polyline(m, k.polyline),
        skpwright_polyline_points(m, k.polyline, NULL, &n));
    GONE(skpwright_model_remove_scene(m, k.scene),
        skpwright_scene_name(m, k.scene, &text));
    GONE(skpwright_model_remove_style(m, k.style),
        skpwright_style_name(m, k.style, &text));
    GONE(skpwright_model_remove_watermark(m, k.watermark),
        skpwright_watermark_name(m, k.watermark, &text));
    GONE(skpwright_model_remove_classification(m, k.classification),
        skpwright_classification_name(m, k.classification, &text));
    GONE(skpwright_model_remove_hatch_pattern(m, k.hatch),
        skpwright_hatch_pattern_name(m, k.hatch, &text));
    GONE(skpwright_model_remove_environment(m, k.environment),
        skpwright_environment_name(m, k.environment, &text));
    GONE(skpwright_model_remove_snap(m, k.snap),
        skpwright_snap_position(m, k.snap, numbers));
    GONE(skpwright_model_remove_procedure(m, k.procedure),
        skpwright_procedure_name(m, k.procedure, &text));
    GONE(skpwright_model_remove_image(m, k.image),
        skpwright_image_persistent_id(m, k.image, &n32));
    GONE(skpwright_model_remove_layer_folder(m, k.folder),
        skpwright_layer_folder_name(m, k.folder, &text));
    GONE(skpwright_model_remove_layer(m, k.walls),
        skpwright_layer_name(m, k.walls, &text));
    GONE(skpwright_model_remove_material(m, k.red),
        skpwright_material_name(m, k.red, &text));
    GONE(skpwright_model_remove_instance(m, k.placed),
        skpwright_instance_persistent_id(m, k.placed, &n32));

    /* What nothing uses any longer. */
    OK(skpwright_model_add_layer(m, "Unused", &unused));
    COUNT(n, skpwright_layer_id_t,
        skpwright_model_remove_unused_layers(m, &ids, &held));
    CHECK(n >= 1);
    FAILS(skpwright_layer_name(m, unused, &text), NO_SUCH_ENTITY);
    OK(skpwright_model_add_textured_material(m, "Spare", PNG, sizeof PNG, ten,
        &spare));
    COUNT(n, skpwright_material_id_t,
        skpwright_model_remove_unused_materials(m, &ids, &held));
    CHECK(n >= 1);
    FAILS(skpwright_material_name(m, spare, &text), NO_SUCH_ENTITY);
    OK(skpwright_model_remove_instance(m, instance));
    COUNT(n, skpwright_definition_id_t,
        skpwright_model_remove_unplaced_groups(m, &ids, &held));
    CHECK(n >= 1);
    FAILS(skpwright_definition_name(m, group, &text), NO_SUCH_ENTITY);
    GONE(skpwright_model_remove_definition(m, k.part),
        skpwright_definition_name(m, k.part, &text));

    still_whole(m);
    skpwright_free(m);
}

/* The setters the generated tests leave out: each refuses even the entity's
 * own value in some state. */
static void skipped_setters(void)
{
    skpwright_model *m = new_model();
    const double ten[2] = {10, 10};
    skpwright_material_id_t solid, brick;
    skpwright_scene_id_t scene;
    skpwright_layer_folder_id_t folder;
    bool colorized;
    char *text;

    OK(skpwright_model_add_material(m, "Solid",
        "{\"r\":1,\"g\":2,\"b\":3,\"a\":255}", &solid));
    OK(skpwright_model_add_textured_material(m, "Brick", PNG, sizeof PNG, ten,
        &brick));
    FAILS(skpwright_material_set_colorized(m, solid, false), INVALID_INPUT);
    OK(skpwright_material_set_colorized(m, brick, true));
    OK(skpwright_material_colorized(m, brick, &colorized));
    CHECK(colorized);
    FAILS(skpwright_material_set_color_alpha(m, solid, 255), INVALID_INPUT);
    OK(skpwright_material_set_color_alpha(m, brick, 128));
    OK(skpwright_material_color(m, brick, &text));
    CHECK(strstr(text, "\"a\":128") != NULL);
    skpwright_string_free(text);

    OK(skpwright_model_add_scene(m, "Front", &scene));
    OK(skpwright_model_add_layer_folder(m, "Site", NULL, &folder));
    FAILS(skpwright_scene_set_hidden_folders(m, scene, &folder, 1),
        INVALID_INPUT);
    OK(skpwright_scene_set_saved(m, scene, "32"));
    OK(skpwright_scene_set_hidden_folders(m, scene, &folder, 1));
    OK(skpwright_scene_page_extras(m, scene, &text));
    CHECK(text != NULL && strstr(text, "layer_folder:") != NULL);
    skpwright_string_free(text);

    still_whole(m);
    skpwright_free(m);
}

/* A size counts before a material, and a material may be left out where a
 * size is given. */
static void placements(void)
{
    skpwright_face_id_t top;
    skpwright_material_id_t brick;
    skpwright_model *m = build_textured(&top, &brick);
    const double at[3] = {5, 5, METRE}, size[2] = {20, 30};
    double both[2], sized[2], of_material[2];
    bool present;
    OK(skpwright_model_uv_at(m, top, SKPWRIGHT_SIDE_FRONT, &brick, at, size,
        both, &present));
    CHECK(present);
    OK(skpwright_model_uv_at(m, top, SKPWRIGHT_SIDE_FRONT, NULL, at, size,
        sized, &present));
    CHECK(present);
    OK(skpwright_model_uv_at(m, top, SKPWRIGHT_SIDE_FRONT, &brick, at, NULL,
        of_material, &present));
    CHECK(present);
    CHECK(memcmp(both, sized, sizeof both) == 0);
    CHECK(memcmp(both, of_material, sizeof both) != 0);
    skpwright_free(m);
}

/* Dictionaries 16 levels below the top one, and in the innermost 65 lists
 * one inside the other: the deepest the writers take. */
static void the_deepest_model(void)
{
    skpwright_model *m = new_model(), *back;
    d9_text d = {0};
    char *json, *again, *notes, *labels;
    uint8_t *bytes;
    size_t len;
    int i;
    t_raw(&d, "[");
    for (i = 0; i < 16; i++)
        t_raw(&d, "{\"name\":\"up\",\"children\":[");
    t_raw(&d, "{\"name\":\"leaf\",\"entries\":[{\"key\":\"k\",\"value\":"
        "{\"type\":\"array\",\"value\":[");
    for (i = 0; i < 63; i++)
        t_raw(&d, "[");
    t_raw(&d, "{\"type\":\"vector\",\"value\":[1,2,3]}");
    for (i = 0; i < 63; i++)
        t_raw(&d, "]");
    t_raw(&d, "]}}]}");
    for (i = 0; i < 16; i++)
        t_raw(&d, "]}");
    t_raw(&d, "]");
    OK(skpwright_model_set_attributes(m, "model", d.p));
    OK(skpwright_model_to_json_with(m, "{}", &json));
    OK(skpwright_model_from_json(json, &back, &notes, &labels));
    OK(skpwright_model_to_json_with(back, "{}", &again));
    CHECK(strcmp(json, again) == 0);
    OK(skpwright_model_to_bytes(back, "{\"release\":\"2027\"}", &bytes, &len,
        NULL));
    skpwright_buffer_free(bytes, len);
    skpwright_free(back);
    skpwright_free(m);
    skpwright_string_free(json);
    skpwright_string_free(again);
    skpwright_string_free(notes);
    skpwright_string_free(labels);
    free(d.p);
}

int main(int argc, char **argv)
{
    CHECK(argc == 2);
    d9_file = "build";
    out_dir = argv[1];
    write_both("built-box", built_box());
    write_both("built-louver", built_louver());
    write_both("built-every-kind", built_every_kind());
    write_both("built-textured", built_textured());
    write_both("built-arcs", built_arcs());
    removing();
    skipped_setters();
    placements();
    the_deepest_model();
    puts("build: ok");
    return 0;
}

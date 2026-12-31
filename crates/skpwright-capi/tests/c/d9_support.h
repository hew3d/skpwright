/* What the generated tests of d9.c are made of: a JSON reader, the text a
 * C value has in the document's shape, and the comparison of the two. A key
 * the document leaves out has the default its schema gives. */
#ifndef D9_SUPPORT_H
#define D9_SUPPORT_H

#include <math.h>
#include <stdarg.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>

#include "skpwright.h"

/* The label of the file being tested, for a failure's message. */
static const char *d9_file = "";
static int d9_failures = 0;
static size_t d9_checks = 0;

static inline void d9_die(const char *fmt, ...)
{
    va_list args;
    va_start(args, fmt);
    fprintf(stderr, "d9: %s: ", d9_file);
    vfprintf(stderr, fmt, args);
    fprintf(stderr, " (last error: %s)\n", skpwright_last_error());
    va_end(args);
    exit(1);
}

#define D9_OK(call)                                                          \
    do {                                                                     \
        if ((call) != 0)                                                     \
            d9_die("line %d: %s", __LINE__, #call);                          \
    } while (0)

static inline void *d9_alloc(size_t size)
{
    void *p = calloc(1, size ? size : 1);
    if (p == NULL)
        d9_die("out of memory");
    return p;
}

/* ---- JSON ---- */

typedef enum { J_NULL, J_BOOL, J_NUMBER, J_STRING, J_ARRAY, J_OBJECT } j_type;

typedef struct j_value j_value;
struct j_value {
    j_type type;
    bool truth;
    double number;
    char *text;        /* a string */
    char *key;         /* of a member of an object */
    j_value *first;    /* members and items */
    j_value *next;
    size_t count;
};

/* Every value read is kept until the program ends, in blocks. */
static inline j_value *d9_new_value(j_type type)
{
    static j_value *block = NULL;
    static size_t used = 4096;
    j_value *v;
    if (used == 4096) {
        block = (j_value *)d9_alloc(4096 * sizeof *block);
        used = 0;
    }
    v = &block[used++];
    v->type = type;
    return v;
}

static inline const char *j_space(const char *p)
{
    while (*p == ' ' || *p == '\n' || *p == '\r' || *p == '\t')
        p++;
    return p;
}

static inline unsigned j_hex(const char *p)
{
    char four[5] = {0};
    memcpy(four, p, 4);
    return (unsigned)strtoul(four, NULL, 16);
}

static inline const char *j_read_string(const char *p, char **out)
{
    const char *end = p + 1;
    char *to;
    while (*end != '"') {
        if (*end == '\0')
            d9_die("a string does not end");
        end += *end == '\\' ? 2 : 1;
    }
    to = *out = (char *)d9_alloc((size_t)(end - p));
    for (p++; p < end; p++) {
        unsigned c;
        if (*p != '\\') {
            *to++ = *p;
            continue;
        }
        switch (*++p) {
        case 'n': *to++ = '\n'; break;
        case 'r': *to++ = '\r'; break;
        case 't': *to++ = '\t'; break;
        case 'b': *to++ = '\b'; break;
        case 'f': *to++ = '\f'; break;
        case 'u':
            c = j_hex(p + 1);
            p += 4;
            if (c >= 0xd800 && c < 0xdc00 && p[1] == '\\' && p[2] == 'u') {
                c = 0x10000 + ((c - 0xd800) << 10) + (j_hex(p + 3) - 0xdc00);
                p += 6;
            }
            if (c < 0x80) {
                *to++ = (char)c;
            } else if (c < 0x800) {
                *to++ = (char)(0xc0 | (c >> 6));
                *to++ = (char)(0x80 | (c & 0x3f));
            } else if (c < 0x10000) {
                *to++ = (char)(0xe0 | (c >> 12));
                *to++ = (char)(0x80 | ((c >> 6) & 0x3f));
                *to++ = (char)(0x80 | (c & 0x3f));
            } else {
                *to++ = (char)(0xf0 | (c >> 18));
                *to++ = (char)(0x80 | ((c >> 12) & 0x3f));
                *to++ = (char)(0x80 | ((c >> 6) & 0x3f));
                *to++ = (char)(0x80 | (c & 0x3f));
            }
            break;
        default: *to++ = *p; break;
        }
    }
    *to = '\0';
    return end + 1;
}

static inline const char *j_read_value(const char *p, j_value **out)
{
    j_value *v, **tail;
    p = j_space(p);
    if (*p == '{' || *p == '[') {
        bool object = *p == '{';
        char close = object ? '}' : ']';
        v = d9_new_value(object ? J_OBJECT : J_ARRAY);
        tail = &v->first;
        p = j_space(p + 1);
        while (*p != close) {
            char *key = NULL;
            j_value *item;
            if (object) {
                p = j_read_string(j_space(p), &key);
                p = j_space(p);
                if (*p++ != ':')
                    d9_die("no colon");
            }
            p = j_space(j_read_value(p, &item));
            item->key = key;
            *tail = item;
            tail = &item->next;
            v->count++;
            if (*p == ',')
                p = j_space(p + 1);
            else if (*p != close)
                d9_die("no comma");
        }
        p++;
    } else if (*p == '"') {
        v = d9_new_value(J_STRING);
        p = j_read_string(p, &v->text);
    } else if (strncmp(p, "null", 4) == 0) {
        v = d9_new_value(J_NULL);
        p += 4;
    } else if (strncmp(p, "true", 4) == 0 || strncmp(p, "false", 5) == 0) {
        v = d9_new_value(J_BOOL);
        v->truth = *p == 't';
        p += v->truth ? 4 : 5;
    } else {
        char *end;
        v = d9_new_value(J_NUMBER);
        v->number = strtod(p, &end);
        if (end == p)
            d9_die("not JSON: %.20s", p);
        p = end;
    }
    *out = v;
    return p;
}

static inline j_value *j_parse(const char *text)
{
    j_value *v;
    if (*j_space(j_read_value(text, &v)) != '\0')
        d9_die("text after the JSON");
    return v;
}

/* The member of an object, or NULL. */
static inline j_value *j_get(const j_value *v, const char *key)
{
    j_value *m;
    if (v == NULL || v->type != J_OBJECT)
        return NULL;
    for (m = v->first; m != NULL; m = m->next)
        if (strcmp(m->key, key) == 0)
            return m;
    return NULL;
}

static inline const char *j_text_of(const j_value *v, const char *key)
{
    j_value *m = j_get(v, key);
    return m != NULL && m->type == J_STRING ? m->text : NULL;
}

/* ---- the text of a C value ---- */

typedef struct { char *p; size_t len, room; } d9_text;

static inline void t_add(d9_text *t, const char *s, size_t n)
{
    if (t->len + n + 1 > t->room) {
        t->room = (t->len + n + 1) * 2;
        t->p = (char *)realloc(t->p, t->room);
        if (t->p == NULL)
            d9_die("out of memory");
    }
    memcpy(t->p + t->len, s, n);
    t->len += n;
    t->p[t->len] = '\0';
}

static inline void t_raw(d9_text *t, const char *s) { t_add(t, s, strlen(s)); }
static inline void t_clear(d9_text *t) { t->len = 0; t_raw(t, ""); }
static inline void t_null(d9_text *t) { t_raw(t, "null"); }
static inline void t_bool(d9_text *t, bool v) { t_raw(t, v ? "true" : "false"); }

static inline void t_number(d9_text *t, double v)
{
    char text[40];
    if (isnan(v))
        t_raw(t, "\"NaN\"");
    else if (isinf(v))
        t_raw(t, v > 0 ? "\"Infinity\"" : "\"-Infinity\"");
    else {
        snprintf(text, sizeof text, "%.17g", v);
        t_raw(t, text);
    }
}

/* A 64-bit integer is a string. */
static inline void t_int64(d9_text *t, unsigned long long v)
{
    char text[32];
    snprintf(text, sizeof text, "\"%llu\"", v);
    t_raw(t, text);
}

static inline void t_string(d9_text *t, const char *s)
{
    if (s == NULL) {
        t_null(t);
        return;
    }
    t_raw(t, "\"");
    for (; *s; s++) {
        char escape[8];
        unsigned char c = (unsigned char)*s;
        if (c == '"' || c == '\\') {
            escape[0] = '\\';
            escape[1] = (char)c;
            t_add(t, escape, 2);
        } else if (c < 0x20) {
            snprintf(escape, sizeof escape, "\\u%04x", c);
            t_raw(t, escape);
        } else {
            t_add(t, s, 1);
        }
    }
    t_raw(t, "\"");
}

/* JSON the library gave; NULL is an absent value. */
static inline void t_json(d9_text *t, const char *s) { t_raw(t, s ? s : "null"); }

static inline void t_numbers(d9_text *t, const double *v, size_t n)
{
    size_t i;
    t_raw(t, "[");
    for (i = 0; i < n; i++) {
        if (i)
            t_raw(t, ",");
        t_number(t, v[i]);
    }
    t_raw(t, "]");
}

/* Points, three numbers each. */
static inline void t_points(d9_text *t, const double *v, size_t count)
{
    size_t i;
    t_raw(t, "[");
    for (i = 0; i < count; i++) {
        if (i)
            t_raw(t, ",");
        t_numbers(t, v + 3 * i, 3);
    }
    t_raw(t, "]");
}

static inline void t_bytes(d9_text *t, const uint8_t *p, size_t len)
{
    static const char table[] =
        "ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    size_t i;
    if (p == NULL) {
        t_null(t);
        return;
    }
    t_raw(t, "\"");
    for (i = 0; i < len; i += 3) {
        unsigned long n = (unsigned long)p[i] << 16;
        char four[4];
        if (i + 1 < len)
            n |= (unsigned long)p[i + 1] << 8;
        if (i + 2 < len)
            n |= p[i + 2];
        four[0] = table[n >> 18 & 63];
        four[1] = table[n >> 12 & 63];
        four[2] = i + 1 < len ? table[n >> 6 & 63] : '=';
        four[3] = i + 2 < len ? table[n & 63] : '=';
        t_add(t, four, 4);
    }
    t_raw(t, "\"");
}

/* The bytes of a base64 string. */
static inline uint8_t *d9_unbase64(const char *s, size_t *len)
{
    uint8_t *out = (uint8_t *)d9_alloc(strlen(s));
    unsigned long bits = 0;
    int held = 0;
    *len = 0;
    for (; *s && *s != '='; s++) {
        int c = *s;
        int v = c >= 'A' && c <= 'Z' ? c - 'A'
            : c >= 'a' && c <= 'z' ? c - 'a' + 26
            : c >= '0' && c <= '9' ? c - '0' + 52
            : c == '+' ? 62 : 63;
        bits = bits << 6 | (unsigned long)v;
        held += 6;
        if (held >= 8) {
            held -= 8;
            out[(*len)++] = (uint8_t)(bits >> held);
        }
    }
    return out;
}

/* The text of a handle. */
static inline void t_handle(d9_text *t, const char *kind, uint32_t within, uint32_t n)
{
    char *text;
    D9_OK(skpwright_id_format(kind, within, n, &text));
    t_string(t, text);
    skpwright_string_free(text);
}

/* ---- the document and its schema ---- */

static j_value *d9_schema;
static j_value *d9_doc;
/* The label of the default layer, which an absent `layer` means. */
static j_value *d9_default_layer;

/* The element of each `id` of the document, with its schema. */
typedef struct { const char *id; j_value *element, *schema; } d9_entry;
static d9_entry *d9_index;
static size_t d9_slots, d9_held;

static inline size_t d9_hash(const char *s)
{
    size_t h = 1469598103u;
    for (; *s; s++)
        h = (h ^ (unsigned char)*s) * 16777619u;
    return h;
}

static inline d9_entry *d9_slot(const char *id)
{
    size_t at = d9_hash(id) % d9_slots;
    while (d9_index[at].id != NULL && strcmp(d9_index[at].id, id) != 0)
        at = (at + 1) % d9_slots;
    return &d9_index[at];
}

static inline void d9_hold(const char *id, j_value *element, j_value *schema)
{
    d9_entry *e;
    if (2 * (d9_held + 1) > d9_slots) {
        d9_entry *old = d9_index;
        size_t i, slots = d9_slots;
        d9_slots = slots ? slots * 2 : 1024;
        d9_index = (d9_entry *)d9_alloc(d9_slots * sizeof *d9_index);
        for (i = 0; i < slots; i++)
            if (old[i].id != NULL)
                *d9_slot(old[i].id) = old[i];
        free(old);
    }
    e = d9_slot(id);
    if (e->id == NULL) {
        e->id = id;
        e->element = element;
        e->schema = schema;
        d9_held++;
    }
}

/* The schema a node stands for, for a value: references followed and the
 * alternative that fits it chosen. */
static inline j_value *d9_resolve(j_value *schema, const j_value *value)
{
    while (schema != NULL) {
        const char *ref = j_text_of(schema, "$ref");
        j_value *any = j_get(schema, "anyOf");
        j_value *one;
        if (ref != NULL) {
            schema = j_get(j_get(d9_schema, "$defs"), strrchr(ref, '/') + 1);
            continue;
        }
        if (any == NULL)
            any = j_get(schema, "oneOf");
        if (any == NULL)
            break;
        for (one = any->first; one != NULL; one = one->next) {
            const char *tag = j_text_of(value, "type");
            const char *type = j_text_of(one, "type");
            const char *of = j_text_of(
                j_get(j_get(one, "properties"), "type"), "const");
            if (type != NULL && strcmp(type, "null") == 0)
                continue;
            if (value != NULL && value->type == J_OBJECT) {
                if (type != NULL && strcmp(type, "object") != 0)
                    continue;
                if (of != NULL && (tag == NULL || strcmp(of, tag) != 0))
                    continue;
            }
            if (value != NULL && value->type == J_ARRAY && type != NULL
                && strcmp(type, "array") != 0)
                continue;
            break;
        }
        schema = one;
    }
    return schema;
}

static inline j_value *d9_property(j_value *schema, const j_value *value,
    const char *key)
{
    return j_get(j_get(d9_resolve(schema, value), "properties"), key);
}

static inline j_value *d9_items(j_value *schema, const j_value *value)
{
    return j_get(d9_resolve(schema, value), "items");
}

/* What an absent key of a schema node stands for; NULL where it says
 * nothing. */
static inline j_value *d9_default(j_value *schema)
{
    j_value *d = j_get(schema, "default");
    if (d == NULL)
        d = j_get(d9_resolve(schema, NULL), "default");
    return d;
}

static inline void d9_index_walk(j_value *value, j_value *schema)
{
    j_value *m;
    if (value->type == J_ARRAY) {
        j_value *items = d9_items(schema, value);
        for (m = value->first; m != NULL; m = m->next)
            d9_index_walk(m, items);
    } else if (value->type == J_OBJECT) {
        const char *id = j_text_of(value, "id");
        if (id != NULL)
            d9_hold(id, value, schema);
        for (m = value->first; m != NULL; m = m->next)
            d9_index_walk(m, d9_property(schema, value, m->key));
    }
}

/* The element of a label. */
static inline d9_entry *d9_element(const char *id)
{
    d9_entry *e = d9_slot(id);
    if (e->id == NULL)
        d9_die("the document has no element %s", id);
    return e;
}

/* ---- comparison ---- */

typedef enum {
    D9_EQUAL,   /* the same value */
    D9_REF,     /* labels against handles; a raw reference is skipped */
    D9_PRESENT  /* equal where the document has the key */
} d9_mode;

/* An absent value: null, an empty list, or an object of them. */
static inline bool d9_empty(const j_value *v)
{
    const j_value *m;
    if (v == NULL || v->type == J_NULL)
        return true;
    if (v->type == J_ARRAY)
        return v->count == 0;
    if (v->type != J_OBJECT)
        return false;
    for (m = v->first; m != NULL; m = m->next)
        if (!d9_empty(m))
            return false;
    return true;
}

/* Whether `got` is what the document holds in `doc`, of the schema node
 * `schema`. `doc` is NULL for a key that is left out. */
static inline bool d9_same(const j_value *got, j_value *doc, j_value *schema,
    const char *key, d9_mode mode)
{
    const j_value *g;
    j_value *m;
    if (doc == NULL) {
        if (mode == D9_PRESENT)
            return true;
        doc = d9_default(schema);
        if (doc == NULL && key != NULL && strcmp(key, "layer") == 0) {
            /* A data value holds no layer for the default one. */
            if (got->type == J_NULL)
                return true;
            doc = d9_default_layer;
        }
        if (doc == NULL)
            return d9_empty(got);
    }
    /* A reference the document could not name. */
    if (doc->type == J_OBJECT && doc->count == 1 && j_get(doc, "raw") != NULL)
        return true;
    if (got->type != doc->type) {
        /* An absent list, against an empty one. */
        return d9_empty(got) && d9_empty(doc);
    }
    switch (got->type) {
    case J_NULL:
        return true;
    case J_BOOL:
        return got->truth == doc->truth;
    case J_NUMBER:
        return got->number == doc->number;
    case J_STRING:
        return strcmp(got->text, doc->text) == 0;
    case J_ARRAY: {
        j_value *items = d9_items(schema, doc);
        if (got->count != doc->count)
            return false;
        for (g = got->first, m = doc->first; g != NULL;
             g = g->next, m = m->next)
            if (!d9_same(g, m, items, key, mode))
                return false;
        return true;
    }
    case J_OBJECT:
        for (g = got->first; g != NULL; g = g->next)
            if (!d9_same(g, j_get(doc, g->key),
                    d9_property(schema, doc, g->key), g->key, mode))
                return false;
        /* What the document holds and the value does not: the parts a
         * package does not show. */
        for (m = doc->first; m != NULL; m = m->next)
            if (j_get(got, m->key) == NULL && strcmp(m->key, "stored") != 0
                && strcmp(m->key, "undecoded") != 0)
                return false;
        return true;
    }
    return false;
}

static inline void d9_fail(const char *what, const char *of, const char *got,
    const j_value *doc)
{
    d9_text t = {0};
    t_clear(&t);
    if (doc == NULL)
        t_raw(&t, "no key");
    else if (doc->type == J_STRING)
        t_string(&t, doc->text);
    else if (doc->type == J_NUMBER)
        t_number(&t, doc->number);
    else
        t_raw(&t, doc->type == J_ARRAY ? "an array"
            : doc->type == J_OBJECT ? "an object" : "null or a boolean");
    fprintf(stderr, "d9: %s: %s of %s: %.300s, the document has %s\n",
        d9_file, what, of, got, t.p);
    free(t.p);
    if (++d9_failures > 40)
        d9_die("too many failures");
}

/* A getter's value against the key `path` of an object of the document. A
 * `path` of "." is the object, each field of the value against the key of
 * its name. */
static inline void d9_check(const char *what, const char *of, const char *text,
    j_value *element, j_value *schema, const char *path, d9_mode mode)
{
    const j_value *got = j_parse(text);
    j_value *doc = element;
    const char *key = NULL;
    static char part[64];
    d9_checks++;
    if (strcmp(path, ".") == 0) {
        const j_value *g;
        for (g = got->first; g != NULL; g = g->next)
            if (!d9_same(g, j_get(element, g->key),
                    d9_property(schema, element, g->key), g->key, D9_EQUAL))
                d9_fail(what, of, g->key, j_get(element, g->key));
        return;
    }
    for (;;) {
        size_t n = strcspn(path, ".");
        if (n >= sizeof part)
            d9_die("a long key");
        memcpy(part, path, n);
        part[n] = '\0';
        key = part;
        schema = d9_property(schema, doc, part);
        doc = j_get(doc, part);
        if (path[n] == '\0')
            break;
        path += n + 1;
        if (doc == NULL && mode != D9_PRESENT) {
            doc = d9_default(schema);
        }
    }
    if (!d9_same(got, doc, schema, key, mode))
        d9_fail(what, of, text, doc);
}

/* A list of handles against the ids of a list of elements. */
static inline void d9_check_ids(const char *what, const char *of, const char *text,
    j_value *element, const char *key)
{
    const j_value *got = j_parse(text);
    j_value *doc = j_get(element, key);
    const j_value *g;
    j_value *m;
    bool same = got->count == (doc ? doc->count : 0);
    d9_checks++;
    for (g = got->first, m = doc ? doc->first : NULL; same && g != NULL;
         g = g->next, m = m->next) {
        const char *id = m->type == J_STRING ? m->text : j_text_of(m, "id");
        same = id != NULL && strcmp(g->text, id) == 0;
    }
    if (!same)
        d9_fail(what, of, text, doc);
}

/* The vertices of a loop, or of each of a list of loops. */
static inline void d9_check_vertices(const char *what, const char *of,
    const char *text, j_value *element, const char *key)
{
    const j_value *got = j_parse(text);
    j_value *doc = j_get(element, key);
    d9_checks++;
    if (got->type == J_OBJECT) {
        if (!d9_same(j_get(got, "vertices"), doc, NULL, NULL, D9_REF))
            d9_fail(what, of, text, doc);
        return;
    }
    {
        const j_value *g;
        j_value *m = doc ? doc->first : NULL;
        bool same = got->count == (doc ? doc->count : 0);
        for (g = got->first; same && g != NULL; g = g->next, m = m->next)
            same = d9_same(j_get(g, "vertices"), m, NULL, NULL, D9_REF);
        if (!same)
            d9_fail(what, of, text, doc);
    }
}

/* The value against the first element of the key's list. */
static inline void d9_check_first(const char *what, const char *of, const char *text,
    j_value *element, j_value *schema, const char *key)
{
    const j_value *got = j_parse(text);
    j_value *doc = j_get(element, key);
    d9_checks++;
    if (doc == NULL || doc->count == 0) {
        if (got->type != J_NULL)
            d9_fail(what, of, text, doc);
        return;
    }
    if (!d9_same(got, doc->first,
            d9_items(d9_property(schema, element, key), doc), key, D9_EQUAL))
        d9_fail(what, of, text, doc->first);
}

/* A value as text, for a failure. */
static inline void d9_describe(d9_text *t, const j_value *v)
{
    const j_value *m;
    switch (v->type) {
    case J_NULL: t_raw(t, "null"); break;
    case J_BOOL: t_bool(t, v->truth); break;
    case J_NUMBER: t_number(t, v->number); break;
    case J_STRING: t_string(t, v->text); break;
    default:
        t_raw(t, v->type == J_ARRAY ? "[" : "{");
        for (m = v->first; m != NULL && t->len < 300; m = m->next) {
            if (m->key != NULL) {
                t_raw(t, m->key);
                t_raw(t, ":");
            }
            d9_describe(t, m);
            t_raw(t, ",");
        }
        t_raw(t, v->type == J_ARRAY ? "]" : "}");
    }
}

/* What a setter left against the value it was given. */
static inline void d9_round(const char *what, const char *of, const j_value *want,
    const j_value *got)
{
    d9_checks++;
    if (!d9_same(got, (j_value *)want, NULL, NULL, D9_EQUAL)) {
        d9_text a = {0}, b = {0};
        d9_describe(&a, want);
        d9_describe(&b, got);
        fprintf(stderr, "d9: %s: %s of %s: set %.300s, read %.300s\n",
            d9_file, what, of, a.p, b.p);
        free(a.p);
        free(b.p);
        if (++d9_failures > 40)
            d9_die("too many failures");
    }
}

/* The member of an object's text; null where it has none. */
static inline j_value *d9_member(const char *text, const char *key)
{
    j_value *m = j_get(j_parse(text), key);
    return m != NULL ? m : d9_new_value(J_NULL);
}

static inline void d9_doubles(const j_value *v, double *out, size_t n)
{
    const j_value *m = v->type == J_ARRAY ? v->first : NULL;
    size_t i;
    for (i = 0; i < n; i++, m = m ? m->next : NULL)
        out[i] = m != NULL ? m->number : 0;
}

static inline void d9_refused(const char *what, const char *of, const char *given)
{
    fprintf(stderr, "d9: %s: %s of %s refused %.300s: %s\n", d9_file, what, of,
        given, skpwright_last_error());
    if (++d9_failures > 40)
        d9_die("too many failures");
}

static inline char *d9_read(const char *path)
{
    FILE *f = fopen(path, "rb");
    long size = 0;
    char *text;
    if (f == NULL || fseek(f, 0, SEEK_END) != 0 || (size = ftell(f)) < 0)
        d9_die("cannot read %s", path);
    rewind(f);
    text = (char *)d9_alloc((size_t)size + 1);
    if (fread(text, 1, (size_t)size, f) != (size_t)size)
        d9_die("cannot read %s", path);
    fclose(f);
    return text;
}

/* Read the document of a model and index it. */
static inline void d9_load_document(skpwright_model *m, const char *file)
{
    skpwright_layer_id_t layer;
    char *label;
    d9_file = file;
    if (d9_schema == NULL)
        d9_schema = j_parse(d9_read("api/skpwright.schema.json"));
    if (d9_index != NULL)
        memset(d9_index, 0, d9_slots * sizeof *d9_index);
    d9_held = 0;
    d9_doc = j_parse(skpwright_model_json(m));
    d9_index_walk(d9_doc, d9_schema);
    D9_OK(skpwright_model_default_layer(m, &layer));
    D9_OK(skpwright_id_format("layer", 0, layer.n, &label));
    d9_default_layer = d9_new_value(J_STRING);
    d9_default_layer->text = label;
}

/* The geometry element of a container: the first that names it. */
static inline j_value *d9_run(const char *within)
{
    j_value *run = j_get(d9_doc, "geometry");
    for (run = run ? run->first : NULL; run != NULL; run = run->next) {
        const char *of = j_text_of(run, "within");
        if (of != NULL && strcmp(of, within) == 0)
            return run;
    }
    return NULL;
}

static inline j_value *d9_run_schema(void)
{
    return d9_items(d9_property(d9_schema, d9_doc, "geometry"),
        j_get(d9_doc, "geometry"));
}

#endif

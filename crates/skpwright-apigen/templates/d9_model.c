
/* ---- the model, its containers and what is keyed by name ---- */

/* The elements of a model-wide list that are in a container. */
static j_value *d9_within(const char *key, const char *within)
{
    j_value *from = j_get(d9_doc, key);
    j_value *out = d9_new_value(J_OBJECT);
    j_value *list = d9_new_value(J_ARRAY);
    j_value **tail = &list->first;
    j_value *e;
    for (e = from ? from->first : NULL; e != NULL; e = e->next) {
        const char *of = j_text_of(e, "within");
        j_value *copy;
        if (strcmp(of ? of : "root", within) != 0)
            continue;
        copy = d9_new_value(J_OBJECT);
        *copy = *e;
        copy->next = NULL;
        *tail = copy;
        tail = &copy->next;
        list->count++;
    }
    list->key = (char *)key;
    out->first = list;
    out->count = 1;
    return out;
}

static void model_gets(skpwright_model *m)
{
    size_t c;
/*MODEL_GETS*/
    for (c = 0; c < containers.n; c++) {
        const char *within = containers.text[c];
        j_value *run = d9_run(within);
        (void)run;
/*CONTAINER_GETS*/
    }
}

static void model_sets(skpwright_model *m)
{
    size_t c;
/*MODEL_SETS*/
    for (c = 0; c < containers.n; c++) {
        const char *within = containers.text[c];
/*CONTAINER_SETS*/
    }
}

/* The owners of attributes the document names, each once. */
static size_t owners(j_value ***out)
{
    j_value *list = j_get(d9_doc, "attributes");
    j_value *e;
    size_t n = 0;
    *out = (j_value **)d9_alloc((list ? list->count : 0) * sizeof **out);
    for (e = list ? list->first : NULL; e != NULL; e = e->next) {
        const char *owner = j_text_of(e, "owner");
        size_t i;
        if (owner == NULL)
            continue;
        for (i = 0; i < n; i++)
            if (strcmp(j_text_of((*out)[i], "owner"), owner) == 0)
                break;
        if (i == n)
            (*out)[n++] = e;
    }
    return n;
}

/* The entry of an owner: the dictionaries of each entry that names it, one
 * list after the other, as the getter gives them. */
static j_value *dictionaries_of(const char *owner)
{
    j_value *from = j_get(d9_doc, "attributes");
    j_value *entry = d9_new_value(J_OBJECT);
    j_value *list = d9_new_value(J_ARRAY);
    j_value **tail = &list->first;
    j_value *e, *d;
    for (e = from ? from->first : NULL; e != NULL; e = e->next) {
        const char *of = j_text_of(e, "owner");
        j_value *held = j_get(e, "dictionaries");
        if (of == NULL || strcmp(of, owner) != 0)
            continue;
        for (d = held ? held->first : NULL; d != NULL; d = d->next) {
            j_value *copy = d9_new_value(J_OBJECT);
            *copy = *d;
            copy->next = NULL;
            *tail = copy;
            tail = &copy->next;
            list->count++;
        }
    }
    list->key = (char *)"dictionaries";
    entry->first = list;
    entry->count = 1;
    return entry;
}

static void attributes(skpwright_model *m)
{
    j_value *schema = d9_items(d9_property(d9_schema, d9_doc, "attributes"),
        j_get(d9_doc, "attributes"));
    j_value **list;
    size_t i, n = owners(&list);
    char *v;
    for (i = 0; i < n; i++) {
        const char *owner = j_text_of(list[i], "owner");
        D9_OK(skpwright_model_attributes(m, owner, &v));
        t_clear(&t);
        t_json(&t, v);
        d9_check("Model::attributes", owner, t.p, dictionaries_of(owner),
            schema, "dictionaries", D9_EQUAL);
        skpwright_string_free(v);
    }
    for (i = 0; i < n; i++) {
        const char *owner = j_text_of(list[i], "owner");
        const char *from = j_text_of(list[(i + 1) % n], "owner");
        /* The setter is coupled: the model keeps its GeoReference, so the
         * model is given its own dictionaries. */
        if (strcmp(owner, "model") == 0)
            from = owner;
        D9_OK(skpwright_model_attributes(m, from, &v));
        t_clear(&want);
        t_json(&want, v);
        skpwright_string_free(v);
        if (skpwright_model_set_attributes(m, owner, want.p) != 0) {
            d9_refused("Model::set_attributes", owner, want.p);
            continue;
        }
        D9_OK(skpwright_model_attributes(m, owner, &v));
        d9_round("Model::set_attributes", owner, j_parse(want.p), j_parse(v));
        skpwright_string_free(v);
    }
    free(list);
}

/* The description of the kind of procedure of a name. */
static j_value *description_of(const char *kinds, const char *name)
{
    j_value *kind;
    for (kind = j_parse(kinds)->first; kind != NULL; kind = kind->next)
        if (strcmp(j_text_of(kind, "name"), name) == 0)
            return j_get(kind, "description");
    d9_die("no kind of procedure %s", name);
    return NULL;
}

static void procedure_kinds(skpwright_model *m)
{
    char *kinds, *v;
    j_value *list, *kind;
    D9_OK(skpwright_model_procedure_kinds(m, &kinds));
    list = j_parse(kinds);
    for (kind = list->first; kind != NULL; kind = kind->next) {
        j_value *from = kind->next ? kind->next : list->first;
        const char *name = j_text_of(kind, "name");
        const char *text = j_text_of(from, "description");
        if (skpwright_model_set_procedure_kind_description(m, name, text) != 0) {
            d9_refused("Model::set_procedure_kind_description", name, text);
            continue;
        }
        D9_OK(skpwright_model_procedure_kinds(m, &v));
        d9_round("Model::set_procedure_kind_description", name,
            j_get(from, "description"), description_of(v, name));
        skpwright_string_free(v);
    }
    skpwright_string_free(kinds);
}

/* A vertex is put where it is. */
static void points(skpwright_model *m)
{
    skpwright_vertex_id_t *ids;
    size_t i, n = all_vertex(m, &ids);
    for (i = 0; i < n; i++) {
        double at[3], now[3];
        bool present;
        D9_OK(skpwright_model_point(m, ids[i], at, &present));
        if (!present)
            continue;
        if (skpwright_model_set_point(m, ids[i], at) != 0) {
            d9_refused("Model::set_point", "a vertex", "its own point");
            continue;
        }
        D9_OK(skpwright_model_point(m, ids[i], now, &present));
        d9_checks++;
        if (!present || memcmp(at, now, sizeof at) != 0) {
            fprintf(stderr, "d9: %s: Model::set_point moved a vertex\n",
                d9_file);
            d9_failures++;
        }
    }
    free(ids);
}

static void read_containers(skpwright_model *m)
{
    skpwright_definition_id_t *ids;
    size_t i, n;
    D9_OK(skpwright_model_definitions(m, &ids, &n));
    containers.text = (char **)d9_alloc((n + 1) * sizeof *containers.text);
    containers.n = n + 1;
    D9_OK(skpwright_id_format("definition", 0, 0, &containers.text[0]));
    strcpy(containers.text[0], "root");
    for (i = 0; i < n; i++)
        D9_OK(skpwright_id_format("definition", 0, ids[i].n,
            &containers.text[i + 1]));
    skpwright_list_free(ids);
}

int main(void)
{
    static const char *const files[] = { /*FILES*/ };
    size_t f;
    for (f = 0; f < sizeof files / sizeof *files; f++) {
        skpwright_model *m;
        d9_file = files[f];
        m = skpwright_open(files[f]);
        if (m == NULL)
            d9_die("not read");
        d9_load_document(m, files[f]);
        read_containers(m);
/*GETS*/
        model_gets(m);
        attributes(m);
        /* The setters change the model: they come after every getter. */
/*SETS*/
        model_sets(m);
        procedure_kinds(m);
        points(m);
        printf("d9: %s: %zu checks so far, %d failures\n", files[f], d9_checks,
            d9_failures);
        skpwright_free(m);
    }
    return d9_failures != 0;
}

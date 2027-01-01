//! The generated tests of the C package, `tests/c/d9.c`: every getter with a
//! key of the document against that key, and every setter against the getter
//! that reads it back. `tests/c/d9_support.h`, written by hand, holds what
//! they are made of.

use std::collections::BTreeMap;

use super::{c_name, count, inner, item, put};
use crate::generate::api::{Api, Call, Kind, Language, On};
use crate::generate::MARK;
use crate::overlay::{Compare, D9 as Skip};
use crate::shape::{Class, Rule, Shape};
use crate::surface::{Argument, Json, Role, Value};
use crate::Finding;

/// The files the tests run over.
const FILES: [&str; 4] = [
    "corpus/2017/house.skp",
    "corpus/2025/genuine_scenes_2025.skp",
    "corpus/third-party/theater-2017.skp",
    // Every kind the API creates, which the three above do not hold
    // (`input-every-kind-latest.skp` of the acceptance example).
    "crates/skpwright-apigen/tests/data/built-every-kind.skp",
];

/// What a getter gives, held in the C variables of one block.
struct Read {
    /// The variables.
    decls: String,
    /// The out parameters of the call.
    outs: Vec<String>,
    /// The statements that write the value as JSON into the text `$`.
    say: String,
    free: String,
}

/// The kind of value a C variable of a getter holds, for the setter's sake.
enum Held {
    /// `v` and, when it can be absent, `present`.
    Value {
        optional: bool,
    },
    /// `v`, a string; NULL is absent.
    Text,
    Bytes,
    /// `v[n]` and, when it can be absent, `present`.
    Array {
        optional: bool,
    },
    /// `v` and `count`.
    Points,
    List {
        texts: bool,
    },
}

struct Gen<'a, 's> {
    api: &'a Api<'s>,
}

impl<'s> Gen<'_, 's> {
    /// The C expression of a handle as text in `t`.
    fn say_handle(&self, t: &str, s: &Shape, v: &str) -> Result<String, String> {
        let name = s.name.as_deref().unwrap_or_default();
        let kind = self
            .api
            .kinds
            .iter()
            .find(|k| k.id == name)
            .ok_or_else(|| format!("`{name}` is no handle"))?;
        let within = match kind.in_container {
            true => format!("{v}.within"),
            false => "0".to_string(),
        };
        Ok(format!(
            "t_handle({t}, \"{}\", {within}, {v}.n);",
            kind.word
        ))
    }

    /// One value that is no list, from the variable `v`.
    fn say_one(&self, t: &str, rule: Rule, s: &Shape, v: &str) -> Result<String, String> {
        Ok(match rule {
            Rule::Number => match s.name.as_deref() {
                Some("f32") => return Err("an f32 has no comparison".to_string()),
                _ => format!("t_number({t}, (double){v});"),
            },
            Rule::Int64 => format!("t_int64({t}, (unsigned long long){v});"),
            Rule::Bool => format!("t_bool({t}, {v});"),
            Rule::Handle => self.say_handle(t, s, v)?,
            Rule::Enum => format!(
                "t_string({t}, name_{}({v}));",
                s.name.as_deref().unwrap_or_default()
            ),
            _ => return Err(format!("{rule:?} is not one value")),
        })
    }

    fn read(&self, v: &Value) -> Result<(Read, Held), String> {
        let s = inner(v);
        let optional = v.crossing.optional;
        let mut r = Read {
            decls: String::new(),
            outs: Vec::new(),
            say: String::new(),
            free: String::new(),
        };
        let rule = v.crossing.rule;
        let held = match rule {
            Rule::Number | Rule::Int64 | Rule::Bool | Rule::Handle | Rule::Enum => {
                let (c, _) = super::plain(self.api, rule, s)?;
                r.decls = format!("{c} v;\n");
                r.outs.push("&v".to_string());
                let one = self.say_one("$", rule, s, "v")?;
                if optional {
                    r.decls.push_str("bool present;\n");
                    r.outs.push("&present".to_string());
                    r.say = format!("if (present) {{ {one} }} else {{ t_null($); }}");
                } else {
                    r.say = one;
                }
                Held::Value { optional }
            }
            Rule::Array => {
                let n = count(s);
                let of = item(s)?;
                let handles = of.class == "handle";
                let c = match handles {
                    true => super::plain(self.api, Rule::Handle, of)?.0,
                    false => "double".to_string(),
                };
                r.decls = format!("{c} v[{n}];\n");
                r.outs.push("v".to_string());
                let one = match handles {
                    true => {
                        let one = self.say_handle("$", of, "v[k]")?;
                        format!(
                            "{{ size_t k; t_raw($, \"[\"); for (k = 0; k < {n}; k++) {{ \
                             if (k) t_raw($, \",\"); {one} }} t_raw($, \"]\"); }}"
                        )
                    }
                    false => format!("t_numbers($, v, {n});"),
                };
                if optional {
                    r.decls.push_str("bool present;\n");
                    r.outs.push("&present".to_string());
                    r.say = format!("if (present) {{ {one} }} else {{ t_null($); }}");
                } else {
                    r.say = one;
                }
                Held::Array { optional }
            }
            Rule::String | Rule::IdText | Rule::Release => {
                r.decls = "char *v = NULL;\n".to_string();
                r.outs.push("&v".to_string());
                r.say = "t_string($, v);".to_string();
                r.free = "skpwright_string_free(v);".to_string();
                Held::Text
            }
            Rule::Json | Rule::Options | Rule::View | Rule::Views | Rule::Walk => {
                r.decls = "char *v = NULL;\n".to_string();
                r.outs.push("&v".to_string());
                r.say = "t_json($, v);".to_string();
                r.free = "skpwright_string_free(v);".to_string();
                Held::Text
            }
            Rule::Bytes => {
                r.decls = "uint8_t *v = NULL;\nsize_t len = 0;\n".to_string();
                r.outs.extend(["&v".to_string(), "&len".to_string()]);
                r.say = "t_bytes($, v, len);".to_string();
                r.free = "skpwright_buffer_free(v, len);".to_string();
                Held::Bytes
            }
            Rule::Points => {
                r.decls = "double *v = NULL;\nsize_t count = 0;\n".to_string();
                r.outs.extend(["&v".to_string(), "&count".to_string()]);
                r.say = "if (v) t_points($, v, count); else t_null($);".to_string();
                r.free = "skpwright_list_free(v);".to_string();
                Held::Points
            }
            Rule::List => {
                let of = item(s)?;
                let (c, one, texts) = match of.class.as_str() {
                    "handle" => (
                        super::plain(self.api, Rule::Handle, of)?.0,
                        self.say_handle("$", of, "v[k]")?,
                        false,
                    ),
                    "enum" => (
                        super::plain(self.api, Rule::Enum, of)?.0,
                        self.say_one("$", Rule::Enum, of, "v[k]")?,
                        false,
                    ),
                    "id_text" | "release" | "string" => {
                        ("char *".to_string(), "t_string($, v[k]);".to_string(), true)
                    }
                    "number" => (
                        super::plain(self.api, Rule::Number, of)?.0,
                        self.say_one("$", Rule::Number, of, "v[k]")?,
                        false,
                    ),
                    other => return Err(format!("a list of {other} is not read")),
                };
                r.decls = format!("{c} *v = NULL;\nsize_t count = 0;\n");
                r.outs.extend(["&v".to_string(), "&count".to_string()]);
                r.say = format!(
                    "if (v) {{ size_t k; t_raw($, \"[\"); for (k = 0; k < count; k++) {{ \
                     if (k) t_raw($, \",\"); {one} }} t_raw($, \"]\"); }} else t_null($);"
                );
                r.free = "skpwright_list_free(v);".to_string();
                Held::List { texts }
            }
            rule => return Err(format!("{rule:?} is not read")),
        };
        Ok((r, held))
    }
}

/// The arguments of a setter, from what its getter gave.
struct Given {
    decls: String,
    args: Vec<String>,
    /// Whether the value is one the setter can be given.
    when: String,
    free: String,
}

/// The setter's arguments from the whole value of the getter.
fn given_whole(a: &Argument, held: &Held) -> Result<Given, String> {
    let takes_absent = a.value.crossing.optional;
    let mut g = Given {
        decls: String::new(),
        args: Vec::new(),
        when: "1".to_string(),
        free: String::new(),
    };
    let rule = a.value.crossing.rule;
    match held {
        Held::Value { optional } => {
            g.args.push(match (takes_absent, *optional) {
                (false, false) => "v".to_string(),
                (false, true) => {
                    g.when = "present".to_string();
                    "v".to_string()
                }
                (true, false) => "&v".to_string(),
                (true, true) => "present ? &v : NULL".to_string(),
            });
        }
        Held::Array { optional } => {
            g.args.push(match (takes_absent, *optional) {
                (_, false) => "v".to_string(),
                (true, true) => "present ? v : NULL".to_string(),
                (false, true) => {
                    g.when = "present".to_string();
                    "v".to_string()
                }
            });
        }
        Held::Text => {
            if !takes_absent && rule != Rule::Options {
                g.when = "v != NULL".to_string();
            }
            g.args.push("v".to_string());
        }
        Held::Bytes => {
            if !takes_absent {
                g.when = "v != NULL".to_string();
            }
            g.args.extend(["v".to_string(), "len".to_string()]);
        }
        Held::Points => g.args.extend(["v".to_string(), "count".to_string()]),
        Held::List { texts } => {
            let v = match texts {
                true => "(const char *const *)v",
                false => "v",
            };
            g.args.extend([v.to_string(), "count".to_string()]);
        }
    }
    Ok(g)
}

/// A setter's argument from the member `key` of the getter's object.
fn given_member(a: &Argument, at: usize, key: &str) -> Result<Given, String> {
    let takes_absent = a.value.crossing.optional;
    let part = format!("part{at}");
    let mut g = Given {
        decls: format!("j_value *{part} = d9_member(want.p, \"{key}\");\n"),
        args: Vec::new(),
        when: match takes_absent {
            true => "1".to_string(),
            false => format!("{part}->type != J_NULL"),
        },
        free: String::new(),
    };
    let absent = format!("{part}->type == J_NULL");
    match a.value.crossing.rule {
        Rule::String => g.args.push(format!("{part}->text")),
        Rule::Array => {
            let n = count(inner(&a.value));
            g.decls.push_str(&format!(
                "double n{at}[{n}];\nd9_doubles({part}, n{at}, {n});\n"
            ));
            g.args.push(format!("{absent} ? NULL : n{at}"));
        }
        Rule::Number => {
            g.decls
                .push_str(&format!("double n{at} = {part}->number;\n"));
            g.args.push(match takes_absent {
                true => format!("{absent} ? NULL : &n{at}"),
                false => format!("n{at}"),
            });
        }
        Rule::Bytes => {
            g.decls.push_str(&format!(
                "size_t len{at} = 0;\nuint8_t *b{at} = {absent} ? NULL : \
                 d9_unbase64({part}->text, &len{at});\n"
            ));
            g.args.extend([format!("b{at}"), format!("len{at}")]);
            g.free = format!("free(b{at});");
        }
        rule => return Err(format!("{rule:?} is not read from a member")),
    }
    Ok(g)
}

/// The containers of the model in C, or the one entity list of a kind.
fn collect(api: &Api, kind: &Kind, out: &mut String) -> Result<(), String> {
    let c = c_name(api, kind.id)?;
    let word = kind.word;
    let call = api
        .enumeration(kind)
        .ok_or_else(|| format!("`{word}` has no enumeration"))?;
    let name = call
        .name(Language::C)
        .ok_or_else(|| format!("`{}` has no name", call.item))?;
    let within = !call.args.is_empty();
    let fetch = match within {
        true => format!(
            "size_t i;\nfor (i = 0; i < containers.n; i++) {{\n{c} *got;\nsize_t n;\n\
             D9_OK({name}(m, containers.text[i], &got, &n));\n\
             APPEND(ids, held, got, n);\nskpwright_list_free(got);\n}}\n"
        ),
        false => format!(
            "{c} *got;\nsize_t n;\nD9_OK({name}(m, &got, &n));\n\
             APPEND(ids, held, got, n);\nskpwright_list_free(got);\n"
        ),
    };
    // A kind that nests gives its roots alone.
    let below = api.calls.iter().find(|c| {
        matches!(c.on, On::Entity { kind: k, .. } if k == word)
            && c.returns.as_ref().is_some_and(|v| {
                v.shape.item.as_ref().and_then(|i| i.name.as_deref()) == Some(kind.id)
            })
    });
    let nest = match below.and_then(|c| c.name(Language::C)) {
        Some(below) => format!(
            "{{\nsize_t at;\nfor (at = 0; at < held; at++) {{\n{c} *got;\nsize_t n;\n\
             D9_OK({below}(m, ids[at], &got, &n));\n\
             APPEND(ids, held, got, n);\nskpwright_list_free(got);\n}}\n}}\n"
        ),
        None => String::new(),
    };
    put(
        out,
        format_args!(
            "static size_t all_{word}(const skpwright_model *m, {c} **out)\n{{\n\
             {c} *ids = NULL;\nsize_t held = 0;\n{fetch}{nest}(void)m;\n*out = ids;\nreturn held;\n}}\n"
        ),
    );
    Ok(())
}

/// What the model, an entity or a container stands on in a test.
struct Subject {
    /// The arguments before the getter's outs.
    args: Vec<String>,
    /// The text that names it in a failure.
    of: &'static str,
}

/// The call of the getter into the variables of `read`.
fn get(name: &str, subject: &[String], read: &Read) -> String {
    let args: Vec<_> = subject.iter().chain(&read.outs).cloned().collect();
    format!("D9_OK({name}({}));\n", args.join(", "))
}

/// The block that checks one getter against the document.
fn check(
    g: &Gen,
    call: &Call,
    subject: &Subject,
    element: &str,
    schema: &str,
) -> Result<Option<String>, String> {
    let Some(Json::Key { key, compare }) = call.callable.and_then(|c| c.json.as_ref()) else {
        return Ok(None);
    };
    let Some(name) = call.name(Language::C) else {
        return Ok(None);
    };
    let returns = call.returns.as_ref().ok_or("a getter returns nothing")?;
    let (read, _) = g.read(returns)?;
    let key = key.strip_prefix("geometry.").unwrap_or(key).to_string();
    let item = &call.item;
    let of = subject.of;
    let compared = match compare {
        Compare::Ids => format!("d9_check_ids(\"{item}\", {of}, t.p, {element}, \"{key}\");"),
        Compare::Vertices => {
            format!("d9_check_vertices(\"{item}\", {of}, t.p, {element}, \"{key}\");")
        }
        Compare::First => {
            format!("d9_check_first(\"{item}\", {of}, t.p, {element}, {schema}, \"{key}\");")
        }
        compare => {
            let mode = match compare {
                Compare::Ref => "D9_REF",
                Compare::Present => "D9_PRESENT",
                _ => "D9_EQUAL",
            };
            format!("d9_check(\"{item}\", {of}, t.p, {element}, {schema}, \"{key}\", {mode});")
        }
    };
    let say = read.say.replace('$', "&t");
    Ok(Some(format!(
        "{{\n{}{}t_clear(&t);\n{say}\n{compared}\n{}\n}}\n",
        read.decls,
        get(name, &subject.args, &read),
        read.free
    )))
}

/// The block that gives a setter a value and reads it back.
///
/// `from` and `to` are the arguments of the entity the value comes from and of
/// the one it is set on.
fn round(
    g: &Gen,
    setter: &Call,
    from: &[String],
    to: &[String],
    of: &str,
) -> Result<Option<String>, String> {
    let Some(name) = setter.name(Language::C) else {
        return Ok(None);
    };
    let callable = setter.callable.ok_or("a setter with no entry")?;
    let (getter, path) = g.api.getter(setter).ok_or("no getter reads it back")?;
    let get_name = getter
        .name(Language::C)
        .ok_or_else(|| format!("`{}` has no name", getter.item))?;
    let returns = getter.returns.as_ref().ok_or("a getter returns nothing")?;
    let (read, held) = g.read(returns)?;
    // The arguments that are the value, not where it goes.
    let value: Vec<&Argument> = setter.args.iter().skip(getter.args.len()).collect();
    let member = path.first().copied();
    let views = returns.crossing.rule == Rule::View;
    let mut parts = Vec::new();
    match (member, views && value.len() > 1) {
        (Some(key), _) => {
            let [a] = value.as_slice() else {
                return Err("a part of a value is one argument".to_string());
            };
            parts.push(given_member(a, 0, key)?);
        }
        (None, true) => {
            for (i, a) in value.iter().enumerate() {
                parts.push(given_member(a, i, &a.name)?);
            }
        }
        (None, false) => {
            let [a] = value.as_slice() else {
                return Err("a value of several arguments needs a view".to_string());
            };
            parts.push(given_whole(a, &held)?);
        }
    }
    let item = &setter.item;
    let coupled = callable.coupled.is_some();
    let pick = |t: &str| match member {
        Some(key) => format!("d9_member({t}.p, \"{key}\")"),
        None => format!("j_parse({t}.p)"),
    };
    let mut when: Vec<String> = parts
        .iter()
        .map(|p| p.when.clone())
        .filter(|w| w != "1")
        .collect();
    // A coupled setter is called where its getter returns a value.
    if coupled {
        when.push(format!("{}->type != J_NULL", pick("want")));
    }
    let when = match when.is_empty() {
        true => "1".to_string(),
        false => when.join(" && "),
    };
    let decls: String = parts.iter().map(|p| p.decls.clone()).collect();
    let frees: String = parts.iter().map(|p| p.free.clone()).collect();
    let args: Vec<_> = to
        .iter()
        .cloned()
        .chain(parts.iter().flat_map(|p| p.args.clone()))
        .collect();
    let say_want = read.say.replace('$', "&want");
    let say_got = read.say.replace('$', "&t");
    let again = read.decls.clone();
    Ok(Some(format!(
        "{{\n{}{}t_clear(&want);\n{say_want}\n{decls}if ({when}) {{\n\
         if ({name}({}) != 0) d9_refused(\"{item}\", {of}, want.p);\n\
         else {{\n{again}{}t_clear(&t);\n{say_got}\n\
         d9_round(\"{item}\", {of}, {}, {});\n{}\n}}\n}}\n{frees}{}\n}}\n",
        read.decls,
        get(get_name, from, &read),
        args.join(", "),
        get(get_name, to, &read),
        pick("want"),
        pick("t"),
        read.free,
        read.free,
    )))
}

fn is_setter(c: &Call) -> bool {
    c.callable
        .is_some_and(|f| f.role == Some(Role::Setter) && f.d9 != Some(Skip::Skip))
}

/// The calls on the entities of a kind, or on the model with `None`.
fn on<'a, 's>(api: &'a Api<'s>, kind: Option<&'a str>) -> impl Iterator<Item = &'a Call<'s>> {
    api.calls.iter().filter(move |c| match (c.on, kind) {
        (On::Entity { kind: k, .. }, Some(of)) => k == of,
        (On::Model { .. }, None) => true,
        _ => false,
    })
}

/// The text of the program, or what in the table it has no code for.
pub fn program(api: &Api) -> Result<String, Vec<Finding>> {
    let g = Gen { api };
    let mut findings = Vec::new();
    let mut out = format!(
        "/* {MARK} */\n\
         /* Every getter with a key of the document against that key, and every\n \
         * setter against the getter that reads it back. */\n\
         #include \"d9_support.h\"\n\n\
         static d9_text t, want;\n\n\
         static struct {{ size_t n; char **text; }} containers;\n\n\
         #define APPEND(list, held, got, n)                                           \\\n\
         \x20   do {{                                                                     \\\n\
         \x20       void *more = realloc(list, ((held) + (n) + 1) * sizeof *(list));       \\\n\
         \x20       if (more == NULL)                                                    \\\n\
         \x20           d9_die(\"out of memory\");                                          \\\n\
         \x20       list = more;                                                         \\\n\
         \x20       if (n)                                                               \\\n\
         \x20           memcpy((list) + (held), got, (n) * sizeof *(list));              \\\n\
         \x20       (held) += (n);                                                       \\\n\
         \x20   }} while (0)\n\n"
    );
    // The names of the enums. Each is written after the body is made, and
    // only where the body calls it: an unused static function is a warning
    // under -Wall -Werror on some compilers.
    let helpers_at = out.len();
    let mut helpers: Vec<(String, String)> = Vec::new();
    for (name, t) in &api.surface.types {
        if t.class != Some(Class::Enum) || t.exclude.is_some() {
            continue;
        }
        let Ok(c) = c_name(api, name) else { continue };
        let cases: String = t
            .variants
            .iter()
            .map(|v| format!("case {}: return \"{}\";\n", v.number.unwrap_or(0), v.json))
            .collect();
        helpers.push((
            name.to_string(),
            format!(
                "static inline const char *name_{name}({c} v)\n{{\nswitch ((int)v) {{\n{cases}}}\nreturn \"?\";\n}}\n"
            ),
        ));
    }
    let mut blocks: BTreeMap<&str, (String, String)> = BTreeMap::new();
    for kind in &api.kinds {
        if let Err(text) = collect(api, kind, &mut out) {
            findings.push(Finding::new(kind.id, format!("in C's tests: {text}")));
            continue;
        }
        let subject = Subject {
            args: vec!["m".to_string(), "ids[i]".to_string()],
            of: "label",
        };
        let to = subject.args.clone();
        let from = vec!["m".to_string(), "ids[(i + 1) % n]".to_string()];
        let own = to.clone();
        let (gets, sets) = blocks.entry(kind.word).or_default();
        for call in on(api, Some(kind.word)) {
            let result = if is_setter(call) {
                let coupled = call.callable.is_some_and(|c| c.coupled.is_some());
                let from = if coupled { &own } else { &from };
                round(&g, call, from, &to, "label").map(|b| sets.extend(b))
            } else {
                check(&g, call, &subject, "e->element", "e->schema").map(|b| gets.extend(b))
            };
            if let Err(text) = result {
                findings.push(Finding::new(&call.item, format!("in C's tests: {text}")));
            }
        }
    }
    // The model's own, and those of each container.
    let (mut model_gets, mut container_gets) = (String::new(), String::new());
    let (mut model_sets, mut container_sets) = (String::new(), String::new());
    for call in on(api, None) {
        // These have blocks of their own, below.
        if matches!(
            call.item.as_str(),
            "Model::attributes"
                | "Model::set_attributes"
                | "Model::set_procedure_kind_description"
                | "Model::set_point"
        ) {
            continue;
        }
        let per_container = call
            .args
            .first()
            .is_some_and(|a| a.value.shape.name.as_deref() == Some("Entities"));
        let result = if is_setter(call) {
            let args = match per_container {
                true => vec!["m".to_string(), "within".to_string()],
                false => vec!["m".to_string()],
            };
            let into = match per_container {
                true => &mut container_sets,
                false => &mut model_sets,
            };
            let of = if per_container {
                "within"
            } else {
                "\"the model\""
            };
            round(&g, call, &args, &args, of).map(|b| into.extend(b))
        } else if matches!(
            call.callable.and_then(|c| c.json.as_ref()),
            Some(Json::Key { .. })
        ) {
            let (subject, element, schema, into) = match per_container {
                true => (
                    Subject {
                        args: vec!["m".to_string(), "within".to_string()],
                        of: "within",
                    },
                    "run",
                    "d9_run_schema()",
                    &mut container_gets,
                ),
                false => (
                    Subject {
                        args: vec!["m".to_string()],
                        of: "\"the model\"",
                    },
                    "d9_doc",
                    "d9_schema",
                    &mut model_gets,
                ),
            };
            // The kinds the model lists are checked as lists of ids.
            let geometry = matches!(
                call.callable.and_then(|c| c.json.as_ref()),
                Some(Json::Key { key, .. }) if key.starts_with("geometry.")
            );
            // A list of the whole model, of which the container has a part.
            let part = match call.callable.and_then(|c| c.json.as_ref()) {
                Some(Json::Key { key, .. }) if per_container && !geometry => {
                    format!("d9_within(\"{key}\", within)")
                }
                _ => element.to_string(),
            };
            check(&g, call, &subject, &part, schema).map(|b| into.extend(b))
        } else {
            Ok(())
        };
        if let Err(text) = result {
            findings.push(Finding::new(&call.item, format!("in C's tests: {text}")));
        }
    }
    if !findings.is_empty() {
        return Err(findings);
    }
    for (word, (gets, sets)) in &blocks {
        let Some(kind) = api.kind(word) else { continue };
        let c = c_name(api, kind.id).unwrap_or_default();
        let within = if kind.in_container {
            "ids[i].within"
        } else {
            "0"
        };
        for (what, body, element) in [("get", gets, "d9_entry *e;\n"), ("set", sets, "")] {
            let find = if element.is_empty() {
                ""
            } else {
                "e = d9_element(label);\n"
            };
            put(
                &mut out,
                format_args!(
                    "static void {what}_{word}(skpwright_model *m)\n{{\n{c} *ids;\n\
                     size_t i, n = all_{word}(m, &ids);\nfor (i = 0; i < n; i++) {{\n\
                     char *label;\n{element}\
                     D9_OK(skpwright_id_format(\"{word}\", {within}, ids[i].n, &label));\n\
                     {find}{body}skpwright_string_free(label);\n}}\nfree(ids);\n}}\n"
                ),
            );
        }
    }
    let gets: String = blocks.keys().map(|w| format!("get_{w}(m);\n")).collect();
    let sets: String = blocks.keys().map(|w| format!("set_{w}(m);\n")).collect();
    let text = include_str!("../../../templates/d9_model.c")
        .replace("/*MODEL_GETS*/\n", &model_gets)
        .replace("/*CONTAINER_GETS*/\n", &container_gets)
        .replace("/*MODEL_SETS*/\n", &model_sets)
        .replace("/*CONTAINER_SETS*/\n", &container_sets)
        .replace("/*GETS*/\n", &gets)
        .replace("/*SETS*/\n", &sets)
        .replace("/*FILES*/", &FILES.map(|f| format!("\"{f}\"")).join(", "));
    out.push_str(&text);
    let used: String = helpers
        .iter()
        .filter(|(name, _)| out[helpers_at..].contains(&format!("name_{name}(")))
        .map(|(_, helper)| helper.as_str())
        .collect();
    out.insert_str(helpers_at, &used);
    Ok(out)
}

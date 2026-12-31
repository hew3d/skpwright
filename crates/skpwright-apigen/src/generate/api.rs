//! The table as an emitter needs it.

use std::collections::{BTreeMap, BTreeSet};

use crate::overlay::PerLanguage;
use crate::shape::{Class, Crossing, Rule, Shape};
use crate::surface::{Argument, Callable, Constant, Receiver, Role, Surface, TypeItem, Value};
use crate::Finding;

/// The packages, in the order of [`PerLanguage::all`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[allow(dead_code)] // JavaScript and Python have no emitter yet.
pub enum Language {
    C,
    JavaScript,
    Python,
}

/// The name of the package `language`, if it has one.
pub fn name_in(names: &PerLanguage, language: Language) -> Option<&str> {
    names.all()[language as usize]
}

/// A kind of entity: its handle and the class of its two views.
pub struct Kind<'a> {
    /// `HatchPattern`.
    #[allow(dead_code)] // For the classes of JavaScript and Python.
    pub name: &'a str,
    /// `hatch_pattern`: the word of the handle's text, and the name of the
    /// lookup on the model.
    pub word: &'a str,
    /// The type of the handle, `HatchPatternId`.
    pub id: &'a str,
    pub handle: &'a TypeItem,
    /// Whether the handle names a container.
    pub in_container: bool,
    /// Whether there is a view that changes it.
    #[allow(dead_code)] // For the classes of JavaScript and Python.
    pub changes: bool,
}

/// What a call is made on.
#[derive(Clone, Copy)]
pub enum On<'a> {
    /// No model: a free function, or one of a type.
    Nothing,
    /// The model, which it changes or not.
    Model { changes: bool },
    /// The entity of a handle, looked up in the model.
    Entity { kind: &'a str, changes: bool },
}

impl On<'_> {
    pub fn changes(self) -> bool {
        matches!(
            self,
            On::Model { changes: true } | On::Entity { changes: true, .. }
        )
    }
}

/// How an argument of the Rust function is made of the package's.
pub enum Pass {
    /// The argument at this position.
    One(usize),
    /// The tuple of these; if it is optional, the first one being absent
    /// makes it absent.
    Tuple { of: Vec<usize>, optional: bool },
}

/// What a call runs.
pub enum Target<'a> {
    /// `Model::name(..)`, `Color::new(..)`, or `name(..)` without a type.
    Path(String),
    /// A method of `self`, where `self` is the model or the entity.
    Method(&'a str),
    /// A method of the first argument.
    OfFirst(&'a str),
    /// The constant of a type.
    Constant(String),
    /// A function of the shared module, given the model first when it is one
    /// on a model. It can fail.
    Shared(&'static str),
}

/// A call every package has, unless its name there is `None`.
pub struct Call<'a> {
    /// The item in the table, `MaterialMut::set_name`.
    pub item: String,
    /// The type it belongs to, for a value type's function or constant.
    #[allow(dead_code)] // For the classes of JavaScript and Python.
    pub of: Option<&'a str>,
    pub on: On<'a>,
    pub target: Target<'a>,
    /// The arguments as a package takes them: tuples are spread, a predicate
    /// is the list of handles to keep, and the value a method is called on
    /// comes first.
    pub args: Vec<Argument>,
    /// The Rust function's own arguments, made of those.
    pub pass: Vec<Pass>,
    /// What it returns. Never [`Rule::UvAt`], which is resolved here.
    pub returns: Option<Value>,
    pub fallible: bool,
    pub names: &'a PerLanguage,
    pub doc: &'a str,
    /// The entry in the table: its role, and what the generated tests need.
    /// `None` for a constant.
    pub callable: Option<&'a Callable>,
}

impl Call<'_> {
    /// Its name in a package; `None` where the package has no such call.
    pub fn name(&self, language: Language) -> Option<&str> {
        name_in(self.names, language)
    }

    /// Whether it gives the entity object of a handle, which is a matter of
    /// the package's own classes.
    #[allow(dead_code)] // For the classes of JavaScript and Python.
    pub fn is_entity(&self) -> bool {
        self.callable.is_some_and(|c| c.role == Some(Role::Entity))
    }
}

pub struct Api<'a> {
    pub surface: &'a Surface,
    pub kinds: Vec<Kind<'a>>,
    /// Every call, in the order of the table.
    pub calls: Vec<Call<'a>>,
    /// The types a package takes as a structured argument, or inside one.
    pub taken: BTreeSet<&'a str>,
}

fn shape(class: &str, name: Option<&str>) -> Shape {
    Shape {
        class: class.to_string(),
        name: name.map(str::to_string),
        ..Shape::default()
    }
}

fn numbers(len: usize) -> Shape {
    Shape {
        len: Some(len),
        item: Some(Box::new(shape("number", Some("f64")))),
        ..shape("array", None)
    }
}

fn optional(of: Shape) -> Shape {
    Shape {
        item: Some(Box::new(of)),
        ..shape("option", None)
    }
}

fn value(shape: Shape, rule: Rule, optional: bool) -> Value {
    Value {
        shape,
        crossing: Crossing {
            rule,
            optional,
            members: Vec::new(),
        },
    }
}

fn argument(name: &str, value: Value) -> Argument {
    Argument {
        name: name.to_string(),
        names: PerLanguage::default(),
        spread: Vec::new(),
        value,
    }
}

impl<'a> Api<'a> {
    pub fn new(surface: &'a Surface, findings: &mut Vec<Finding>) -> Api<'a> {
        let mut api = Api {
            surface,
            kinds: Vec::new(),
            calls: Vec::new(),
            taken: BTreeSet::new(),
        };
        for (id, t) in &surface.types {
            if let (Some(Class::Handle), Some(word)) = (t.class, &t.kind) {
                let name = id.strip_suffix("Id").unwrap_or(id);
                api.kinds.push(Kind {
                    name,
                    word,
                    id,
                    handle: t,
                    in_container: t.in_container == Some(true),
                    changes: surface.types.contains_key(&format!("{name}Mut")),
                });
            }
        }
        for (owner, t) in &surface.types {
            if t.exclude.is_some() {
                continue;
            }
            for (name, c) in &t.methods {
                if c.call {
                    let item = format!("{owner}::{name}");
                    match api.method(item.clone(), owner, t, name, c) {
                        Ok(call) => api.calls.push(call),
                        Err(text) => findings.push(Finding::new(item, text)),
                    }
                }
            }
            for (name, c) in &t.constants {
                if c.exclude.is_none() {
                    api.calls.push(constant(owner, name, c));
                }
            }
        }
        for (name, c) in &surface.functions {
            if c.call {
                api.calls.push(call(
                    name.clone(),
                    None,
                    On::Nothing,
                    Target::Path(name.clone()),
                    c,
                ));
            }
        }
        api.taken = taken(&api);
        api
    }

    fn method(
        &self,
        item: String,
        owner: &'a str,
        t: &'a TypeItem,
        name: &'a str,
        c: &'a Callable,
    ) -> Result<Call<'a>, String> {
        let changes = c.receiver == Some(Receiver::Mut);
        let object = matches!(t.class, Some(Class::Model | Class::Entity));
        let mut out = match (c.receiver, t.class) {
            (None, _) => {
                let of = (!object).then_some(owner);
                call(item.clone(), of, On::Nothing, Target::Path(item), c)
            }
            (_, Some(Class::Model)) => {
                call(item, None, On::Model { changes }, Target::Method(name), c)
            }
            (_, Some(Class::Entity)) => {
                let kind = t.kind.as_deref().ok_or("its kind is not known")?;
                call(
                    item,
                    None,
                    On::Entity { kind, changes },
                    Target::Method(name),
                    c,
                )
            }
            (_, Some(class)) => {
                let rule = match class {
                    Class::Json => Rule::Json,
                    Class::Enum => Rule::Enum,
                    Class::Release => Rule::Release,
                    Class::Array => Rule::Array,
                    _ => return Err("a method of this class of value has no call".to_string()),
                };
                let of = match class {
                    // The shape of the array, under the type's name.
                    Class::Array => Shape {
                        name: Some(owner.to_string()),
                        ..t.fields
                            .first()
                            .and_then(|f| f.shape.clone())
                            .ok_or("the array has no field")?
                    },
                    class => shape(&crate::shape::class_name(class), Some(owner)),
                };
                let word = crate::names::snake(owner);
                let mut out = call(item, Some(owner), On::Nothing, Target::OfFirst(name), c);
                out.args.insert(0, argument(&word, value(of, rule, false)));
                for pass in &mut out.pass {
                    match pass {
                        Pass::One(at) => *at += 1,
                        Pass::Tuple { of, .. } => of.iter_mut().for_each(|at| *at += 1),
                    }
                }
                out
            }
            (_, None) => return Err("its type has no class".to_string()),
        };
        match c.shape.as_deref() {
            None => {}
            Some("uv_at") => {
                let material = out
                    .args
                    .iter_mut()
                    .find(|a| a.name == "material")
                    .ok_or("`uv_at` has no argument `material`")?;
                let held = std::mem::take(&mut material.value.shape);
                material.value = value(optional(held), Rule::Handle, true);
                out.args
                    .push(argument("point", value(numbers(3), Rule::Array, false)));
                let size = value(optional(numbers(2)), Rule::Array, true);
                out.args.push(argument("size", size));
                out.pass = (0..out.args.len()).map(Pass::One).collect();
                out.returns = Some(value(optional(numbers(2)), Rule::Array, true));
                out.target = Target::Shared("uv_at");
            }
            Some("effect_by_container") => {
                // The finding as the package has it: a JSON value.
                let held = Shape {
                    borrowed: true,
                    ..shape("json", None)
                };
                out.args[0].value = value(held, Rule::Json, false);
                out.pass.insert(0, Pass::One(0));
                out.target = Target::Shared("effect_by_container");
            }
            Some(other) => return Err(format!("the generator has no shape `{other}`")),
        }
        Ok(out)
    }

    /// The type of the crate, by its Rust name.
    pub fn type_of(&self, name: &str) -> Option<&'a TypeItem> {
        self.surface.types.get(name)
    }

    pub fn kind(&self, word: &str) -> Option<&Kind<'a>> {
        self.kinds.iter().find(|k| k.word == word)
    }

    /// The enumeration of a kind on the model, whose `json` says where the
    /// document has the kind's elements.
    pub fn enumeration(&self, kind: &Kind) -> Option<&Call<'a>> {
        self.calls.iter().find(|c| {
            c.callable
                .is_some_and(|f| f.role == Some(Role::Enumeration))
                && c.returns.as_ref().is_some_and(|v| {
                    v.shape.item.as_ref().and_then(|i| i.name.as_deref()) == Some(kind.id)
                })
        })
    }

    /// The call that reads a setter's value back, and the path in what it
    /// returns.
    pub fn getter<'s>(&'s self, setter: &'s Call) -> Option<(&'s Call<'a>, Vec<&'s str>)> {
        let mut path = setter.callable?.getter.as_deref()?.split('.');
        let item = path.next()?;
        let call = self.calls.iter().find(|c| c.item == item)?;
        Some((call, path.collect()))
    }
}

fn constant<'a>(owner: &'a str, name: &'a str, c: &'a Constant) -> Call<'a> {
    let item = format!("{owner}::{name}");
    Call {
        target: Target::Constant(item.clone()),
        item,
        of: Some(owner),
        on: On::Nothing,
        args: Vec::new(),
        pass: Vec::new(),
        returns: c.value.clone(),
        fallible: false,
        names: &c.names,
        doc: &c.doc,
        callable: None,
    }
}

fn call<'a>(
    item: String,
    of: Option<&'a str>,
    on: On<'a>,
    target: Target<'a>,
    c: &'a Callable,
) -> Call<'a> {
    let mut args = Vec::new();
    let mut pass = Vec::new();
    for a in &c.args {
        match a.value.crossing.rule {
            Rule::Tuple => {
                let absent = a.value.crossing.optional;
                let tuple = match absent {
                    true => a.value.shape.item.as_deref(),
                    false => Some(&a.value.shape),
                };
                let items = tuple.map(|t| t.items.as_slice()).unwrap_or_default();
                let mut of = Vec::new();
                for ((name, s), crossing) in
                    a.spread.iter().zip(items).zip(&a.value.crossing.members)
                {
                    let s = if absent {
                        optional(s.clone())
                    } else {
                        s.clone()
                    };
                    let crossing = Crossing {
                        optional: absent || crossing.optional,
                        ..crossing.clone()
                    };
                    of.push(args.len());
                    args.push(argument(name, Value { shape: s, crossing }));
                }
                pass.push(Pass::Tuple {
                    of,
                    optional: absent,
                });
            }
            _ => {
                pass.push(Pass::One(args.len()));
                args.push(a.clone());
            }
        }
    }
    Call {
        item,
        of,
        on,
        target,
        args,
        pass,
        returns: c.returns.clone(),
        fallible: c.fallible,
        names: &c.names,
        doc: &c.doc,
        callable: Some(c),
    }
}

/// The structured types reachable from an argument.
fn taken<'a>(api: &Api<'a>) -> BTreeSet<&'a str> {
    let mut held: BTreeMap<&str, &'a str> = BTreeMap::new();
    for name in api.surface.types.keys() {
        held.insert(name, name);
    }
    let mut out = BTreeSet::new();
    let mut queue: Vec<String> = Vec::new();
    let add = |s: &Shape, queue: &mut Vec<String>| {
        s.visit(&mut |s| queue.extend(s.name.clone()));
    };
    for a in api.calls.iter().flat_map(|c| &c.args) {
        add(&a.value.shape, &mut queue);
    }
    while let Some(name) = queue.pop() {
        let Some((&name, t)) = held.get(name.as_str()).zip(api.type_of(&name)) else {
            continue;
        };
        if !out.insert(name) {
            continue;
        }
        let of_variants = t.variants.iter().flat_map(|v| &v.fields);
        for f in t.fields.iter().chain(of_variants) {
            f.shape.iter().for_each(|s| add(s, &mut queue));
        }
        // The keys of an options object are arguments of its functions.
        if t.class == Some(Class::Options) {
            for a in t.methods.values().flat_map(|m| &m.args) {
                add(&a.value.shape, &mut queue);
            }
        }
    }
    out
}

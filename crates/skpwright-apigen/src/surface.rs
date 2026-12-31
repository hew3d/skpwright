//! The table: every item of the stable tier, with what the overlay adds.

use std::collections::{BTreeMap, BTreeSet};

use rustdoc_types::{Attribute, Crate, Id, Item, ItemEnum, StructKind, Type, VariantKind};
use serde::{Deserialize, Serialize};

use crate::names;
use crate::overlay::{Compare, Entry, Overlay, PerLanguage, D9};
use crate::shape::{
    crossing, type_arguments, Class, Crossing, Form, Named, Place, Rule, Shape, Types,
};
use crate::Finding;

/// The number of the table's format.
const FORMAT: u32 = 1;

#[derive(Debug, Serialize, Deserialize)]
pub struct Surface {
    pub format: u32,
    pub types: BTreeMap<String, TypeItem>,
    pub functions: BTreeMap<String, Callable>,
    pub constants: BTreeMap<String, Constant>,
}

#[derive(Debug, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct TypeItem {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub class: Option<Class>,
    pub doc: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub exclude: Option<String>,
    #[serde(skip_serializing_if = "PerLanguage::is_empty")]
    pub names: PerLanguage,
    /// The submodule that holds the type's functions in Python, where a
    /// module and the type's own name cannot be one.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub python_module: Option<String>,
    /// Of a handle or an entity: the kind, in snake case.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub kind: Option<String>,
    /// Of a handle: whether it names its container beside its number.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub in_container: Option<bool>,
    /// The derived and written traits the glue uses.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub traits: Vec<String>,
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub non_exhaustive: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub constructor: Option<String>,
    /// Public fields the documentation hides; the core crate converts them.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub hidden: Vec<String>,
    /// Of a struct: named fields, or the one unnamed field.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub fields: Vec<Field>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub variants: Vec<Variant>,
    #[serde(skip_serializing_if = "BTreeMap::is_empty")]
    pub methods: BTreeMap<String, Callable>,
    #[serde(skip_serializing_if = "BTreeMap::is_empty")]
    pub constants: BTreeMap<String, Constant>,
}

#[derive(Debug, Serialize, Deserialize)]
pub struct Field {
    /// A position for an unnamed field.
    pub name: String,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub doc: String,
    #[serde(rename = "type", default, skip_serializing_if = "Option::is_none")]
    pub shape: Option<Shape>,
}

#[derive(Debug, Serialize, Deserialize)]
pub struct Variant {
    pub name: String,
    /// The name in JSON and in the packages.
    pub json: String,
    pub doc: String,
    pub form: VariantForm,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub number: Option<u32>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub fields: Vec<Field>,
}

/// What a variant holds: nothing, unnamed fields or named ones.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum VariantForm {
    Plain,
    Tuple,
    Struct,
}

/// How a method takes `self`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Receiver {
    Ref,
    Mut,
    Value,
}

/// A value in a signature.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Value {
    #[serde(rename = "type")]
    pub shape: Shape,
    #[serde(flatten)]
    pub crossing: Crossing,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Argument {
    pub name: String,
    #[serde(default, skip_serializing_if = "PerLanguage::is_empty")]
    pub names: PerLanguage,
    /// Of a tuple: the names of its members, each an argument of its own.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub spread: Vec<String>,
    #[serde(flatten)]
    pub value: Value,
}

/// What a function is to a package.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Role {
    Function,
    /// An associated function that returns its type.
    Constructor,
    Associated,
    /// Takes a consumed options value and gives it back.
    Builder,
    /// A method on a value, which becomes the first argument.
    ValueMethod,
    /// A key of a view's object.
    Member,
    /// `Model::material(id)`: the entity object.
    Entity,
    /// `Model::material_mut(id)`: the same object.
    EntityMut,
    /// The entities of a kind.
    Enumeration,
    /// Reads, with no argument.
    Getter,
    /// Reads, with arguments.
    Reader,
    Setter,
    Changer,
}

#[derive(Debug, Serialize, Deserialize)]
pub struct Callable {
    pub doc: String,
    pub signature: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub exclude: Option<String>,
    #[serde(default, skip_serializing_if = "PerLanguage::is_empty")]
    pub exclude_in: PerLanguage,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub legacy: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub role: Option<Role>,
    /// The packages have a call for it. The others are part of a class, an
    /// object or another call.
    pub call: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub receiver: Option<Receiver>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub args: Vec<Argument>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub returns: Option<Value>,
    /// Returns `Result<_, Error>`.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub fallible: bool,
    #[serde(default, skip_serializing_if = "PerLanguage::is_empty")]
    pub names: PerLanguage,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub shape: Option<String>,
    /// Of a setter: what reads its value back.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub getter: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub json: Option<Json>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub coupled: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub d9: Option<D9>,
}

/// What a getter's value is checked against.
#[derive(Debug, Serialize, Deserialize)]
#[serde(untagged)]
pub enum Json {
    /// A path in the element's object, or in the document for `Model`.
    Key {
        key: String,
        compare: Compare,
    },
    None {
        none: String,
    },
}

#[derive(Debug, Serialize, Deserialize)]
pub struct Constant {
    pub doc: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub exclude: Option<String>,
    /// `None` for a type with no rule.
    #[serde(flatten, default, skip_serializing_if = "Option::is_none")]
    pub value: Option<Value>,
    /// The number of a free constant. An associated constant can depend on
    /// the target, so a package asks for it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub literal: Option<String>,
    #[serde(default, skip_serializing_if = "PerLanguage::is_empty")]
    pub names: PerLanguage,
}

struct Builder<'a> {
    types: Types<'a>,
    /// Each exported type and function by name.
    exported: BTreeMap<String, &'a Item>,
    overlay: Overlay,
    seen: BTreeSet<String>,
    findings: Vec<Finding>,
}

/// The table of `krate`, and what is wrong with it. An item with no rule is
/// in the table and in the findings.
pub fn build(krate: &Crate, overlay: Overlay) -> Result<(Surface, Vec<Finding>), String> {
    let mut b = Builder {
        types: Types {
            krate,
            named: BTreeMap::new(),
        },
        exported: BTreeMap::new(),
        overlay,
        seen: BTreeSet::new(),
        findings: Vec::new(),
    };
    b.findings.append(&mut b.overlay.findings);
    b.exports(krate.root)?;
    b.classify();
    let mut surface = Surface {
        format: FORMAT,
        types: BTreeMap::new(),
        functions: BTreeMap::new(),
        constants: BTreeMap::new(),
    };
    for (name, item) in b.exported.clone() {
        match &item.inner {
            ItemEnum::Struct(_) | ItemEnum::Enum(_) => {
                let t = b.type_item(&name, item);
                surface.types.insert(name, t);
            }
            ItemEnum::Function(_) => {
                let f = b.callable(&name, None, item);
                surface.functions.insert(name, f);
            }
            ItemEnum::Constant { type_, const_ } => {
                let literal = const_.value.clone().unwrap_or_default();
                let mut c = b.constant(&name, None, item, type_);
                c.literal = Some(literal.trim_end_matches("f64").to_string());
                surface.constants.insert(name, c);
            }
            other => {
                b.entry(&name);
                let text = format!("a {:?} has no rule", other.item_kind());
                b.findings.push(Finding::new(name, text));
            }
        }
    }
    b.pair_setters(&mut surface);
    b.constructible(&surface);
    for item in b.overlay.items.keys() {
        if !b.seen.contains(item) {
            let text = "the overlay has an entry for it, and the crate has no such item";
            b.findings.push(Finding::new(item, text));
        }
    }
    b.findings.extend(names::check(&surface, &b.overlay.legacy));
    Ok((surface, b.findings))
}

fn docs(item: &Item) -> String {
    names::first_paragraph(item.docs.as_deref().unwrap_or_default())
}

fn is_non_exhaustive(item: &Item) -> bool {
    item.attrs.contains(&Attribute::NonExhaustive)
}

impl<'a> Builder<'a> {
    fn find(&mut self, item: &str, text: impl Into<String>) {
        self.findings.push(Finding::new(item, text));
    }

    /// The overlay's entry for an item, noted as used.
    fn entry(&mut self, item: &str) -> Entry {
        self.seen.insert(item.to_string());
        self.overlay
            .items
            .get_mut(item)
            .map(std::mem::take)
            .unwrap_or_default()
    }

    fn item(&self, id: Id) -> Option<&'a Item> {
        self.types.krate.index.get(&id)
    }

    /// Collects what the crate root exports.
    fn exports(&mut self, module: Id) -> Result<(), String> {
        let Some(ItemEnum::Module(m)) = self.item(module).map(|i| &i.inner) else {
            return Err("the crate has no root module".to_string());
        };
        for &id in &m.items {
            let Some(item) = self.item(id) else { continue };
            let (name, target) = match &item.inner {
                ItemEnum::Use(u) if u.is_glob => {
                    self.find(&u.source, "a glob export has no rule");
                    continue;
                }
                ItemEnum::Use(u) => (u.name.clone(), u.id.and_then(|id| self.item(id))),
                _ => (item.name.clone().unwrap_or_default(), Some(item)),
            };
            match target {
                Some(target) => {
                    self.exported.insert(name, target);
                }
                None => self.find(&name, "an item of another crate has no rule"),
            }
        }
        Ok(())
    }

    /// Gives every type its class: the overlay's, or the one its form says.
    fn classify(&mut self) {
        let handles: BTreeSet<String> = self
            .exported
            .iter()
            .filter(|(name, item)| is_handle(name, item))
            .map(|(name, _)| name.clone())
            .collect();
        let mut arrays = Vec::new();
        for (name, item) in self.exported.clone() {
            let auto = match &item.inner {
                ItemEnum::Enum(e) => {
                    let plain = e.variants.iter().all(|v| {
                        matches!(self.item(*v).map(|i| &i.inner),
                            Some(ItemEnum::Variant(v)) if v.kind == VariantKind::Plain)
                    });
                    Some(if plain { Class::Enum } else { Class::Json })
                }
                ItemEnum::Struct(_) if handles.contains(&name) => Some(Class::Handle),
                ItemEnum::Struct(_)
                    if view_kind(&name).is_some_and(|k| handles.contains(&format!("{k}Id"))) =>
                {
                    Some(Class::Entity)
                }
                ItemEnum::Struct(s) => has_public_fields(&s.kind).then_some(Class::Json),
                _ => continue,
            };
            let class = self.overlay.items.get(&name).and_then(|e| e.class).or(auto);
            if class == Some(Class::Array) {
                arrays.push(item.id);
            }
            let named = Named {
                name,
                class,
                array: None,
            };
            self.types.named.insert(item.id.0, named);
        }
        for id in arrays {
            let array = match self.item(id).map(|i| &i.inner) {
                Some(ItemEnum::Struct(s)) => match &s.kind {
                    StructKind::Tuple(f) => match f.as_slice() {
                        [Some(f)] => match self.item(*f).map(|i| &i.inner) {
                            Some(ItemEnum::StructField(t)) => self.types.shape(t).ok(),
                            _ => None,
                        },
                        _ => None,
                    },
                    _ => None,
                },
                _ => None,
            };
            if let Some(named) = self.types.named.get_mut(&id.0) {
                named.array = array.filter(|a| a.class == "array");
                if named.array.is_none() {
                    named.class = None;
                }
            }
        }
    }

    fn type_item(&mut self, name: &str, item: &'a Item) -> TypeItem {
        let class = self.types.named.get(&item.id.0).and_then(|n| n.class);
        let entry = self.entry(name);
        let excluded = entry.exclude.is_some();
        if class.is_none() && !excluded {
            self.find(
                name,
                "the type has no rule: its state is private and the overlay gives it no class",
            );
        }
        let kind = match class {
            Some(Class::Handle) => name.strip_suffix("Id"),
            Some(Class::Entity) => view_kind(name),
            _ => None,
        };
        let mut t = TypeItem {
            class,
            doc: docs(item),
            kind: kind.map(names::snake),
            non_exhaustive: is_non_exhaustive(item),
            hidden: entry.hidden,
            ..TypeItem::default()
        };
        let (impls, stripped) = match &item.inner {
            ItemEnum::Struct(s) => {
                let (fields, stripped) = match &s.kind {
                    StructKind::Unit => (Vec::new(), false),
                    StructKind::Tuple(f) => (
                        f.iter().flatten().copied().collect(),
                        f.iter().any(Option::is_none),
                    ),
                    StructKind::Plain {
                        fields,
                        has_stripped_fields,
                    } => (fields.clone(), *has_stripped_fields),
                };
                if class == Some(Class::Handle) {
                    // A handle of a kind that lives in a container has two
                    // named private fields; the others wrap one number.
                    t.in_container = Some(matches!(s.kind, StructKind::Plain { .. }));
                }
                t.fields = self.fields(name, &fields, excluded, class == Some(Class::Loaded));
                (&s.impls, stripped)
            }
            ItemEnum::Enum(e) => {
                t.variants = self.variants(name, &e.variants, excluded, &entry.numbers);
                (&e.impls, e.has_stripped_variants)
            }
            _ => return t,
        };
        if class == Some(Class::Json) && !excluded && stripped == t.hidden.is_empty() {
            self.find(
                name,
                if stripped {
                    "the type has fields that are not public, and the overlay does not name them in `hidden`"
                } else {
                    "the overlay names `hidden` fields, and the type has none"
                },
            );
        }
        if class == Some(Class::Enum) && !excluded && entry.numbers.is_empty() {
            self.find(name, "the overlay gives its variants no `numbers` in C");
        }
        if class != Some(Class::Enum) && !entry.numbers.is_empty() {
            self.find(
                name,
                "the overlay gives `numbers`, and the type is no plain enum",
            );
        }

        let mut members: Vec<&'a Item> = Vec::new();
        for id in impls {
            let Some(ItemEnum::Impl(i)) = self.item(*id).map(|i| &i.inner) else {
                continue;
            };
            match &i.trait_ {
                None => members.extend(i.items.iter().filter_map(|id| self.item(*id))),
                Some(path) if !i.is_synthetic && i.blanket_impl.is_none() => {
                    let name = path.path.rsplit("::").next().unwrap_or_default();
                    if ["Clone", "Copy", "Default", "Display", "FromStr"].contains(&name) {
                        t.traits.push(name.to_string());
                    }
                }
                Some(_) => {}
            }
        }
        t.traits.sort();
        let owner = Owner {
            name,
            class,
            excluded,
            constructor: entry.constructor.as_deref(),
        };
        for m in members {
            let member = m.name.clone().unwrap_or_default();
            let path = format!("{name}::{member}");
            match &m.inner {
                ItemEnum::Function(_) => {
                    let f = self.callable(&path, Some(&owner), m);
                    t.methods.insert(member, f);
                }
                ItemEnum::AssocConst { type_, .. } => {
                    let c = self.constant(&path, Some(&owner), m, type_);
                    t.constants.insert(member, c);
                }
                other => {
                    self.entry(&path);
                    self.find(&path, format!("a {:?} has no rule", other.item_kind()));
                }
            }
        }
        if let Some(c) = &entry.constructor {
            let usable = t.methods.get(c).is_some_and(|m| {
                m.role == Some(Role::Constructor)
                    && !m.fallible
                    && (m.args.is_empty() || class == Some(Class::Options))
            });
            if !usable {
                self.find(
                    name,
                    format!("the overlay names the constructor `{c}`, and the type has no such associated function that takes nothing and returns it"),
                );
            }
        }
        t.constructor = entry.constructor;
        t.exclude = entry.exclude;
        if !excluded {
            t.names = entry.names.or(names::type_names(name, class));
            let functions = t.methods.values().any(|m| m.call)
                || t.constants.values().any(|c| c.exclude.is_none());
            if functions && !matches!(class, Some(Class::Model | Class::Entity)) {
                t.python_module = Some(names::snake(name));
            }
        }
        t
    }

    /// The fields of `owner`, one of which may be a model in what a load
    /// gives.
    fn fields(&mut self, owner: &str, ids: &[Id], excluded: bool, loaded: bool) -> Vec<Field> {
        let mut out = Vec::new();
        for id in ids {
            let Some(item) = self.item(*id) else { continue };
            let ItemEnum::StructField(ty) = &item.inner else {
                continue;
            };
            let name = item.name.clone().unwrap_or_default();
            let shape = match self.types.shape(ty) {
                Ok(shape) if excluded || loaded || !NOT_IN_A_VALUE.iter().any(|c| shape.has(c)) => {
                    Some(shape)
                }
                Ok(_) => {
                    self.find(owner, format!("its field `{name}` is no value"));
                    None
                }
                Err(_) if excluded => None,
                Err(text) => {
                    self.find(owner, format!("its field `{name}`: {text}"));
                    None
                }
            };
            out.push(Field {
                name,
                doc: docs(item),
                shape,
            });
        }
        out
    }

    fn variants(
        &mut self,
        owner: &str,
        ids: &[Id],
        excluded: bool,
        numbers: &BTreeMap<String, u32>,
    ) -> Vec<Variant> {
        let mut out = Vec::new();
        for id in ids {
            let Some(item) = self.item(*id) else { continue };
            let ItemEnum::Variant(v) = &item.inner else {
                continue;
            };
            let name = item.name.clone().unwrap_or_default();
            let (form, fields) = match &v.kind {
                VariantKind::Plain => (VariantForm::Plain, Vec::new()),
                VariantKind::Tuple(f) => {
                    (VariantForm::Tuple, f.iter().flatten().copied().collect())
                }
                VariantKind::Struct { fields, .. } => (VariantForm::Struct, fields.clone()),
            };
            let fields = self.fields(&format!("{owner}::{name}"), &fields, excluded, false);
            let number = numbers.get(&name).copied();
            if number.is_none() && !numbers.is_empty() {
                self.find(owner, format!("the overlay gives `{name}` no number"));
            }
            out.push(Variant {
                json: names::snake(&name),
                doc: docs(item),
                form,
                number,
                fields,
                name,
            });
        }
        for name in numbers.keys() {
            if !out.iter().any(|v| v.name == *name) {
                self.find(
                    owner,
                    format!("the overlay numbers `{name}`, which is no variant"),
                );
            }
        }
        if numbers.values().collect::<BTreeSet<_>>().len() != numbers.len() {
            self.find(owner, "the overlay gives two variants one number");
        }
        out
    }

    fn constant(&mut self, path: &str, owner: Option<&Owner>, item: &Item, ty: &Type) -> Constant {
        let entry = self.entry(path);
        let excluded = entry.exclude.is_some() || owner.is_some_and(|o| o.excluded);
        let value = match self.value(ty, owner, Place::Return) {
            Ok(value) => Some(value),
            Err(_) if excluded => None,
            Err(text) => {
                self.find(path, format!("no rule: {text}"));
                None
            }
        };
        let auto = names::constant_names(path, owner.map(|o| o.name));
        Constant {
            doc: docs(item),
            value,
            literal: None,
            names: if excluded {
                PerLanguage::default()
            } else {
                entry.names.or(auto)
            },
            exclude: entry.exclude,
        }
    }

    fn value(&self, ty: &Type, owner: Option<&Owner>, place: Place) -> Result<Value, String> {
        let shape = self.types.shape(&own_type(ty, owner, &self.exported))?;
        let crossing = crossing(&shape, place)?;
        Ok(Value { shape, crossing })
    }

    fn callable(&mut self, path: &str, owner: Option<&Owner>, item: &'a Item) -> Callable {
        let entry = self.entry(path);
        let excluded = entry.exclude.is_some() || owner.is_some_and(|o| o.excluded);
        let ItemEnum::Function(f) = &item.inner else {
            unreachable!("a callable is a function");
        };
        let mut problems = Vec::new();
        let header = &f.header;
        let generics = f.generics.params.iter().any(|p| {
            // `impl Trait` in argument position is a synthetic parameter.
            !matches!(
                p.kind,
                rustdoc_types::GenericParamDefKind::Lifetime { .. }
                    | rustdoc_types::GenericParamDefKind::Type {
                        is_synthetic: true,
                        ..
                    }
            )
        });
        if header.is_unsafe || header.is_async || f.sig.is_c_variadic || generics {
            problems.push("a generic, `unsafe` or `async` function has no rule".to_string());
        }

        let mut receiver = None;
        let mut args = Vec::new();
        let mut spelled = Vec::new();
        for (name, ty) in &f.sig.inputs {
            if name == "self" {
                receiver = match ty {
                    Type::BorrowedRef { is_mutable, .. } => {
                        spelled.push(if *is_mutable { "&mut self" } else { "&self" }.to_string());
                        Some(if *is_mutable {
                            Receiver::Mut
                        } else {
                            Receiver::Ref
                        })
                    }
                    Type::Generic(_) => {
                        spelled.push("self".to_string());
                        Some(Receiver::Value)
                    }
                    _ => {
                        problems.push("its receiver has no rule".to_string());
                        None
                    }
                };
                continue;
            }
            spelled.push(format!("{name}: {}", self.types.rust(ty)));
            match self.value(ty, owner, Place::Argument) {
                Ok(value) => {
                    let spread = entry.spread.get(name).cloned().unwrap_or_default();
                    if spread.len() != value.crossing.members.len() {
                        self.find(
                            path,
                            format!("its argument `{name}` is a tuple of {}, and the overlay's `spread` names {} members", value.crossing.members.len(), spread.len()),
                        );
                    }
                    args.push(Argument {
                        name: name.clone(),
                        names: entry.arg_names.get(name).cloned().unwrap_or_default(),
                        spread,
                        value,
                    });
                }
                Err(text) => problems.push(format!("its argument `{name}`: {text}")),
            }
        }
        for name in entry.arg_names.keys().chain(entry.spread.keys()) {
            if !f.sig.inputs.iter().any(|(n, _)| n == name) {
                self.find(
                    path,
                    format!("the overlay names its argument `{name}`, and it has none"),
                );
            }
        }

        let (output, fallible) = match &f.sig.output {
            Some(ty) => self.result(ty),
            None => (None, false),
        };
        let returns = match output {
            Some(ty) => match self.value(ty, owner, Place::Return) {
                Ok(value) => Some(value),
                Err(text) => {
                    problems.push(format!("its return value: {text}"));
                    None
                }
            },
            None => None,
        };
        let mut signature = format!(
            "fn {}({})",
            item.name.as_deref().unwrap_or_default(),
            spelled.join(", ")
        );
        if let Some(ty) = &f.sig.output {
            signature.push_str(" -> ");
            signature.push_str(&self.types.rust(ty));
        }

        let mut c = Callable {
            doc: docs(item),
            signature,
            exclude: entry.exclude,
            exclude_in: entry.exclude_in,
            legacy: entry.legacy,
            role: None,
            call: false,
            receiver,
            args,
            returns,
            fallible,
            names: PerLanguage::default(),
            shape: entry.shape,
            getter: entry.getter,
            json: None,
            coupled: entry.coupled,
            d9: entry.d9,
        };
        let name = item.name.as_deref().unwrap_or_default();
        if owner.is_some_and(|o| o.class == Some(Class::Error)) {
            // The packages have their own error types.
            problems.clear();
        }
        if !excluded {
            for text in problems.iter() {
                self.find(path, format!("no rule: {text}"));
            }
            if problems.is_empty() {
                c.role = role(name, owner, &c);
                if c.role.is_none() {
                    self.find(path, "no rule: a method of this form on this type");
                }
            }
        }
        let Some(role) = c.role else { return c };

        let in_class = owner.is_some_and(|o| {
            matches!(
                o.class,
                Some(Class::View | Class::Walk | Class::UvMap | Class::Error | Class::Loaded)
            )
        });
        let builds =
            owner.is_some_and(|o| o.class == Some(Class::Options) && o.constructor == Some(name));
        c.call = c.legacy.is_none()
            && !in_class
            && !builds
            && !matches!(role, Role::Builder | Role::EntityMut | Role::Member);
        if c.call {
            c.names = entry.names.or(names::callable_names(
                name,
                owner.map(|o| (o.name, o.class)),
            ));
            if role == Role::Entity {
                // C has handles and no entity objects.
                c.names.c = None;
            }
            for (excluded, name) in [
                (&c.exclude_in.c, &mut c.names.c),
                (&c.exclude_in.js, &mut c.names.js),
                (&c.exclude_in.python, &mut c.names.python),
            ] {
                if excluded.is_some() {
                    *name = None;
                }
            }
            if c.exclude_in.js.is_none()
                && c.args.iter().any(|a| a.value.crossing.rule == Rule::Path)
            {
                self.find(path, "it takes a path, which JavaScript has not, and the overlay does not say so in `exclude_in`");
            }
        } else if !entry.names.is_empty() {
            self.find(
                path,
                "the overlay names it, and no package has a call for it",
            );
        }

        let entity = owner.is_some_and(|o| o.class == Some(Class::Entity));
        let reads = matches!(role, Role::Getter | Role::Enumeration);
        c.json = match (entry.json, entry.json_none) {
            (Some(_), Some(_)) => {
                self.find(path, "the overlay gives both `json` and `json_none`");
                None
            }
            (None, Some(none)) => Some(Json::None { none }),
            (key, None) if key.is_some() || (reads && c.legacy.is_none()) => {
                let compare = entry.json_compare.unwrap_or_else(|| match &c.returns {
                    _ if role == Role::Enumeration => Compare::Ids,
                    Some(v) if v.shape.has("handle") || v.shape.has("id_text") => Compare::Ref,
                    _ => Compare::Equal,
                });
                let key = key.unwrap_or_else(|| {
                    if entity || role == Role::Enumeration {
                        name.to_string()
                    } else {
                        format!("model.{name}")
                    }
                });
                Some(Json::Key { key, compare })
            }
            _ => None,
        };
        let reads = reads || role == Role::Reader;
        if !reads && c.json.is_some() {
            self.find(path, "the overlay gives a JSON key, and it reads nothing");
        }
        if entry.json_compare.is_some() && !matches!(c.json, Some(Json::Key { .. })) {
            self.find(path, "the overlay gives `json_compare` and no key");
        }
        if c.d9.is_some() && c.coupled.is_none() {
            self.find(path, "the overlay gives `d9`, and it is not `coupled`");
        }
        if role != Role::Setter && (c.coupled.is_some() || c.getter.is_some()) {
            self.find(
                path,
                "the overlay gives `coupled` or `getter`, and it is no setter",
            );
        }
        c
    }

    /// The value of a `Result` with the crate's error, and whether it is one.
    fn result<'t>(&self, ty: &'t Type) -> (Option<&'t Type>, bool) {
        if let Type::ResolvedPath(path) = ty {
            let args = type_arguments(path);
            if let ("core::result::Result", [value, error]) =
                (self.types.full_path(path.id).as_str(), args.as_slice())
            {
                let ours = matches!(error, Type::ResolvedPath(e)
                    if self.types.named.get(&e.id.0).is_some_and(|n| n.class == Some(Class::Error)));
                if ours {
                    let unit = matches!(value, Type::Tuple(t) if t.is_empty());
                    return ((!unit).then_some(*value), true);
                }
            }
        }
        (Some(ty), false)
    }

    /// Gives each setter the getter that reads its value back.
    fn pair_setters(&mut self, surface: &mut Surface) {
        let mut readers = BTreeSet::new();
        for (name, t) in &surface.types {
            for (method, c) in &t.methods {
                if c.receiver.is_some_and(|r| r != Receiver::Mut) {
                    readers.insert(format!("{name}::{method}"));
                }
            }
        }
        for (name, t) in &mut surface.types {
            let of = match name.strip_suffix("Mut") {
                Some(kind) => format!("{kind}Ref"),
                None => name.clone(),
            };
            for (method, c) in &mut t.methods {
                if c.role != Some(Role::Setter) {
                    continue;
                }
                let path = format!("{name}::{method}");
                let stem = method.strip_prefix("set_").unwrap_or(method);
                let getter = c.getter.get_or_insert_with(|| format!("{of}::{stem}"));
                if !readers.contains(getter.split('.').next().unwrap_or_default()) {
                    let text = format!("nothing reads its value back: there is no `{getter}`, and the overlay's `getter` names no other");
                    self.findings.push(Finding::new(path, text));
                    c.getter = None;
                }
            }
        }
    }

    /// Checks that glue outside the crate can build every argument.
    fn constructible(&mut self, surface: &Surface) {
        let mut wanted: BTreeMap<String, String> = BTreeMap::new();
        let mut queue: Vec<(String, String)> = Vec::new();
        let methods = surface.types.iter().filter(|(_, t)| t.exclude.is_none());
        let methods =
            methods.flat_map(|(n, t)| t.methods.iter().map(move |(m, c)| (format!("{n}::{m}"), c)));
        let functions = surface.functions.iter().map(|(n, c)| (n.clone(), c));
        for (path, c) in methods.chain(functions) {
            if c.exclude.is_some() {
                continue;
            }
            // The value a method is called on is an argument too, unless the
            // overlay says how the call does without it.
            if let (Some(Role::ValueMethod), None, Some((owner, _))) =
                (c.role, &c.shape, path.split_once("::"))
            {
                queue.push((owner.to_string(), path.clone()));
            }
            for a in &c.args {
                named_in(&a.value.shape, &mut |n| {
                    queue.push((n.to_string(), path.clone()))
                });
            }
        }
        while let Some((name, by)) = queue.pop() {
            if wanted.contains_key(&name) {
                continue;
            }
            if let Some(t) = surface.types.get(&name) {
                let fields = t
                    .fields
                    .iter()
                    .chain(t.variants.iter().flat_map(|v| &v.fields));
                for shape in fields.filter_map(|f| f.shape.as_ref()) {
                    named_in(shape, &mut |n| queue.push((n.to_string(), by.clone())));
                }
            }
            wanted.insert(name, by);
        }
        for (name, by) in wanted {
            let Some(t) = surface.types.get(&name) else {
                continue;
            };
            let built = t.traits.iter().any(|t| t == "Default") || t.constructor.is_some();
            let closed = t.non_exhaustive && t.variants.is_empty();
            if !built && (closed || t.class == Some(Class::Options)) {
                let text = format!("`{by}` takes it, and it has neither `Default` nor a `constructor` in the overlay");
                self.find(&name, text);
            }
        }
    }
}

/// The type a member belongs to.
struct Owner<'a> {
    name: &'a str,
    class: Option<Class>,
    excluded: bool,
    constructor: Option<&'a str>,
}

/// Classes that never stand in a field.
const NOT_IN_A_VALUE: [&str; 7] = [
    "model", "entity", "walk", "uv_map", "error", "path", "loaded",
];

fn is_handle(name: &str, item: &Item) -> bool {
    let ItemEnum::Struct(s) = &item.inner else {
        return false;
    };
    name.ends_with("Id") && !has_public_fields(&s.kind)
}

/// Whether the struct shows a field. One with none has private state.
fn has_public_fields(kind: &StructKind) -> bool {
    match kind {
        StructKind::Unit => false,
        StructKind::Tuple(f) => f.iter().any(Option::is_some),
        StructKind::Plain { fields, .. } => !fields.is_empty(),
    }
}

/// The kind an entity's view is named after.
fn view_kind(name: &str) -> Option<&str> {
    name.strip_suffix("Ref")
        .or_else(|| name.strip_suffix("Mut"))
}

/// Calls `f` with each type of the crate named in a shape.
fn named_in(shape: &Shape, f: &mut impl FnMut(&str)) {
    shape.visit(&mut |s| {
        let primitive = matches!(s.class.as_str(), "number" | "int64");
        if let Some(name) = s.name.as_deref().filter(|_| !primitive) {
            f(name);
        }
    });
}

/// `ty` with `Self` replaced by the owner's type.
fn own_type(ty: &Type, owner: Option<&Owner>, exported: &BTreeMap<String, &Item>) -> Type {
    match (ty, owner) {
        (Type::Generic(g), Some(owner)) if g == "Self" => match exported.get(owner.name) {
            Some(item) => Type::ResolvedPath(rustdoc_types::Path {
                path: owner.name.to_string(),
                id: item.id,
                args: None,
            }),
            None => ty.clone(),
        },
        _ => ty.clone(),
    }
}

fn role(name: &str, owner: Option<&Owner>, c: &Callable) -> Option<Role> {
    let Some(owner) = owner else {
        return Some(Role::Function);
    };
    let class = owner.class?;
    let returned = c.returns.as_ref().map(|v| &v.shape);
    let returns_own = returned.is_some_and(|s| s.name.as_deref() == Some(owner.name));
    let object = matches!(class, Class::Model | Class::Entity);
    Some(match (c.receiver, class) {
        (None, _) if returns_own => Role::Constructor,
        (None, _) => Role::Associated,
        (Some(Receiver::Value), Class::Options) if returns_own => Role::Builder,
        (Some(Receiver::Mut), _) if object => match returned.map(|s| s.class.as_str()) {
            Some("option") if returned.is_some_and(|s| s.has("entity")) => Role::EntityMut,
            _ if name.starts_with("set_") => Role::Setter,
            _ => Role::Changer,
        },
        (Some(Receiver::Mut), _) => return None,
        (Some(_), Class::Model | Class::Entity) => {
            let entity = returned.is_some_and(|s| s.has("entity"));
            let handles = returned.is_some_and(|s| {
                s.form == Some(Form::Iterator)
                    && s.item.as_ref().is_some_and(|i| i.class == "handle")
            });
            if entity {
                Role::Entity
            } else if handles && class == Class::Model {
                Role::Enumeration
            } else if c.args.is_empty() {
                Role::Getter
            } else {
                Role::Reader
            }
        }
        (Some(_), Class::View | Class::Walk | Class::UvMap | Class::Error | Class::Loaded) => {
            Role::Member
        }
        (Some(_), _) => Role::ValueMethod,
    })
}

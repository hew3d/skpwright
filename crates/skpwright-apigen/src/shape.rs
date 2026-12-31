//! The shape of a type in a signature or a field, and the rule by which a
//! value of it crosses into a package.
//!
//! Both are closed lists. A type that is not listed here has no rule, and
//! the item that uses it is reported.

use std::collections::BTreeMap;

use rustdoc_types::{
    AssocItemConstraintKind, Crate, GenericArg, GenericArgs, GenericBound, Id, Path, Term, Type,
};
use serde::{Deserialize, Serialize};

/// What a type of the crate is to a package.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Class {
    /// The model itself.
    Model,
    /// A read or an edit view of an entity: one class per kind.
    Entity,
    /// A view with no handle: its getters as one object.
    View,
    /// The id of an entity.
    Handle,
    /// An enum whose text form names an entity or a place.
    IdText,
    /// An enum with no payload: the variant's name.
    Enum,
    /// A release: its name.
    Release,
    /// A struct of public fields or an enum with a payload: a JSON value.
    Json,
    /// A JSON value the core crate converts, since its state is private.
    Opaque,
    /// A struct of one fixed array of numbers.
    Array,
    /// Options made by a constructor and builders: a JSON value.
    Options,
    /// The result of a write: bytes and notes.
    Written,
    /// The result of `Model::from_json`: the model, the notes and the labels.
    Loaded,
    /// The iterator of `Model::walk`: `{visits, truncated}`.
    Walk,
    /// The map behind `uv_at`; no package has it.
    UvMap,
    /// The library's error.
    Error,
}

/// The Rust form of a list (`vec`, `slice`, `iterator`), of bytes (`vec`,
/// `slice`) or of a string (`str`, `string`, `into`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Form {
    Vec,
    Slice,
    Iterator,
    Str,
    String,
    Into,
}

/// A type, taken apart.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Shape {
    /// `number`, `bool`, `int64`, `string`, `bytes`, `path`, `option`, `list`,
    /// `array`, `tuple`, `predicate`, or the class of a type of the crate.
    pub class: String,
    /// The primitive, or the type of the crate.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub name: Option<String>,
    /// Borrowed.
    #[serde(rename = "ref", skip_serializing_if = "std::ops::Not::not")]
    pub borrowed: bool,
    /// Of a list, of bytes or of a string.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub form: Option<Form>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub len: Option<usize>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub item: Option<Box<Shape>>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub items: Vec<Shape>,
}

impl Shape {
    fn of(class: &str) -> Shape {
        Shape {
            class: class.to_string(),
            ..Shape::default()
        }
    }

    fn holding(class: &str, item: Shape) -> Shape {
        Shape {
            item: Some(Box::new(item)),
            ..Shape::of(class)
        }
    }

    fn formed(self, form: Form) -> Shape {
        Shape {
            form: Some(form),
            ..self
        }
    }

    /// Whether this is a number, or an array of nothing but numbers.
    fn is_numbers(&self) -> bool {
        match self.class.as_str() {
            "number" => true,
            "array" => self.item.as_deref().is_some_and(Shape::is_numbers),
            _ => false,
        }
    }

    /// Every shape in this one, itself included.
    pub fn visit(&self, f: &mut impl FnMut(&Shape)) {
        f(self);
        for item in self.item.iter().map(|b| &**b).chain(&self.items) {
            item.visit(f);
        }
    }

    pub fn has(&self, class: &str) -> bool {
        let mut found = false;
        self.visit(&mut |s| found |= s.class == class);
        found
    }
}

/// A named type of the crate.
#[derive(Debug, Clone)]
pub struct Named {
    pub name: String,
    pub class: Option<Class>,
    /// The array of a type of class `Array`.
    pub array: Option<Shape>,
}

/// What a type is read against.
pub struct Types<'a> {
    pub krate: &'a Crate,
    pub named: BTreeMap<u32, Named>,
}

impl Types<'_> {
    /// The shape of `ty`, or what in it has no rule.
    pub fn shape(&self, ty: &Type) -> Result<Shape, String> {
        let none = || Err(format!("`{}` has no rule", self.rust(ty)));
        match ty {
            Type::Primitive(p) => match p.as_str() {
                "bool" => Ok(Shape::of("bool")),
                "u64" | "i64" => Ok(Shape {
                    name: Some(p.clone()),
                    ..Shape::of("int64")
                }),
                "u8" | "u16" | "u32" | "usize" | "i8" | "i16" | "i32" | "f32" | "f64" => {
                    Ok(Shape {
                        name: Some(p.clone()),
                        ..Shape::of("number")
                    })
                }
                _ => none(),
            },
            Type::BorrowedRef {
                is_mutable: false,
                type_,
                ..
            } => match &**type_ {
                Type::Primitive(p) if p == "str" => Ok(Shape {
                    borrowed: true,
                    ..Shape::of("string").formed(Form::Str)
                }),
                Type::Slice(item) => Ok(Shape {
                    borrowed: true,
                    ..list(self.shape(item)?, Form::Slice)
                }),
                // A reference to a reference says nothing a package needs.
                Type::BorrowedRef { .. } => none(),
                inner => Ok(Shape {
                    borrowed: true,
                    ..self.shape(inner)?
                }),
            },
            Type::Array { type_, len } => {
                let Ok(len) = len.parse() else { return none() };
                Ok(Shape {
                    len: Some(len),
                    ..Shape::holding("array", self.shape(type_)?)
                })
            }
            Type::Tuple(items) if !items.is_empty() => Ok(Shape {
                items: items
                    .iter()
                    .map(|t| self.shape(t))
                    .collect::<Result<_, _>>()?,
                ..Shape::of("tuple")
            }),
            Type::ResolvedPath(path) => self.path(path, ty),
            Type::ImplTrait(bounds) => self.implementor(bounds, ty),
            _ => none(),
        }
    }

    fn path(&self, path: &Path, ty: &Type) -> Result<Shape, String> {
        if let Some(named) = self.named.get(&path.id.0) {
            let Some(class) = named.class else {
                return Err(format!("`{}` has no class", named.name));
            };
            if let (Class::Array, Some(array)) = (class, &named.array) {
                return Ok(Shape {
                    name: Some(named.name.clone()),
                    ..array.clone()
                });
            }
            return Ok(Shape {
                name: Some(named.name.clone()),
                ..Shape::of(&class_name(class))
            });
        }
        let arguments = type_arguments(path);
        match (self.full_path(path.id).as_str(), arguments.as_slice()) {
            ("alloc::string::String", []) => Ok(Shape::of("string").formed(Form::String)),
            ("alloc::vec::Vec", [item]) => Ok(list(self.shape(item)?, Form::Vec)),
            ("core::option::Option", [item]) => Ok(Shape::holding("option", self.shape(item)?)),
            _ => Err(format!("`{}` has no rule", self.rust(ty))),
        }
    }

    /// `impl Into<String>`, `impl AsRef<Path>`, `impl Iterator<Item = T>` and
    /// `impl FnMut(Id) -> bool`.
    fn implementor(&self, bounds: &[GenericBound], ty: &Type) -> Result<Shape, String> {
        let none = || Err(format!("`{}` has no rule", self.rust(ty)));
        let mut traits = bounds.iter().filter_map(|b| match b {
            GenericBound::TraitBound { trait_, .. } => Some(trait_),
            _ => None,
        });
        // The first bound says what the value is; `ExactSizeIterator` and the
        // like add nothing to it.
        let Some(bound) = traits.next() else {
            return none();
        };
        match (self.full_path(bound.id).as_str(), bound.args.as_deref()) {
            ("core::convert::Into", _) => match type_arguments(bound).as_slice() {
                [t] if self.rust(t) == "String" => Ok(Shape::of("string").formed(Form::Into)),
                _ => none(),
            },
            ("core::convert::AsRef", _) => match type_arguments(bound).as_slice() {
                [t] if self.rust(t) == "Path" => Ok(Shape::of("path")),
                _ => none(),
            },
            (
                "core::iter::traits::iterator::Iterator"
                | "core::iter::traits::exact_size::ExactSizeIterator"
                | "core::iter::traits::double_ended::DoubleEndedIterator",
                Some(GenericArgs::AngleBracketed { constraints, .. }),
            ) => match constraints.as_slice() {
                [item] => match &item.binding {
                    AssocItemConstraintKind::Equality(Term::Type(t)) => {
                        Ok(list(self.shape(t)?, Form::Iterator))
                    }
                    _ => none(),
                },
                _ => none(),
            },
            (
                "core::ops::function::FnMut",
                Some(GenericArgs::Parenthesized {
                    inputs,
                    output: Some(Type::Primitive(output)),
                }),
            ) if output == "bool" => match inputs.as_slice() {
                [t] => Ok(Shape::holding("predicate", self.shape(t)?)),
                _ => none(),
            },
            _ => none(),
        }
    }

    pub fn full_path(&self, id: Id) -> String {
        self.krate
            .paths
            .get(&id)
            .map(|s| s.path.join("::"))
            .unwrap_or_default()
    }

    /// The type as Rust spells it.
    pub fn rust(&self, ty: &Type) -> String {
        match ty {
            Type::Primitive(p) | Type::Generic(p) => p.clone(),
            Type::ResolvedPath(p) => self.rust_path(p),
            Type::BorrowedRef {
                is_mutable, type_, ..
            } => format!(
                "&{}{}",
                if *is_mutable { "mut " } else { "" },
                self.rust(type_)
            ),
            Type::RawPointer { is_mutable, type_ } => format!(
                "*{} {}",
                if *is_mutable { "mut" } else { "const" },
                self.rust(type_)
            ),
            Type::Slice(t) => format!("[{}]", self.rust(t)),
            Type::Array { type_, len } => format!("[{}; {len}]", self.rust(type_)),
            Type::Tuple(items) => format!("({})", self.rust_list(items)),
            Type::ImplTrait(bounds) => {
                let bounds: Vec<_> = bounds
                    .iter()
                    .filter_map(|b| match b {
                        GenericBound::TraitBound { trait_, .. } => Some(self.rust_path(trait_)),
                        _ => None,
                    })
                    .collect();
                format!("impl {}", bounds.join(" + "))
            }
            Type::DynTrait(d) => {
                let traits: Vec<_> = d.traits.iter().map(|t| self.rust_path(&t.trait_)).collect();
                format!("dyn {}", traits.join(" + "))
            }
            Type::FunctionPointer(_) => "fn(..)".to_string(),
            Type::QualifiedPath {
                name, self_type, ..
            } => format!("{}::{name}", self.rust(self_type)),
            Type::Pat { type_, .. } => self.rust(type_),
            Type::Infer => "_".to_string(),
        }
    }

    fn rust_list(&self, items: &[Type]) -> String {
        let items: Vec<_> = items.iter().map(|t| self.rust(t)).collect();
        items.join(", ")
    }

    fn rust_path(&self, path: &Path) -> String {
        let name = path.path.rsplit("::").next().unwrap_or_default();
        match path.args.as_deref() {
            Some(GenericArgs::AngleBracketed { args, constraints }) => {
                let mut inside: Vec<_> = args
                    .iter()
                    .filter_map(|a| match a {
                        GenericArg::Type(t) => Some(self.rust(t)),
                        GenericArg::Const(c) => Some(c.expr.clone()),
                        _ => None,
                    })
                    .collect();
                for c in constraints {
                    if let AssocItemConstraintKind::Equality(Term::Type(t)) = &c.binding {
                        inside.push(format!("{} = {}", c.name, self.rust(t)));
                    }
                }
                if inside.is_empty() {
                    name.to_string()
                } else {
                    format!("{name}<{}>", inside.join(", "))
                }
            }
            Some(GenericArgs::Parenthesized { inputs, output }) => {
                let inputs = self.rust_list(inputs);
                match output {
                    Some(t) => format!("{name}({inputs}) -> {}", self.rust(t)),
                    None => format!("{name}({inputs})"),
                }
            }
            _ => name.to_string(),
        }
    }
}

pub fn type_arguments(path: &Path) -> Vec<&Type> {
    match path.args.as_deref() {
        Some(GenericArgs::AngleBracketed { args, .. }) => args
            .iter()
            .filter_map(|a| match a {
                GenericArg::Type(t) => Some(t),
                _ => None,
            })
            .collect(),
        _ => Vec::new(),
    }
}

/// A list, or the bytes a list of `u8` is.
fn list(item: Shape, form: Form) -> Shape {
    if item.class == "number" && item.name.as_deref() == Some("u8") && form != Form::Iterator {
        Shape::of("bytes").formed(form)
    } else {
        Shape::holding("list", item).formed(form)
    }
}

/// The class as the table spells it.
pub fn class_name(class: Class) -> String {
    match serde_json::to_value(class) {
        Ok(serde_json::Value::String(s)) => s,
        other => unreachable!("a class is a string: {other:?}"),
    }
}

/// Where a value stands.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Place {
    Argument,
    Return,
}

/// The closed list of ways to cross.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Rule {
    Number,
    Bool,
    Int64,
    String,
    Bytes,
    /// A fixed array of numbers or of handles.
    Array,
    Handle,
    IdText,
    Enum,
    Release,
    /// A structured value in the document's shape.
    Json,
    Options,
    /// A list of numbers, handles, strings, names of variants or releases.
    List,
    /// A list of fixed arrays of numbers.
    Points,
    /// A list of lists of them.
    Rings,
    /// A list of pairs of them.
    PointPairs,
    Tuple,
    View,
    Views,
    Entity,
    Model,
    Written,
    Loaded,
    Walk,
    UvAt,
    /// The handles to keep.
    Keep,
    Path,
}

/// How a value of a shape crosses. What a rule is in C, JavaScript and Python
/// is the generator's.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Crossing {
    pub rule: Rule,
    /// The value may be absent.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub optional: bool,
    /// The crossing of each member of a tuple.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub members: Vec<Crossing>,
}

/// The rule for a value of `shape` in a signature.
pub fn crossing(shape: &Shape, place: Place) -> Result<Crossing, String> {
    use Place::{Argument, Return};
    let item = shape.item.as_deref();
    let rule = match (shape.class.as_str(), place) {
        ("option", _) => {
            let inner = crossing(item.ok_or("an option holds nothing")?, place)?;
            if inner.optional {
                return Err("an `Option` of an `Option` has no rule".to_string());
            }
            return Ok(Crossing {
                optional: true,
                ..inner
            });
        }
        ("tuple", _) => {
            let members = shape
                .items
                .iter()
                .map(|s| crossing(s, place))
                .collect::<Result<Vec<_>, _>>()?;
            if members.iter().any(|m| !m.members.is_empty()) {
                return Err("a tuple in a tuple has no rule".to_string());
            }
            return Ok(Crossing {
                rule: Rule::Tuple,
                optional: false,
                members,
            });
        }
        ("number", _) => Rule::Number,
        ("bool", _) => Rule::Bool,
        ("int64", _) => Rule::Int64,
        ("string", _) => Rule::String,
        ("bytes", _) => Rule::Bytes,
        ("handle", _) => Rule::Handle,
        ("id_text", _) => Rule::IdText,
        ("enum", _) => Rule::Enum,
        ("release", _) => Rule::Release,
        ("json" | "opaque", _) => Rule::Json,
        ("options", _) => Rule::Options,
        ("path", Argument) => Rule::Path,
        ("predicate", Argument) if item.is_some_and(|i| i.class == "handle") => Rule::Keep,
        ("model", Return) => Rule::Model,
        ("entity", Return) => Rule::Entity,
        ("view", Return) => Rule::View,
        ("written", Return) => Rule::Written,
        ("loaded", Return) => Rule::Loaded,
        ("walk", Return) => Rule::Walk,
        ("uv_map", Return) => Rule::UvAt,
        ("array", _) if shape.is_numbers() => Rule::Array,
        ("array", _) if item.is_some_and(|i| i.class == "handle") => Rule::Array,
        // `Release::ALL` and the like.
        ("array", Return) if item.is_some_and(|i| i.class == "enum" || i.class == "release") => {
            Rule::List
        }
        ("list", _) => list_rule(item.ok_or("a list holds nothing")?, place)?,
        (class, Argument) => return Err(format!("{class} has no rule as an argument")),
        (class, Return) => return Err(format!("{class} has no rule as a return value")),
    };
    Ok(Crossing {
        rule,
        optional: false,
        members: Vec::new(),
    })
}

fn list_rule(item: &Shape, place: Place) -> Result<Rule, String> {
    let inner = item.item.as_deref();
    Ok(match item.class.as_str() {
        "number" | "bool" | "int64" | "string" | "handle" | "id_text" | "enum" | "release" => {
            Rule::List
        }
        "json" => Rule::Json,
        "view" if place == Place::Return => Rule::Views,
        // Coordinates cross as numbers, not as text.
        "array" if item.is_numbers() => Rule::Points,
        "list" if inner.is_some_and(|i| i.class == "array" && i.is_numbers()) => Rule::Rings,
        "tuple"
            if item
                .items
                .iter()
                .all(|i| i.class == "array" && i.is_numbers()) =>
        {
            Rule::PointPairs
        }
        "tuple" if item.items.iter().all(|i| i.class == "id_text") => Rule::Json,
        class => return Err(format!("a list of {class} has no rule")),
    })
}

//! The Rust that is the same in every package.
//!
//! A package's glue holds each argument in a variable of the type
//! [`owned`] gives, made from what the language passed, and then runs
//! [`invoke`], whose value has the crate's return type.

use crate::generate::api::{Call, On, Pass, Target};
use crate::shape::{Form, Rule, Shape};
use crate::surface::{Argument, Receiver};

/// The type that holds a value of a shape and borrows nothing.
pub fn owned(s: &Shape) -> String {
    let item = || s.item.as_deref().map(owned).unwrap_or_default();
    let name = s.name.as_deref().unwrap_or_default();
    match s.class.as_str() {
        "number" | "int64" => name.to_string(),
        "bool" => "bool".to_string(),
        "string" => "String".to_string(),
        "bytes" => "Vec<u8>".to_string(),
        "path" => "std::path::PathBuf".to_string(),
        "option" => format!("Option<{}>", item()),
        // The predicate of a call that keeps some is the list of those.
        "list" | "predicate" => format!("Vec<{}>", item()),
        "array" if !name.is_empty() => format!("skpwright::{name}"),
        "array" => format!("[{}; {}]", item(), s.len.unwrap_or_default()),
        "tuple" => {
            let items: Vec<_> = s.items.iter().map(owned).collect();
            format!("({})", items.join(", "))
        }
        // A value left as the package has it.
        "json" if name.is_empty() => "serde_json::Value".to_string(),
        _ => format!("skpwright::{name}"),
    }
}

/// The argument of the crate's function, from the variable that holds it.
fn pass_one(a: &Argument, held: &str) -> String {
    let s = &a.value.shape;
    if a.value.crossing.optional {
        let inner = s.item.as_deref().unwrap_or(s);
        return match inner.borrowed {
            true if matches!(inner.form, Some(Form::Str | Form::Slice)) => {
                format!("{held}.as_deref()")
            }
            true => format!("{held}.as_ref()"),
            false => held.to_string(),
        };
    }
    match a.value.crossing.rule {
        Rule::Keep => format!("{{ let keep: std::collections::HashSet<_> = {held}.into_iter().collect(); move |id| keep.contains(&id) }}"),
        Rule::Rings => format!("&{held}.iter().map(Vec::as_slice).collect::<Vec<_>>()"),
        Rule::Path => format!("&{held}"),
        _ if s.borrowed => format!("&{held}"),
        _ => held.to_string(),
    }
}

/// The value of a call: an expression of the crate's return type, in a
/// function that returns `Result<_, Failure>`.
///
/// `model` is a place of type `skpwright::Model`, `id` a variable that holds
/// the entity's handle, and `held` gives the variable of each argument.
pub fn invoke(call: &Call, model: &str, id: &str, held: impl Fn(&Argument) -> String) -> String {
    let mut args: Vec<String> = Vec::new();
    for pass in &call.pass {
        args.push(match pass {
            Pass::One(at) => pass_one(&call.args[*at], &held(&call.args[*at])),
            Pass::Tuple { of, optional } => {
                let names: Vec<_> = of.iter().map(|at| held(&call.args[*at])).collect();
                let tuple = names.join(", ");
                match optional {
                    false => format!("({tuple})"),
                    // The first decides whether the tuple is there.
                    true => {
                        let mut rest = String::new();
                        for (at, name) in of.iter().zip(&names).skip(1) {
                            let given = &call.args[*at].name;
                            rest.push_str(&format!(
                                "let {name} = {name}.ok_or_else(|| Failure::missing({given:?}))?;"
                            ));
                        }
                        let first = &names[0];
                        format!("match {first} {{ None => None, Some({first}) => {{ {rest} Some(({tuple})) }} }}")
                    }
                }
            }
        });
    }
    let on = match call.on {
        On::Nothing => String::new(),
        On::Model { .. } => model.to_string(),
        On::Entity { kind, changes } => {
            let lookup = if changes { "_mut" } else { "" };
            format!("{model}.{kind}{lookup}({id}).ok_or_else(|| Failure::gone({id}))?")
        }
    };
    let text = match &call.target {
        Target::Path(path) => format!("skpwright::{path}({})", args.join(", ")),
        Target::Method(name) => format!("{on}.{name}({})", args.join(", ")),
        Target::OfFirst(name) => {
            let value = held(&call.args[0]);
            debug_assert!(call
                .callable
                .is_some_and(|c| c.receiver != Some(Receiver::Mut)));
            format!("{value}.{name}({})", args.join(", "))
        }
        Target::Constant(path) => format!("skpwright::{path}"),
        Target::Shared(name) => {
            let first = match call.on {
                On::Model { .. } => format!("&{model}, "),
                _ => String::new(),
            };
            return format!("{name}({first}{})?", args.join(", "));
        }
    };
    match call.fallible {
        true => format!("{text}?"),
        false => text,
    }
}

/// An argument that crosses as a structured value, from an expression of
/// type `&serde_json::Value`.
pub fn take_json(a: &Argument, name: &str, value: &str) -> String {
    match a.value.shape.name.is_none() && a.value.shape.class == "json" {
        true => format!("Value::clone({value})"),
        false => format!("FromJson::take({value}, &At::Argument({name:?}))?"),
    }
}

/// What a call returned as a structured value: an expression of type
/// `serde_json::Value`, from one of the type of the shape.
pub fn give(s: &Shape, value: &str) -> String {
    let item = s.item.as_deref();
    match (s.class.as_str(), item) {
        // One of the few numbers with no form of its own.
        ("number", _) if s.name.as_deref() == Some("u8") => {
            format!("u32::from({value}).give()")
        }
        ("view", _) => {
            let name = crate::names::snake(s.name.as_deref().unwrap_or_default());
            format!("{name}_view(&{value})")
        }
        ("option", Some(i)) if i.class == "view" => {
            let one = give(i, "v").replace("&v", "v");
            format!("{value}.as_ref().map_or(Value::Null, |v| {one})")
        }
        ("list", Some(i)) if i.class == "view" => {
            let one = give(i, "v");
            match s.form {
                Some(Form::Iterator) => format!("Value::Array({value}.map(|v| {one}).collect())"),
                _ => {
                    let one = one.replace("&v", "v");
                    format!("Value::Array({value}.iter().map(|v| {one}).collect())")
                }
            }
        }
        ("list", Some(_)) if s.form == Some(Form::Iterator) => {
            format!("Value::Array({value}.map(|v| v.give()).collect())")
        }
        ("walk", _) => format!("walk({value})"),
        ("list", Some(i)) if i.class == "tuple" => format!("{value}.give()"),
        _ => format!("{value}.give()"),
    }
}

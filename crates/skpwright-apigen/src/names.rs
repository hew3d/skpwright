//! The names of the packages, and the texts derived from Rust's.

use std::collections::BTreeMap;

use crate::overlay::{Legacy, PerLanguage};
use crate::shape::Class;
use crate::surface::{Callable, Surface};
use crate::Finding;

/// `HatchPattern` as `hatch_pattern`.
pub fn snake(name: &str) -> String {
    let mut out = String::new();
    for c in name.chars() {
        if c.is_ascii_uppercase() && !out.is_empty() {
            out.push('_');
        }
        out.push(c.to_ascii_lowercase());
    }
    out
}

/// `add_edge` as `addEdge`.
fn camel(name: &str) -> String {
    let mut out = String::new();
    for (i, word) in name.split('_').filter(|w| !w.is_empty()).enumerate() {
        let mut chars = word.chars();
        match chars.next() {
            Some(c) if i > 0 => out.push(c.to_ascii_uppercase()),
            Some(c) => out.push(c),
            None => {}
        }
        out.extend(chars);
    }
    out
}

/// The first paragraph of a doc comment on one line, each link reduced to
/// its text.
pub fn first_paragraph(docs: &str) -> String {
    let lines: Vec<&str> = docs
        .lines()
        .map(str::trim)
        .skip_while(|l| l.is_empty())
        .take_while(|l| !l.is_empty())
        .collect();
    let mut rest = lines.join(" ");
    let mut out = String::new();
    while let Some(open) = rest.find('[') {
        let tail = rest.split_off(open);
        out.push_str(&rest);
        // The text of a link: a code span, or words with no bracket. An
        // interval such as `[0, 1]` is neither inside a code span nor
        // followed by a target, and stays.
        let link = tail[1..].split_once(']').and_then(|(text, after)| {
            let code = text.len() > 2 && text.starts_with('`') && text.ends_with('`');
            let target = after
                .strip_prefix('(')
                .and_then(|a| a.split_once(')'))
                .map(|(_, after)| after);
            match (target, code) {
                (Some(after), _) => Some((text.to_string(), after.to_string())),
                (None, true) => Some((text.to_string(), after.to_string())),
                (None, false) => None,
            }
        });
        match link {
            Some((text, after)) => {
                out.push_str(&text);
                rest = after;
            }
            None => {
                out.push('[');
                rest = tail[1..].to_string();
            }
        }
    }
    out + &rest
}

fn all(c: Option<String>, js: &str, python: &str) -> PerLanguage {
    PerLanguage {
        c,
        js: Some(js.to_string()),
        python: Some(python.to_string()),
    }
}

/// The names of a type. The suffix of a C type keeps it apart from a
/// function: `DefinitionKind` and `DefinitionRef::kind` are both
/// `skpwright_definition_kind` without it.
pub fn type_names(name: &str, class: Option<Class>) -> PerLanguage {
    let c = Some(format!("skpwright_{}_t", snake(name)));
    match class {
        Some(Class::Handle | Class::Enum) => all(c, name, name),
        Some(Class::Entity) => {
            let kind = &name[..name.len() - "Ref".len()];
            all(None, kind, kind)
        }
        Some(Class::Error | Class::UvMap) | None => PerLanguage::default(),
        Some(_) => all(None, name, name),
    }
}

/// The names of a function, or of a method of the type `owner`.
pub fn callable_names(name: &str, owner: Option<(&str, Option<Class>)>) -> PerLanguage {
    let c = match owner {
        None => format!("skpwright_{name}"),
        Some((owner, class)) => {
            let owner = match class {
                Some(Class::Entity) => &owner[..owner.len() - "Ref".len()],
                _ => owner,
            };
            format!("skpwright_{}_{name}", snake(owner))
        }
    };
    all(Some(c), &camel(name), name)
}

/// The names of a constant. A free one is a constant in each package; one
/// of a type is a function.
pub fn constant_names(path: &str, owner: Option<&str>) -> PerLanguage {
    match (owner, path.rsplit_once("::")) {
        (Some(owner), Some((_, name))) => {
            callable_names(&name.to_ascii_lowercase(), Some((owner, None)))
        }
        _ => all(Some(format!("SKPWRIGHT_{path}")), path, path),
    }
}

/// Reserved words. A C header is also read by C++ compilers.
const RESERVED: [&[&str]; 3] = [
    &[
        "auto",
        "bool",
        "break",
        "case",
        "catch",
        "char",
        "class",
        "const",
        "continue",
        "default",
        "delete",
        "do",
        "double",
        "else",
        "enum",
        "explicit",
        "export",
        "extern",
        "false",
        "float",
        "for",
        "friend",
        "goto",
        "if",
        "inline",
        "int",
        "long",
        "namespace",
        "new",
        "operator",
        "private",
        "protected",
        "public",
        "register",
        "restrict",
        "return",
        "short",
        "signed",
        "sizeof",
        "static",
        "struct",
        "switch",
        "template",
        "this",
        "throw",
        "true",
        "try",
        "typedef",
        "typename",
        "union",
        "unsigned",
        "using",
        "virtual",
        "void",
        "volatile",
        "while",
    ],
    &[
        "arguments",
        "await",
        "break",
        "case",
        "catch",
        "class",
        "const",
        "continue",
        "debugger",
        "default",
        "delete",
        "do",
        "else",
        "enum",
        "eval",
        "export",
        "extends",
        "false",
        "finally",
        "for",
        "function",
        "if",
        "implements",
        "import",
        "in",
        "instanceof",
        "interface",
        "let",
        "new",
        "null",
        "package",
        "private",
        "protected",
        "public",
        "return",
        "static",
        "super",
        "switch",
        "this",
        "throw",
        "true",
        "try",
        "typeof",
        "var",
        "void",
        "while",
        "with",
        "yield",
    ],
    &[
        "False", "None", "True", "and", "as", "assert", "async", "await", "break", "class",
        "continue", "def", "del", "elif", "else", "except", "finally", "for", "from", "global",
        "if", "import", "in", "is", "lambda", "nonlocal", "not", "or", "pass", "raise", "return",
        "try", "while", "with", "yield",
    ],
];

const LANGUAGES: [&str; 3] = ["C", "JavaScript", "Python"];

/// The names of each package: the scope and the name, and the item that has
/// it.
#[derive(Default)]
struct Taken {
    names: [BTreeMap<(String, String), String>; 3],
    findings: Vec<Finding>,
}

impl Taken {
    fn take(&mut self, language: usize, scope: &str, name: &str, item: &str) {
        let key = (scope.to_string(), name.to_string());
        if let Some(other) = self.names[language].get(&key).filter(|o| *o != item) {
            let text = format!(
                "`{name}` in {} is also {other}; the overlay's `names` gives it another",
                LANGUAGES[language]
            );
            self.findings.push(Finding::new(item, text));
        } else {
            self.names[language].insert(key, item.to_string());
        }
    }

    /// The names of a type or a function: C has one scope.
    fn names(&mut self, scope: &str, names: &PerLanguage, item: &str) {
        for (language, name) in names.all().into_iter().enumerate() {
            let Some(name) = name else { continue };
            self.take(language, if language == 0 { "" } else { scope }, name, item);
            // A member of a JavaScript class or namespace may be any word.
            if RESERVED[language].contains(&name) && (language != 1 || scope.is_empty()) {
                let text = format!(
                    "`{name}` is reserved in {}; the overlay's `names` gives it another",
                    LANGUAGES[language]
                );
                self.findings.push(Finding::new(item, text));
            }
        }
    }

    fn arguments(&mut self, item: &str, c: &Callable) {
        for a in &c.args {
            for (language, renamed) in a.names.all().into_iter().enumerate() {
                let name = match renamed {
                    Some(name) => name.to_string(),
                    None if language == 1 => camel(&a.name),
                    None => a.name.clone(),
                };
                if c.names.all()[language].is_some() && RESERVED[language].contains(&name.as_str())
                {
                    let text = format!(
                        "its argument `{name}` is reserved in {}; the overlay's `arg_names` gives it another",
                        LANGUAGES[language]
                    );
                    self.findings.push(Finding::new(item, text));
                }
            }
        }
    }
}

/// The names that two items share, that a package's hand-written part
/// already has, or that its language reserves.
pub fn check(surface: &Surface, legacy: &Legacy) -> Vec<Finding> {
    let mut taken = Taken::default();
    for (language, held) in [&legacy.c, &legacy.js, &legacy.python]
        .into_iter()
        .enumerate()
    {
        for name in held {
            let (scope, name) = name.split_once('.').unwrap_or(("", name));
            taken.take(language, scope, name, "a hand-written item");
        }
    }
    for (name, t) in &surface.types {
        // A class has the members of both of a kind's views.
        let scope = t.names.python.as_deref().unwrap_or(name).to_string();
        if t.exclude.is_none() && t.class != Some(Class::Model) {
            let item = match t.class {
                Some(Class::Entity) => format!("{scope}Ref"),
                _ => name.clone(),
            };
            taken.names("", &t.names, &item);
            if let Some(module) = &t.python_module {
                taken.take(2, "", module, &item);
            }
        }
        for (method, c) in &t.methods {
            let item = format!("{name}::{method}");
            taken.names(&scope, &c.names, &item);
            taken.arguments(&item, c);
        }
        for (constant, c) in &t.constants {
            taken.names(&scope, &c.names, &format!("{name}::{constant}"));
        }
    }
    for (name, c) in &surface.functions {
        taken.names("", &c.names, name);
        taken.arguments(name, c);
    }
    for (name, c) in &surface.constants {
        taken.names("", &c.names, name);
    }
    taken.findings
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn names_change_case() {
        assert_eq!(snake("NotSketchUp"), "not_sketch_up");
        assert_eq!(snake("Bytes8"), "bytes8");
        assert_eq!(camel("to_json_with"), "toJsonWith");
        assert_eq!(camel("r2017"), "r2017");
    }

    #[test]
    fn a_paragraph_loses_its_links_and_line_breaks() {
        let docs =
            "\nThe [`Face`](crate::FaceId) of\n[`Self::x`] in [0, 1] of [a page](u).\n\nMore.";
        assert_eq!(
            first_paragraph(docs),
            "The `Face` of `Self::x` in [0, 1] of a page."
        );
    }
}

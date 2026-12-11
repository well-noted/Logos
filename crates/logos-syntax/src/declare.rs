//! The names a program declares, checked as NetLogo 7.0.4 checks them: a breed name, a global,
//! an agent variable or a procedure can't be named after a primitive, a constant, a keyword,
//! a built-in variable or another declared name, and NetLogo refuses the model with one message
//! (recorded over the bridge, black-box; `logos-engine-native/tests/declaration_clashes.rs`).
//!
//! NetLogo checks in this order, and the error is on the name checked later:
//!
//! - breed names, against the primitives;
//! - globals, in order;
//! - the `-own` lists in source order;
//! - then three pairs the `-own` pass leaves (the error on the breed's name, as recorded): a
//!   turtle breed's own variable that `patches-own` or `links-own` names after it, and a link
//!   breed's own variable that `turtles-own` names after it;
//! - procedure names.
//!
//! Every name checked meets the names checked before it, the built-in agent variables, the
//! breed names and the primitives made from them. Two turtle breeds' `-own` lists can share a
//! name (so, it is taken here, can two link breeds'). A name twice in one breed's list is
//! "already a turtle variable" (a link variable for a link breed).

use std::collections::HashMap;
use std::ops::Range;

use logos_protocol::BreedKind;

use crate::{Language, SyntaxError, parse};

struct Checker<'a> {
    lang: &'a Language,
    /// Lower-case name, and what NetLogo calls what has it ("global variable").
    taken: HashMap<String, String>,
}

impl Checker<'_> {
    fn take(&mut self, lower: &str, what: &str) {
        self.taken
            .entry(lower.to_owned())
            .or_insert_with(|| what.to_owned());
    }

    /// NetLogo's error for a declared name, or None if it is free: with `primitives_only`,
    /// only a primitive's name is checked.
    fn clash(&self, lower: &str, primitives_only: bool) -> Option<String> {
        let upper = lower.to_ascii_uppercase();
        let lang = self.lang;
        if !primitives_only {
            if lang.constants.contains(lower) {
                return Some("Variable name conflicts with a constant.".into());
            }
            if lang.is_keyword(lower) {
                return Some(format!("Keyword {upper} cannot be used in this context."));
            }
            if let Some(what) = self.taken.get(lower) {
                return Some(format!("There is already a {what} called {upper}"));
            }
        }
        // Extension primitives (`csv:from-row`) are not checked: NetLogo takes them as names.
        if lang.commands.contains_key(lower) {
            return Some(format!(
                "There is already a primitive command called {upper}"
            ));
        }
        if lang.reporters.contains_key(lower) {
            return Some(format!(
                "There is already a primitive reporter called {upper}"
            ));
        }
        None
    }
}

/// A declared name: its source, where it is, and its text in lower case.
struct Name {
    source: usize,
    span: Range<usize>,
    lower: String,
}

/// The first declaration NetLogo 7.0.4 refuses in a program made of `sources` (the code
/// section, then its included files), with the source it is in.
pub fn declaration_error(lang: &Language, sources: &[&str]) -> Option<(usize, SyntaxError)> {
    struct BreedDecl {
        plural: Option<Name>,
        singular: Option<Name>,
        kind: BreedKind,
    }
    let mut breeds: Vec<BreedDecl> = Vec::new();
    let mut globals: Vec<Name> = Vec::new();
    // (`-own` keyword in lower case, its names), in source order.
    let mut owns: Vec<(String, Vec<Name>)> = Vec::new();
    let mut procedures: Vec<Name> = Vec::new();
    for (source, text) in sources.iter().enumerate() {
        let file = parse(text).source_file();
        let name = |t: &crate::SyntaxToken| Name {
            source,
            span: usize::from(t.text_range().start())..usize::from(t.text_range().end()),
            lower: t.text().to_ascii_lowercase(),
        };
        for d in file.declarations() {
            let names: Vec<Name> = d.names().iter().map(name).collect();
            match d.keyword_lower().as_str() {
                "globals" => globals.extend(names),
                "extensions" | "__includes" => {}
                k @ ("breed" | "directed-link-breed" | "undirected-link-breed") => {
                    let mut it = names.into_iter();
                    breeds.push(BreedDecl {
                        plural: it.next(),
                        singular: it.next(),
                        kind: match k {
                            "breed" => BreedKind::Turtle,
                            "directed-link-breed" => BreedKind::DirectedLink,
                            _ => BreedKind::UndirectedLink,
                        },
                    });
                }
                k => owns.push((k.to_owned(), names)),
            }
        }
        for p in file.procedures() {
            if let Some(t) = p.name() {
                procedures.push(name(&t));
            }
        }
    }
    let error = |n: &Name, message: String| {
        Some((
            n.source,
            SyntaxError {
                span: n.span.clone(),
                message,
            },
        ))
    };
    let mut c = Checker {
        lang,
        taken: HashMap::new(),
    };

    // Breed names, and what NetLogo makes from them: first whether a primitive made from the
    // breed would be one of NetLogo's own (`breed [ turtles turtle ]` makes
    // `create-ordered-turtles`), then the names themselves.
    let made = |b: &BreedDecl| -> Vec<(String, bool)> {
        let plural = b.plural.as_ref().map(|n| n.lower.as_str()).unwrap_or("");
        let singular = b.singular.as_ref().map(|n| n.lower.as_str()).unwrap_or("");
        lang.breed_primitives
            .iter()
            .filter(|p| p.breed_kind == b.kind)
            .filter(|p| {
                !plural.is_empty() && !(p.pattern.contains("<breed>") && singular.is_empty())
            })
            .map(|p| {
                let name = p
                    .pattern
                    .replace("<breeds>", plural)
                    .replace("<breed>", singular);
                (name, p.command)
            })
            .collect()
    };
    for b in &breeds {
        let (Some(p), Some(s)) = (&b.plural, &b.singular) else {
            continue;
        };
        // Not the breed's own names (checked next), and `create-ordered-<breeds>` first: NetLogo
        // names it for `breed [ turtles turtle ]`, where `create-turtles` is a primitive too.
        let mut own_made: Vec<(String, bool)> = made(b)
            .into_iter()
            .filter(|(name, _)| *name != p.lower && *name != s.lower)
            .collect();
        own_made.sort_by_key(|(name, _)| !name.starts_with("create-ordered-"));
        for (name, command) in own_made {
            let primitive = if command {
                lang.commands.contains_key(&name)
            } else {
                lang.reporters.contains_key(&name)
            };
            if primitive {
                let keyword = match b.kind {
                    BreedKind::Turtle => "breed",
                    BreedKind::DirectedLink => "directed-link-breed",
                    BreedKind::UndirectedLink => "undirected-link-breed",
                };
                let m = format!(
                    "Defining a {keyword} [{} {}] redefines {}, a primitive {}",
                    p.lower.to_ascii_uppercase(),
                    s.lower.to_ascii_uppercase(),
                    name.to_ascii_uppercase(),
                    if command { "command" } else { "reporter" }
                );
                return error(p, m);
            }
        }
    }
    for b in &breeds {
        for n in b.plural.iter().chain(&b.singular) {
            if let Some(m) = c.clash(&n.lower, true) {
                return error(n, m);
            }
        }
    }
    for b in &breeds {
        let link = b.kind != BreedKind::Turtle;
        if let Some(p) = &b.plural {
            c.take(&p.lower, if link { "link breed" } else { "breed" });
        }
        if let Some(s) = &b.singular {
            let what = if link {
                "singular link breed name"
            } else {
                "singular breed name"
            };
            c.take(&s.lower, what);
        }
    }
    for b in &breeds {
        for (name, command) in made(b) {
            c.take(
                &name,
                if command {
                    "breed command"
                } else {
                    "breed reporter"
                },
            );
        }
    }
    for v in &lang.turtle_variables {
        c.take(&v.to_ascii_lowercase(), "turtle variable");
    }
    for v in &lang.patch_variables {
        c.take(&v.to_ascii_lowercase(), "patch variable");
    }
    for v in &lang.link_variables {
        c.take(&v.to_ascii_lowercase(), "link variable");
    }

    for n in &globals {
        if let Some(m) = c.clash(&n.lower, false) {
            return error(n, m);
        }
        c.take(&n.lower, "global variable");
    }

    // Agent variables, in source order.
    #[derive(Clone, Copy, PartialEq)]
    enum Owner<'b> {
        Turtles,
        Patches,
        Links,
        TurtleBreed(&'b str),
        LinkBreed(&'b str),
    }
    let link_breed = |breed: &str| {
        breeds.iter().any(|b| {
            b.kind != BreedKind::Turtle && b.plural.as_ref().is_some_and(|p| p.lower == breed)
        })
    };
    // (owner, what NetLogo calls it, block number, the name).
    let mut declared: Vec<(Owner, String, usize, &Name)> = Vec::new();
    let mut later: Option<(&Name, String)> = None;
    for (block, (keyword, names)) in owns.iter().enumerate() {
        let (owner, what) = match keyword.as_str() {
            "turtles-own" => (Owner::Turtles, "turtle variable".to_owned()),
            "patches-own" => (Owner::Patches, "patch variable".to_owned()),
            "links-own" => (Owner::Links, "link variable".to_owned()),
            k => {
                let breed = k.trim_end_matches("-own");
                let what = format!("{}-OWN variable", breed.to_ascii_uppercase());
                if link_breed(breed) {
                    (Owner::LinkBreed(breed), what)
                } else {
                    (Owner::TurtleBreed(breed), what)
                }
            }
        };
        for n in names {
            if let Some(m) = c.clash(&n.lower, false) {
                return error(n, m);
            }
            for (earlier, earlier_what, earlier_block, at) in &declared {
                if at.lower != n.lower {
                    continue;
                }
                let message = |what: &str| {
                    format!(
                        "There is already a {what} called {}",
                        n.lower.to_ascii_uppercase()
                    )
                };
                match (*earlier, owner) {
                    (Owner::TurtleBreed(a), Owner::TurtleBreed(b))
                    | (Owner::LinkBreed(a), Owner::LinkBreed(b))
                        if a != b =>
                    {
                        continue;
                    }
                    (Owner::TurtleBreed(_), Owner::Patches | Owner::Links)
                    | (Owner::LinkBreed(_), Owner::Turtles) => {
                        if later.is_none() {
                            later = Some((at, message(&what)));
                        }
                        continue;
                    }
                    (Owner::TurtleBreed(_), _) if *earlier_block == block => {
                        return error(n, message("turtle variable"));
                    }
                    (Owner::LinkBreed(_), _) if *earlier_block == block => {
                        return error(n, message("link variable"));
                    }
                    _ => return error(n, message(earlier_what)),
                }
            }
            declared.push((owner, what.clone(), block, n));
        }
    }
    if let Some((at, message)) = later {
        return error(at, message);
    }
    for (_, what, _, n) in &declared {
        c.take(&n.lower, what);
    }

    // Procedure names, after every variable. (Two procedures of one name are the compiler's
    // to report.)
    for n in &procedures {
        if let Some(h) = c.taken.get(&n.lower) {
            let m = format!(
                "There is already a {h} called {}",
                n.lower.to_ascii_uppercase()
            );
            return error(n, m);
        }
        if let Some(m) = c.clash(&n.lower, true) {
            return error(n, m);
        }
    }
    None
}

//! What a procedure is for, as far as the code alone says: whether it only changes how the world
//! looks, and whether it runs only with its random draws kept out of the model's.

use std::collections::{BTreeSet, HashSet};

use logos_syntax::{SyntaxKind, SyntaxNode, SyntaxToken, Target};

use super::program::{File, Half, Proc, code_text};

/// The agent variables that are how a thing looks.
const LOOKS: [&str; 10] = [
    "color",
    "pcolor",
    "label",
    "plabel",
    "label-color",
    "plabel-color",
    "size",
    "shape",
    "hidden?",
    "thickness",
];

/// Commands that only draw or change what is shown.
const DRAWS: [&str; 30] = [
    "ht",
    "hide-turtle",
    "st",
    "show-turtle",
    "hide-link",
    "show-link",
    "stamp",
    "stamp-erase",
    "clear-drawing",
    "cd",
    "pen-down",
    "pd",
    "pen-up",
    "pu",
    "pen-erase",
    "pe",
    "import-drawing",
    "set-default-shape",
    "import-pcolors",
    "import-pcolors-rgb",
    "reset-perspective",
    "rp",
    "watch",
    "follow",
    "ride",
    "inspect",
    "display",
    "no-display",
    "bitmap:copy-to-drawing",
    "bitmap:copy-to-pcolors",
];

/// Commands that run others: they are what their blocks are.
const CONTROL: [&str; 15] = [
    "let",
    "if",
    "ifelse",
    "while",
    "repeat",
    "foreach",
    "loop",
    "ask",
    "ask-concurrent",
    "stop",
    "report",
    "without-interruption",
    "with-local-randomness",
    "carefully",
    "error-message",
];

fn head(node: &SyntaxNode) -> Option<SyntaxToken> {
    node.children_with_tokens()
        .filter_map(|e| e.into_token())
        .find(|t| t.kind() == SyntaxKind::IDENT)
}

fn target<'a>(f: &'a File, t: &SyntaxToken) -> Option<&'a Target> {
    f.refs.get(&usize::from(t.text_range().start()))
}

fn statements(p: &Proc) -> impl Iterator<Item = SyntaxNode> + '_ {
    p.node
        .descendants()
        .filter(|n| n.kind() == SyntaxKind::STATEMENT)
}

/// The command procedures (lower case) that only change how the world looks: every command in
/// them draws, sets a look nothing else reads, or calls such a procedure. `elsewhere` holds
/// the words of the code outside the procedures (buttons, monitors, plots and experiments), so
/// a color a monitor counts is a state and not a look.
pub fn display_only(half: &Half, elsewhere: &BTreeSet<String>) -> HashSet<String> {
    let mut candidates: HashSet<String> = half
        .procs
        .iter()
        .filter(|p| !p.reporter)
        .map(|p| p.name.clone())
        .collect();
    loop {
        let read = looks_read(half, &candidates, elsewhere);
        let next: HashSet<String> = candidates
            .iter()
            .filter(|name| {
                half.proc(name)
                    .is_some_and(|p| only_looks(half, p, &candidates, &read))
            })
            .cloned()
            .collect();
        if next.len() == candidates.len() {
            break;
        }
        candidates = next;
    }
    // A procedure that does nothing at all isn't a drawing one.
    let mut drawing: HashSet<String> = HashSet::new();
    loop {
        let before = drawing.len();
        for name in &candidates {
            let Some(p) = half.proc(name) else { continue };
            let f = &half.files[p.file];
            if statements(p).any(|st| {
                head(&st).is_some_and(|t| match target(f, &t) {
                    Some(Target::Primitive(x)) => x == "set" || DRAWS.contains(&x.as_str()),
                    Some(Target::Procedure(x)) => drawing.contains(&x.to_ascii_lowercase()),
                    _ => false,
                }) && !sets_local(f, &st)
            }) {
                drawing.insert(name.clone());
            }
        }
        if drawing.len() == before {
            return drawing;
        }
    }
}

fn set_target(st: &SyntaxNode) -> Option<SyntaxNode> {
    let t = head(st)?;
    t.text()
        .eq_ignore_ascii_case("set")
        .then(|| st.children().next())
        .flatten()
}

fn sets_local(f: &File, st: &SyntaxNode) -> bool {
    set_target(st)
        .and_then(|n| {
            n.descendants_with_tokens()
                .filter_map(|e| e.into_token())
                .find(|t| t.kind() == SyntaxKind::IDENT)
        })
        .is_some_and(|t| matches!(target(f, &t), Some(Target::Local { .. })))
}

fn only_looks(half: &Half, p: &Proc, candidates: &HashSet<String>, read: &HashSet<String>) -> bool {
    let f = &half.files[p.file];
    statements(p).all(|st| {
        let Some(t) = head(&st) else { return true };
        match target(f, &t) {
            Some(Target::Primitive(x)) if x == "set" => {
                sets_local(f, &st)
                    || set_target(&st).is_some_and(|v| {
                        let v = code_text(&v).to_ascii_lowercase();
                        LOOKS.contains(&v.as_str()) && !read.contains(&v)
                    })
            }
            Some(Target::Primitive(x)) => {
                CONTROL.contains(&x.as_str()) || DRAWS.contains(&x.as_str())
            }
            Some(Target::Procedure(x)) => candidates.contains(&x.to_ascii_lowercase()),
            Some(Target::BreedPrimitive { .. }) => false,
            _ => false,
        }
    })
}

/// The looks that something besides the candidates reads.
fn looks_read(
    half: &Half,
    candidates: &HashSet<String>,
    elsewhere: &BTreeSet<String>,
) -> HashSet<String> {
    let mut read: HashSet<String> = LOOKS
        .iter()
        .filter(|v| elsewhere.contains(**v))
        .map(|v| (*v).to_owned())
        .collect();
    for p in &half.procs {
        if candidates.contains(&p.name) {
            continue;
        }
        let f = &half.files[p.file];
        let set_at: HashSet<usize> = statements(p)
            .filter_map(|st| set_target(&st))
            .map(|n| usize::from(n.text_range().start()))
            .collect();
        for t in p
            .node
            .descendants_with_tokens()
            .filter_map(|e| e.into_token())
            .filter(|t| t.kind() == SyntaxKind::IDENT)
        {
            let name = t.text().to_ascii_lowercase();
            if LOOKS.contains(&name.as_str())
                && !set_at.contains(&usize::from(t.text_range().start()))
                && matches!(target(f, &t), Some(Target::AgentVariable { .. }))
            {
                read.insert(name);
            }
        }
    }
    read
}

/// Whether the byte `at` of `file` is inside a `with-local-randomness` block.
fn inside_local(half: &Half, file: usize, at: usize) -> bool {
    let f = &half.files[file];
    f.root.descendants().any(|n| {
        n.kind() == SyntaxKind::STATEMENT
            && usize::from(n.text_range().start()) < at
            && at < usize::from(n.text_range().end())
            && head(&n).is_some_and(|t| {
                matches!(target(f, &t), Some(Target::Primitive(x)) if x == "with-local-randomness")
            })
    })
}

/// The procedures (lower case) every call of which is inside `with-local-randomness`, or in
/// such a procedure, and that no button or experiment runs.
pub fn always_local(half: &Half, elsewhere: &BTreeSet<String>) -> HashSet<String> {
    let calls: Vec<(String, usize, usize)> = half
        .references()
        .filter_map(|(f, at, t)| match t {
            Target::Procedure(p) => Some((p.to_ascii_lowercase(), f, at)),
            _ => None,
        })
        .collect();
    let mut local: HashSet<String> = HashSet::new();
    loop {
        let before = local.len();
        for p in &half.procs {
            if local.contains(&p.name) || elsewhere.contains(&p.name) {
                continue;
            }
            let mut sites = calls.iter().filter(|(n, ..)| *n == p.name).peekable();
            if sites.peek().is_some()
                && sites.all(|(_, f, at)| {
                    inside_local(half, *f, *at)
                        || half
                            .proc_at(*f, *at)
                            .is_some_and(|c| local.contains(&c.name))
                })
            {
                local.insert(p.name.clone());
            }
        }
        if local.len() == before {
            return local;
        }
    }
}

/// Whether every use of primitive `prim` in procedure `name` is inside
/// `with-local-randomness`, or the whole procedure runs inside it.
pub fn uses_locally(half: &Half, local: &HashSet<String>, name: &str, prim: &str) -> bool {
    if local.contains(name) {
        return true;
    }
    let mut uses = half
        .references()
        .filter(|(f, at, t)| {
            matches!(t, Target::Primitive(x) if x == prim)
                && half.proc_at(*f, *at).is_some_and(|p| p.name == name)
        })
        .peekable();
    uses.peek().is_some() && uses.all(|(f, at, _)| inside_local(half, f, at))
}

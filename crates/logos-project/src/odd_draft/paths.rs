//! The file names a model builds while it runs, as far as the code says: a name given as a
//! procedure's input is followed to the calls of the procedure, and one put together with
//! `word` or `let` to its parts. What only a run knows stays as a placeholder, `‹code›`.

use logos_syntax::{SyntaxKind, SyntaxNode, Target};

use super::program::{Half, code_text, short};

/// How many names one expression may stand for, and how many calls deep to follow.
const MAX_NAMES: usize = 12;
const MAX_DEPTH: usize = 4;

/// The names the expression `node` of file `file` can stand for.
pub fn names(half: &Half, file: usize, node: &SyntaxNode) -> Vec<String> {
    let mut out = resolve(half, file, node, 0);
    out.dedup();
    out
}

/// Whether a name says anything: it has text besides its placeholders.
pub fn is_known(name: &str) -> bool {
    literal_parts(name)
        .iter()
        .any(|p| p.chars().filter(|c| c.is_alphanumeric()).count() >= 2)
}

/// The text of `name` between its placeholders.
fn literal_parts(name: &str) -> Vec<&str> {
    let mut parts = Vec::new();
    let mut rest = name;
    while let Some(a) = rest.find('‹') {
        parts.push(&rest[..a]);
        rest = rest[a..]
            .find('›')
            .map_or("", |b| &rest[a + b + '›'.len_utf8()..]);
    }
    parts.push(rest);
    parts
}

/// Whether the file at `path` can be `name`, each placeholder standing for any text.
pub fn matches(name: &str, path: &str) -> bool {
    let parts = literal_parts(name);
    if parts.len() == 1 {
        return path == name;
    }
    let (first, last) = (parts[0], parts[parts.len() - 1]);
    let Some(mut rest) = path.strip_prefix(first).and_then(|r| r.strip_suffix(last)) else {
        return false;
    };
    for part in &parts[1..parts.len() - 1] {
        match rest.find(part) {
            Some(at) => rest = &rest[at + part.len()..],
            None => return false,
        }
    }
    true
}

fn placeholder(node: &SyntaxNode) -> Vec<String> {
    vec![format!("‹{}›", short(&code_text(node), 30))]
}

fn resolve(half: &Half, file: usize, node: &SyntaxNode, depth: usize) -> Vec<String> {
    let mut node = node.clone();
    while node.kind() == SyntaxKind::PARENS {
        match node.children().next() {
            Some(c) => node = c,
            None => return placeholder(&node),
        }
    }
    let text = code_text(&node);
    if text.len() > 1
        && text.starts_with('"')
        && text.ends_with('"')
        && !text[1..text.len() - 1].contains('"')
    {
        return vec![text[1..text.len() - 1].to_owned()];
    }
    if depth >= MAX_DEPTH {
        return placeholder(&node);
    }
    let Some(head) = node
        .descendants_with_tokens()
        .filter_map(|e| e.into_token())
        .find(|t| t.kind() == SyntaxKind::IDENT)
    else {
        return placeholder(&node);
    };
    let at: usize = head.text_range().start().into();
    match half.files[file].refs.get(&at) {
        Some(Target::Primitive(p)) if p == "word" => {
            let mut out = vec![String::new()];
            for arg in node.children() {
                let ends = resolve(half, file, &arg, depth);
                if out.len() * ends.len() > MAX_NAMES {
                    out.iter_mut()
                        .for_each(|s| s.push_str(&placeholder(&arg)[0]));
                    continue;
                }
                out = out
                    .iter()
                    .flat_map(|a| ends.iter().map(move |b| format!("{a}{b}")))
                    .collect();
            }
            out
        }
        Some(Target::Local { name, definition }) => {
            local(half, file, name, definition.start, depth).unwrap_or_else(|| placeholder(&node))
        }
        _ => placeholder(&node),
    }
}

/// A local's names: of its `let` value, or of what each call of its procedure passes.
fn local(
    half: &Half,
    file: usize,
    name: &str,
    defined_at: usize,
    depth: usize,
) -> Option<Vec<String>> {
    let proc = half.proc_at(file, defined_at)?;
    let lower = name.to_ascii_lowercase();
    let let_value = half.files[file].root.descendants().find(|n| {
        n.kind() == SyntaxKind::STATEMENT
            && n.descendants_with_tokens()
                .filter_map(|e| e.into_token())
                .any(|t| usize::from(t.text_range().start()) == defined_at)
            && n.children_with_tokens()
                .filter_map(|e| e.into_token())
                .find(|t| t.kind() == SyntaxKind::IDENT)
                .is_some_and(|t| t.text().eq_ignore_ascii_case("let"))
    });
    if let Some(st) = let_value {
        return st
            .children()
            .last()
            .map(|v| resolve(half, file, &v, depth + 1));
    }
    let input = proc.args.iter().position(|a| *a == lower)?;
    let mut out: Vec<String> = Vec::new();
    for (fi, f) in half.files.iter().enumerate() {
        for node in f.root.descendants() {
            if !matches!(
                node.kind(),
                SyntaxKind::STATEMENT | SyntaxKind::REPORTER_APP
            ) {
                continue;
            }
            let Some(head) = node
                .children_with_tokens()
                .filter_map(|e| e.into_token())
                .find(|t| t.kind() == SyntaxKind::IDENT)
            else {
                continue;
            };
            let at: usize = head.text_range().start().into();
            if !matches!(f.refs.get(&at), Some(Target::Procedure(p)) if p.eq_ignore_ascii_case(&proc.name))
            {
                continue;
            }
            let Some(arg) = node.children().nth(input) else {
                continue;
            };
            for n in resolve(half, fi, &arg, depth + 1) {
                if !out.contains(&n) && out.len() < MAX_NAMES {
                    out.push(n);
                }
            }
        }
    }
    (!out.is_empty()).then_some(out)
}

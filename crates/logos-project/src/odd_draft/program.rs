//! What the ODD drafter reads of a model's code: the code section and every `__includes` file,
//! each parsed with the whole program's names, in each half of a dual file (the plain lines
//! NetLogo runs, and the native lines of intact `@logos:native` blocks, which Logos's native
//! engine runs; `logos_syntax::native`).

use std::collections::{BTreeSet, HashMap};
use std::ops::Range;

use logos_syntax::{
    Context, Language, Structure, SyntaxError, SyntaxKind, SyntaxNode, SyntaxToken, Target,
    ast::SourceFile, parse_with, structure_of,
};

/// One file of the program as one half compiles it.
pub struct File {
    /// `None` for the model's own code section; otherwise the `__includes` name as written.
    pub name: Option<String>,
    pub text: String,
    pub root: SyntaxNode,
    /// What each name in a procedure body refers to, by the byte where the name starts.
    pub refs: HashMap<usize, Target>,
    pub errors: Vec<SyntaxError>,
}

impl File {
    /// "the model's code" or "`src/x.nls`".
    pub fn label(&self) -> String {
        match &self.name {
            None => "the model's code".into(),
            Some(n) => format!("`{n}`"),
        }
    }

    /// The line (from 1) of a byte offset.
    pub fn line_of(&self, at: usize) -> usize {
        self.text[..at.min(self.text.len())].matches('\n').count() + 1
    }
}

/// A procedure of the program.
pub struct Proc {
    /// Lower case.
    pub name: String,
    pub reporter: bool,
    /// Lower case.
    pub args: Vec<String>,
    /// Index into [`Half::files`].
    pub file: usize,
    pub node: SyntaxNode,
    pub body: Option<SyntaxNode>,
    /// The comment lines just above its `to` line.
    pub comment: String,
    /// The comment on its `to` line.
    pub header_comment: String,
    /// The comment lines that open its body, before its first code.
    pub body_comment: String,
}

impl Proc {
    pub fn span(&self) -> Range<usize> {
        let r = self.node.text_range();
        r.start().into()..r.end().into()
    }
}

/// A declared variable and the comment the author put beside it, when its line declares only
/// it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Var {
    /// Lower case.
    pub name: String,
    pub comment: Option<String>,
}

/// The declarations, with the comments beside them.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Declared {
    pub globals: Vec<Var>,
    pub turtles_own: Vec<Var>,
    pub patches_own: Vec<Var>,
    pub links_own: Vec<Var>,
    /// By breed name, lower case.
    pub breed_owns: Vec<(String, Vec<Var>)>,
    /// Breed name (lower case) to the file it is declared in.
    pub breed_files: HashMap<String, usize>,
}

/// The program as one half compiles it.
pub struct Half {
    pub files: Vec<File>,
    pub structure: Structure,
    pub procs: Vec<Proc>,
    pub declared: Declared,
}

/// The program: one half, or two for code with intact native blocks.
pub struct Program {
    pub plain: Half,
    /// `Some` when some file has a native block the native engine uses.
    pub native: Option<Half>,
    /// Native blocks the native engine can't use, and why: (file label, line, why).
    pub unused_blocks: Vec<(String, usize, String)>,
    /// `__includes` files that couldn't be read.
    pub unread: Vec<String>,
}

impl Program {
    /// Reads the program from the code section, its includes (name and text, `None` when it
    /// couldn't be read) and the Interface's global names (lower case).
    pub fn read(
        code: &str,
        includes: &[(String, Option<String>)],
        interface_globals: &[String],
    ) -> Program {
        let mut sources: Vec<(Option<String>, String)> = vec![(None, code.to_owned())];
        let mut unread = Vec::new();
        for (n, t) in includes {
            match t {
                Some(t) => sources.push((Some(n.clone()), t.clone())),
                None => unread.push(n.clone()),
            }
        }
        let globals: Vec<String> = interface_globals
            .iter()
            .map(|g| g.to_ascii_uppercase())
            .collect();
        let language = logos_syntax::builtin::language();
        let plain = Half::read(&sources, &language, &globals);
        let mut unused_blocks = Vec::new();
        let mut any_native = false;
        let native_sources: Vec<(Option<String>, String)> = sources
            .iter()
            .map(|(n, t)| {
                let v = logos_syntax::native::view(t);
                for b in &v.blocks {
                    if b.native {
                        any_native = true;
                    } else {
                        let label = n
                            .as_ref()
                            .map_or("the model's code".to_owned(), |n| format!("`{n}`"));
                        unused_blocks.push((label, b.line, b.why.clone().unwrap_or_default()));
                    }
                }
                (n.clone(), v.code.into_owned())
            })
            .collect();
        let native = any_native.then(|| Half::read(&native_sources, &language, &globals));
        Program {
            plain,
            native,
            unused_blocks,
            unread,
        }
    }

    /// The halves: the plain one, then the native one when there is one.
    pub fn halves(&self) -> Vec<&Half> {
        std::iter::once(&self.plain)
            .chain(self.native.as_ref())
            .collect()
    }
}

impl Half {
    fn read(sources: &[(Option<String>, String)], language: &Language, globals: &[String]) -> Half {
        let structure = structure_of(sources.iter().map(|(_, t)| t.as_str()));
        let mut files = Vec::new();
        for (name, text) in sources {
            let full = parse_with(
                text,
                &Context {
                    language,
                    structure: &structure,
                    interface_globals: globals,
                },
            );
            let refs = full
                .references
                .into_iter()
                .map(|r| (r.span.start, r.target))
                .collect();
            files.push(File {
                name: name.clone(),
                text: text.clone(),
                root: full.parse.syntax(),
                refs,
                errors: full.parse.errors,
            });
        }
        let mut procs = Vec::new();
        let mut declared = Declared::default();
        for (i, f) in files.iter().enumerate() {
            let Some(sf) = SourceFile::cast(f.root.clone()) else {
                continue;
            };
            for d in sf.declarations() {
                let kw = d.keyword_lower();
                let vars: Vec<Var> = d
                    .names()
                    .iter()
                    .map(|t| Var {
                        name: t.text().to_ascii_lowercase(),
                        comment: comment_beside(t),
                    })
                    .collect();
                match kw.as_str() {
                    "globals" => declared.globals.extend(vars),
                    "turtles-own" => declared.turtles_own.extend(vars),
                    "patches-own" => declared.patches_own.extend(vars),
                    "links-own" => declared.links_own.extend(vars),
                    "breed" | "directed-link-breed" | "undirected-link-breed" => {
                        if let Some(v) = vars.first() {
                            declared.breed_files.entry(v.name.clone()).or_insert(i);
                        }
                    }
                    k if k.ends_with("-own") => {
                        let breed = k.trim_end_matches("-own").to_owned();
                        match declared.breed_owns.iter_mut().find(|(b, _)| *b == breed) {
                            Some((_, v)) => v.extend(vars),
                            None => declared.breed_owns.push((breed, vars)),
                        }
                    }
                    _ => {}
                }
            }
            for p in sf.procedures() {
                let Some(name) = p.name() else { continue };
                let (comment, header_comment, body_comment) = proc_comment(&f.text, p.syntax());
                procs.push(Proc {
                    name: name.text().to_ascii_lowercase(),
                    reporter: p.is_reporter(),
                    args: p
                        .params()
                        .iter()
                        .map(|t| t.text().to_ascii_lowercase())
                        .collect(),
                    file: i,
                    body: p.body(),
                    comment,
                    header_comment,
                    body_comment,
                    node: p.syntax().clone(),
                });
            }
        }
        Half {
            files,
            structure,
            procs,
            declared,
        }
    }

    pub fn proc(&self, lower: &str) -> Option<&Proc> {
        self.procs.iter().find(|p| p.name == lower)
    }

    /// The procedure a byte of file `file` is in.
    pub fn proc_at(&self, file: usize, at: usize) -> Option<&Proc> {
        self.procs
            .iter()
            .find(|p| p.file == file && p.span().contains(&at))
    }

    /// Every reference in the program: file index, byte, target.
    pub fn references(&self) -> impl Iterator<Item = (usize, usize, &Target)> + '_ {
        self.files.iter().enumerate().flat_map(|(i, f)| {
            let mut v: Vec<(usize, usize, &Target)> =
                f.refs.iter().map(|(at, t)| (i, *at, t)).collect();
            v.sort_by_key(|(_, at, _)| *at);
            v
        })
    }

    /// The procedures (lower case, in code order, without repeats) that use primitive `prim`.
    pub fn users_of(&self, prim: &str) -> Vec<String> {
        let mut out: Vec<String> = Vec::new();
        for (f, at, t) in self.references() {
            if matches!(t, Target::Primitive(p) if p == prim)
                && let Some(p) = self.proc_at(f, at)
                && !out.contains(&p.name)
            {
                out.push(p.name.clone());
            }
        }
        out
    }

    /// Whether any code of this half uses primitive `prim`.
    pub fn uses(&self, prim: &str) -> bool {
        self.references()
            .any(|(_, _, t)| matches!(t, Target::Primitive(p) if p == prim))
    }

    /// The breed primitives used, as (pattern, breed upper case).
    pub fn breed_prims(&self) -> BTreeSet<(String, String)> {
        self.references()
            .filter_map(|(_, _, t)| match t {
                Target::BreedPrimitive { pattern, breed } => Some((pattern.clone(), breed.clone())),
                _ => None,
            })
            .collect()
    }

    /// The procedures whose body names `name` (lower case) as a variable or global.
    pub fn names_used(&self) -> BTreeSet<String> {
        self.references()
            .filter_map(|(_, _, t)| match t {
                Target::Global(g) => Some(g.to_ascii_lowercase()),
                Target::AgentVariable { name, .. } => Some(name.to_ascii_lowercase()),
                Target::Procedure(p) => Some(p.to_ascii_lowercase()),
                _ => None,
            })
            .collect()
    }
}

/// The comment on the same line as declaration name `t`, when no other name shares the line.
fn comment_beside(t: &SyntaxToken) -> Option<String> {
    let mut comment = None;
    let mut next = t.next_token();
    while let Some(n) = next {
        match n.kind() {
            SyntaxKind::WHITESPACE if n.text().contains('\n') => break,
            SyntaxKind::WHITESPACE => {}
            SyntaxKind::COMMENT => {
                comment = Some(n.text().trim_start_matches(';').trim().to_owned());
                break;
            }
            SyntaxKind::IDENT => return None,
            _ => break,
        }
        next = n.next_token();
    }
    let mut prev = t.prev_token();
    while let Some(p) = prev {
        match p.kind() {
            SyntaxKind::WHITESPACE if p.text().contains('\n') => break,
            SyntaxKind::IDENT => return None,
            _ => {}
        }
        prev = p.prev_token();
    }
    comment.filter(|c| !c.is_empty())
}

/// A procedure's comments: the comment lines right above its `to` line with the comment on that
/// line, and the comment lines that open its body, each joined with spaces.
fn proc_comment(text: &str, node: &SyntaxNode) -> (String, String, String) {
    let start: usize = node.text_range().start().into();
    let mut body: Vec<String> = Vec::new();
    // Above.
    let before = &text[..start];
    let mut above: Vec<String> = Vec::new();
    for line in before.lines().rev() {
        let t = line.trim();
        match t.strip_prefix(';') {
            // A `@logos:` marker (a native block's end, a code section) isn't the author's
            // comment, and nor is anything above it.
            Some(c) if c.contains("@logos:") => break,
            Some(c) => above.push(c.trim_start_matches(';').trim().to_owned()),
            None => break,
        }
    }
    above.reverse();
    // `before` ends just before `to`; a line that has code before `to` is not a comment block.
    if before
        .rsplit('\n')
        .next()
        .is_some_and(|l| !l.trim().is_empty())
    {
        above.clear();
    }
    let above_text = above;
    let mut own: Vec<String> = Vec::new();
    // On the `to` line, then opening the body: the comments before the body's first code.
    let mut seen_name = false;
    let mut past_header_line = false;
    for el in node.descendants_with_tokens() {
        let Some(tok) = el.as_token() else { continue };
        match tok.kind() {
            SyntaxKind::COMMENT => {
                if seen_name {
                    // A native block's lines are code held as comments, not the author's words.
                    if tok.text().contains("@logos:") {
                        break;
                    }
                    let c = tok.text().trim_start_matches(';').trim().to_owned();
                    if past_header_line {
                        body.push(c);
                    } else {
                        own.push(c);
                    }
                }
            }
            SyntaxKind::WHITESPACE => {
                if seen_name && tok.text().contains('\n') {
                    past_header_line = true;
                }
            }
            _ => {
                let in_header =
                    tok.parent_ancestors().any(|a| {
                        matches!(
                            a.kind(),
                            SyntaxKind::PROCEDURE_NAME | SyntaxKind::PARAM_LIST
                        )
                    }) || matches!(tok.text().to_ascii_lowercase().as_str(), "to" | "to-report")
                        && !seen_name;
                if in_header {
                    seen_name = true;
                } else if seen_name {
                    break;
                }
            }
        }
    }
    let join = |v: Vec<String>| {
        v.into_iter()
            .filter(|c| !c.is_empty() && !c.chars().all(|ch| "-=*#~_".contains(ch)))
            .collect::<Vec<_>>()
            .join(" ")
    };
    (join(above_text), join(own), join(body))
}

/// A node's code as one line: comments left out, runs of white space made one space.
pub fn code_text(node: &SyntaxNode) -> String {
    let mut out = String::new();
    for el in node.descendants_with_tokens() {
        let Some(t) = el.as_token() else { continue };
        match t.kind() {
            SyntaxKind::COMMENT => {}
            SyntaxKind::WHITESPACE => {
                if !out.ends_with(' ') && !out.is_empty() {
                    out.push(' ');
                }
            }
            _ => out.push_str(t.text()),
        }
    }
    out.trim().to_owned()
}

/// Code shortened for a sentence: at most `max` characters, cut at a space, with "…".
pub fn short(code: &str, max: usize) -> String {
    if code.chars().count() <= max {
        return code.to_owned();
    }
    let cut: String = code.chars().take(max).collect();
    let cut = cut.rsplit_once(' ').map_or(cut.as_str(), |(a, _)| a);
    format!("{cut} …")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn comments_beside_declarations_and_procedures() {
        let code = "globals [\n  rate ; per year\n  a b ; shared\n]\n; grows it\n; slowly\nto grow ; patch procedure\n  ; adds rate\n  set rate rate + 1\nend\n";
        let p = Program::read(code, &[], &[]);
        let g = &p.plain.declared.globals;
        assert_eq!(g[0].comment.as_deref(), Some("per year"));
        assert_eq!(g[1].comment, None, "two names share the line");
        let grow = p.plain.proc("grow").unwrap();
        assert_eq!(grow.comment, "grows it slowly");
        assert_eq!(grow.header_comment, "patch procedure");
        assert_eq!(grow.body_comment, "adds rate");
    }

    #[test]
    fn a_native_block_gives_a_second_half() {
        let block = logos_syntax::native::block(
            "landscape",
            "patches-own [ w-sand ]",
            "patches-own [ sand ]",
        );
        let code = format!("{block}to go\nend\n");
        let p = Program::read(&code, &[], &[]);
        let native = p.native.as_ref().unwrap();
        assert_eq!(p.plain.declared.patches_own[0].name, "sand");
        assert_eq!(native.declared.patches_own[0].name, "w-sand");
    }
}

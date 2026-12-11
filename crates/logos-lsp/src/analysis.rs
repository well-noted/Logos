//! What the editor features are computed from: a program's sources (the model's code and its
//! `__includes` files), parsed with the primitive table, and an index of where each name is
//! defined. Everything here works on byte offsets in a source's code; the server converts
//! to and from editor positions.

use std::ops::Range;
use std::sync::Arc;

use logos_syntax::{
    Context, FullParse, Language, LocalKind, Owner, Parse, SourceFile, Structure, SyntaxError,
    SyntaxKind, Target, lexer::is_identifier_char, parse, parse_with, segments,
};

/// One source of a program.
#[derive(Debug, Clone)]
pub struct Source {
    /// How the editor names it (its URI), or a path.
    pub name: String,
    pub code: String,
}

/// A place in a program: a source (index into the sources) and a byte range in its code.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Loc {
    pub source: usize,
    pub range: Range<usize>,
}

/// What a name means, for finding its definition and its uses: two names refer to the same
/// thing exactly when their keys are equal.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub enum Key {
    Procedure(String),
    Global(String),
    /// An agent variable: `TURTLE`, `PATCH`, `LINK` or a breed's plural name, and the name.
    Variable(String, String),
    /// A local, by the source and offset where it is defined.
    Local(usize, usize),
    /// A breed, by its plural name; its primitives (`create-<breeds>`) refer to it.
    Breed(String),
}

impl Key {
    fn of(target: &Target, source: usize) -> Option<Key> {
        Some(match target {
            Target::Procedure(n) => Key::Procedure(n.clone()),
            Target::Global(n) => Key::Global(n.clone()),
            Target::AgentVariable { owner, name } => {
                let owner = match owner {
                    Owner::Turtle | Owner::TurtleOrLink => "TURTLE".to_owned(),
                    Owner::Patch => "PATCH".to_owned(),
                    Owner::Link => "LINK".to_owned(),
                    Owner::Breed(b) => b.clone(),
                };
                Key::Variable(owner, name.clone())
            }
            Target::Local { definition, .. } => Key::Local(source, definition.start),
            Target::BreedPrimitive { breed, .. } => Key::Breed(breed.clone()),
            Target::Primitive(_) | Target::Constant => return None,
        })
    }
}

/// An outline entry.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Symbol {
    pub name: String,
    pub kind: SymbolKind,
    /// The whole declaration or procedure.
    pub range: Range<usize>,
    /// The name.
    pub name_range: Range<usize>,
    pub detail: Option<String>,
    /// For a declaration, each name in its list (as written) and its range.
    pub names: Vec<(String, Range<usize>)>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SymbolKind {
    Command,
    Reporter,
    Global,
    Breed,
    Variable,
    Extension,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CompletionKind {
    Keyword,
    Command,
    Reporter,
    Variable,
    Constant,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Completion {
    pub label: String,
    pub kind: CompletionKind,
    pub detail: Option<String>,
}

/// A definition site.
#[derive(Debug, Clone)]
struct Def {
    key: Key,
    loc: Loc,
}

enum Parsed {
    Full(FullParse),
    Structure(Parse),
}

impl Parsed {
    fn parse(&self) -> &Parse {
        match self {
            Parsed::Full(f) => &f.parse,
            Parsed::Structure(p) => p,
        }
    }
}

pub struct Analysis {
    pub sources: Vec<Source>,
    pub structure: Structure,
    pub interface_globals: Vec<String>,
    language: Option<Arc<Language>>,
    parsed: Vec<Parsed>,
    defs: Vec<Def>,
}

impl Analysis {
    /// Parses a program. Without a primitive table, only the structure (declarations and
    /// procedures) is parsed, and features that need to know what names in procedure bodies
    /// refer to find nothing.
    pub fn new(
        sources: Vec<Source>,
        interface_globals: Vec<String>,
        language: Option<Arc<Language>>,
    ) -> Analysis {
        let structure = logos_syntax::structure_of(sources.iter().map(|s| s.code.as_str()));
        let parsed: Vec<Parsed> = sources
            .iter()
            .map(|s| match &language {
                Some(lang) => Parsed::Full(parse_with(
                    &s.code,
                    &Context {
                        language: lang,
                        structure: &structure,
                        interface_globals: &interface_globals,
                    },
                )),
                None => Parsed::Structure(parse(&s.code)),
            })
            .collect();
        let mut a = Analysis {
            sources,
            structure,
            interface_globals,
            language,
            parsed,
            defs: Vec::new(),
        };
        a.index_definitions();
        a
    }

    fn file(&self, source: usize) -> SourceFile {
        self.parsed[source].parse().source_file()
    }

    fn index_definitions(&mut self) {
        let mut defs = Vec::new();
        for i in 0..self.sources.len() {
            let file = self.file(i);
            for d in file.declarations() {
                let kw = d.keyword_lower();
                let names = d.names();
                let upper = |t: &logos_syntax::SyntaxToken| t.text().to_ascii_uppercase();
                let range = |t: &logos_syntax::SyntaxToken| -> Range<usize> {
                    t.text_range().start().into()..t.text_range().end().into()
                };
                for (n, t) in names.iter().enumerate() {
                    let key = match kw.as_str() {
                        "globals" => Key::Global(upper(t)),
                        "turtles-own" => Key::Variable("TURTLE".into(), upper(t)),
                        "patches-own" => Key::Variable("PATCH".into(), upper(t)),
                        "links-own" => Key::Variable("LINK".into(), upper(t)),
                        "breed" | "directed-link-breed" | "undirected-link-breed" => {
                            Key::Breed(upper(&names[0]))
                        }
                        "extensions" | "__includes" => continue,
                        k => {
                            Key::Variable(k.trim_end_matches("-own").to_ascii_uppercase(), upper(t))
                        }
                    };
                    let _ = n;
                    defs.push(Def {
                        key,
                        loc: Loc {
                            source: i,
                            range: range(t),
                        },
                    });
                }
            }
            for p in file.procedures() {
                if let (Some(name), Some(range)) = (p.name(), p.name_span()) {
                    defs.push(Def {
                        key: Key::Procedure(name.text().to_ascii_uppercase()),
                        loc: Loc { source: i, range },
                    });
                }
            }
            if let Parsed::Full(f) = &self.parsed[i] {
                for l in &f.locals {
                    defs.push(Def {
                        key: Key::Local(i, l.span.start),
                        loc: Loc {
                            source: i,
                            range: l.span.clone(),
                        },
                    });
                }
            }
        }
        self.defs = defs;
    }

    /// The parser's syntax errors in a source.
    pub fn syntax_errors(&self, source: usize) -> &[SyntaxError] {
        &self.parsed[source].parse().errors
    }

    /// What the name at `offset` means: a use or a definition.
    pub fn key_at(&self, source: usize, offset: usize) -> Option<Key> {
        if let Parsed::Full(f) = &self.parsed[source]
            && let Some(r) = f
                .references
                .iter()
                .find(|r| r.span.start <= offset && offset <= r.span.end)
        {
            return Key::of(&r.target, source);
        }
        self.defs
            .iter()
            .find(|d| {
                d.loc.source == source && d.loc.range.start <= offset && offset <= d.loc.range.end
            })
            .map(|d| d.key.clone())
    }

    /// Everything the program defines with this name (any case): procedures, globals, breeds
    /// and agent variables, each once. Locals are left out, since a local's name says nothing
    /// without its place.
    pub fn keys_named(&self, name: &str) -> Vec<Key> {
        let upper = name.to_ascii_uppercase();
        let mut out: Vec<Key> = Vec::new();
        for d in &self.defs {
            let matches = match &d.key {
                Key::Procedure(n) | Key::Global(n) | Key::Breed(n) | Key::Variable(_, n) => {
                    *n == upper
                }
                Key::Local(..) => false,
            };
            if matches && !out.contains(&d.key) {
                out.push(d.key.clone());
            }
        }
        out
    }

    pub fn definitions(&self, key: &Key) -> Vec<Loc> {
        self.defs
            .iter()
            .filter(|d| d.key == *key)
            .map(|d| d.loc.clone())
            .collect()
    }

    /// Where the name at `offset` is defined.
    pub fn definition(&self, source: usize, offset: usize) -> Vec<Loc> {
        self.key_at(source, offset)
            .map(|k| self.definitions(&k))
            .unwrap_or_default()
    }

    /// Every use of the name at `offset`, and its definitions if asked.
    pub fn references(&self, source: usize, offset: usize, with_definitions: bool) -> Vec<Loc> {
        let Some(key) = self.key_at(source, offset) else {
            return Vec::new();
        };
        self.uses(&key, with_definitions)
    }

    /// Every use of `key` in the program, and its definitions if asked, in source order.
    pub fn uses(&self, key: &Key, with_definitions: bool) -> Vec<Loc> {
        let mut out = Vec::new();
        for (i, p) in self.parsed.iter().enumerate() {
            if let Parsed::Full(f) = p {
                for r in &f.references {
                    if Key::of(&r.target, i).as_ref() == Some(key) {
                        out.push(Loc {
                            source: i,
                            range: r.span.clone(),
                        });
                    }
                }
            }
        }
        if with_definitions {
            out.extend(self.definitions(key));
        }
        out.sort_by_key(|l| (l.source, l.range.start));
        out.dedup();
        out
    }

    /// Declarations and procedures of a source, in order.
    pub fn outline(&self, source: usize) -> Vec<Symbol> {
        let file = self.file(source);
        let mut out = Vec::new();
        for d in file.declarations() {
            let kw = d.keyword_lower();
            let kind = match kw.as_str() {
                "globals" => SymbolKind::Global,
                "breed" | "directed-link-breed" | "undirected-link-breed" => SymbolKind::Breed,
                "extensions" | "__includes" => SymbolKind::Extension,
                _ => SymbolKind::Variable,
            };
            let names: Vec<(String, Range<usize>)> = d
                .names()
                .iter()
                .map(|t| {
                    let r = t.text_range();
                    (t.text().to_owned(), r.start().into()..r.end().into())
                })
                .collect();
            let kw_token = d.keyword();
            out.push(Symbol {
                name: kw_token.text().to_owned(),
                kind,
                range: d.span(),
                name_range: kw_token.text_range().start().into()
                    ..kw_token.text_range().end().into(),
                detail: Some(
                    names
                        .iter()
                        .map(|(n, _)| n.as_str())
                        .collect::<Vec<_>>()
                        .join(" "),
                ),
                names,
            });
        }
        for p in file.procedures() {
            let (Some(name), Some(name_range)) = (p.name(), p.name_span()) else {
                continue;
            };
            let params: Vec<String> = p.params().iter().map(|t| t.text().to_owned()).collect();
            out.push(Symbol {
                name: name.text().to_owned(),
                kind: if p.is_reporter() {
                    SymbolKind::Reporter
                } else {
                    SymbolKind::Command
                },
                range: p.span(),
                name_range,
                detail: (!params.is_empty()).then(|| format!("[{}]", params.join(" "))),
                names: Vec::new(),
            });
        }
        out.sort_by_key(|s| s.range.start);
        out
    }

    /// What each reporter procedure of a source returns, by its name in upper case, where
    /// that can be told: every `report` in it reports a literal, a primitive whose return type
    /// the primitive table gives, or a call to a reporter procedure whose type can be told, and
    /// all of them agree. Without a primitive table, only literals count, and only where the
    /// literal is the last thing in its block. Type names are NetLogo's (`TypeNames.name`):
    /// the primitive table's for primitives, and `number`, `string`, `list` and `TRUE/FALSE`
    /// for literals.
    pub fn report_types(&self, source: usize) -> std::collections::HashMap<String, String> {
        let mut known = std::collections::HashMap::new();
        let file = self.file(source);
        for p in file.procedures() {
            if p.is_reporter()
                && let Some(name) = p.name()
            {
                let upper = name.text().to_ascii_uppercase();
                if let Some(t) = self.report_type(&upper, &mut Vec::new()) {
                    known.insert(upper, t);
                }
            }
        }
        known
    }

    /// The return type of the reporter procedure `upper`; `seen` holds the procedures being
    /// worked out, so that recursion gives no answer instead of looping.
    fn report_type(&self, upper: &str, seen: &mut Vec<String>) -> Option<String> {
        if seen.iter().any(|s| s == upper) {
            return None;
        }
        let (source, p) = (0..self.sources.len()).find_map(|i| {
            self.file(i)
                .procedures()
                .find(|p| {
                    p.is_reporter()
                        && p.name()
                            .is_some_and(|n| n.text().eq_ignore_ascii_case(upper))
                })
                .map(|p| (i, p))
        })?;
        let span = p.span();
        let parsed = &self.parsed[source];
        // A body with errors may be missing some of its `report`s.
        if parsed
            .parse()
            .errors
            .iter()
            .any(|e| span.start <= e.span.start && e.span.start < span.end)
        {
            return None;
        }
        let body = p.body()?;
        seen.push(upper.to_owned());
        let mut types = body
            .descendants_with_tokens()
            .filter_map(|e| e.into_token())
            .filter(|t| t.kind() == SyntaxKind::IDENT && t.text().eq_ignore_ascii_case("report"))
            .map(|t| match parsed {
                Parsed::Full(f) => {
                    // `report` heads a statement whose argument is the next node.
                    let statement = t.parent().filter(|n| n.kind() == SyntaxKind::STATEMENT);
                    let reported = statement.and_then(|n| n.children().next());
                    reported.and_then(|n| self.expression_type(f, &n, seen))
                }
                Parsed::Structure(_) => literal_after(&t),
            })
            .collect::<Vec<_>>()
            .into_iter();
        seen.pop();
        let first = types.next()??;
        types.all(|t| t.as_ref() == Some(&first)).then_some(first)
    }

    /// The type of a reported expression in a full parse, if it can be told.
    fn expression_type(
        &self,
        f: &FullParse,
        node: &logos_syntax::SyntaxNode,
        seen: &mut Vec<String>,
    ) -> Option<String> {
        let lang = self.language.as_deref()?;
        match node.kind() {
            SyntaxKind::LITERAL => literal_type(&node.first_token()?),
            SyntaxKind::LITERAL_LIST => Some("list".into()),
            SyntaxKind::PARENS => node
                .children()
                .next()
                .and_then(|n| self.expression_type(f, &n, seen)),
            SyntaxKind::REPORTER_APP => {
                // The reporter's name is its node's own name token; an infix reporter's left
                // argument is a child node before it.
                let head = node
                    .children_with_tokens()
                    .filter_map(|e| e.into_token())
                    .find(|t| t.kind() == SyntaxKind::IDENT)?;
                let start: usize = head.text_range().start().into();
                let r = f.references.iter().find(|r| r.span.start == start)?;
                let returns = match &r.target {
                    Target::Primitive(n) => lang.returns.get(n)?,
                    Target::BreedPrimitive { pattern, .. } => lang.returns.get(pattern)?,
                    Target::Procedure(n) => return self.report_type(n, seen),
                    _ => return None,
                };
                // `anything` says nothing.
                (returns.mask != lang.masks.wildcard).then(|| returns.name.clone())
            }
            _ => None,
        }
    }

    /// A description of the name at `offset`.
    pub fn hover(&self, source: usize, offset: usize) -> Option<(Range<usize>, String)> {
        let Parsed::Full(f) = &self.parsed[source] else {
            return None;
        };
        let r = f
            .references
            .iter()
            .find(|r| r.span.start <= offset && offset <= r.span.end)?;
        let lang = self.language.as_deref()?;
        let text = match &r.target {
            Target::Primitive(n) => lang.signatures.get(n).cloned().unwrap_or_else(|| n.clone()),
            Target::BreedPrimitive { pattern, breed } => format!(
                "{} (breed {})",
                lang.signatures
                    .get(pattern)
                    .cloned()
                    .unwrap_or_else(|| pattern.clone()),
                breed.to_ascii_lowercase()
            ),
            Target::Procedure(n) => {
                let p = self.structure.procedures.iter().find(|p| p.0 == *n)?;
                let params: Vec<String> = p.2.iter().map(|a| a.to_ascii_lowercase()).collect();
                format!(
                    "{} {}{}",
                    if p.1 { "to-report" } else { "to" },
                    n.to_ascii_lowercase(),
                    if params.is_empty() {
                        String::new()
                    } else {
                        format!(" [{}]", params.join(" "))
                    }
                )
            }
            Target::Global(n) => {
                if self.interface_globals.contains(n) {
                    format!("global {} (interface)", n.to_ascii_lowercase())
                } else {
                    format!("global {}", n.to_ascii_lowercase())
                }
            }
            Target::AgentVariable { owner, name } => {
                let who = match owner {
                    Owner::Turtle => "turtle".to_owned(),
                    Owner::Patch => "patch".to_owned(),
                    Owner::Link => "link".to_owned(),
                    Owner::TurtleOrLink => "turtle or link".to_owned(),
                    Owner::Breed(b) => b.to_ascii_lowercase(),
                };
                format!("{who} variable {}", name.to_ascii_lowercase())
            }
            Target::Local { name, .. } => {
                let kind = f
                    .locals
                    .iter()
                    .find(|l| l.name == *name)
                    .map(|l| match l.kind {
                        LocalKind::Parameter => "parameter",
                        LocalKind::Let => "local variable",
                        LocalKind::AnonymousArgument => "anonymous procedure argument",
                    })
                    .unwrap_or("local variable");
                format!("{kind} {}", name.to_ascii_lowercase())
            }
            Target::Constant => "constant".to_owned(),
        };
        Some((r.span.clone(), text))
    }

    /// Names that can be written at `offset`, starting with what is already typed there.
    pub fn completions(&self, source: usize, offset: usize) -> Vec<Completion> {
        let code = &self.sources[source].code;
        let offset = offset.min(code.len());
        let mut start = offset;
        while let Some(c) = code[..start].chars().next_back() {
            if !is_identifier_char(c) {
                break;
            }
            start -= c.len_utf8();
        }
        let prefix = code[start..offset].to_ascii_lowercase();
        let mut out: Vec<Completion> = Vec::new();
        let mut add = |label: String, kind: CompletionKind, detail: Option<String>| {
            if label.to_ascii_lowercase().starts_with(&prefix) {
                out.push(Completion {
                    label,
                    kind,
                    detail,
                });
            }
        };
        let lower = |s: &str| s.to_ascii_lowercase();
        if let Some(lang) = self.language.as_deref() {
            for (n, _) in lang.commands.iter().chain(&lang.extension_commands) {
                add(
                    n.clone(),
                    CompletionKind::Command,
                    lang.signatures.get(n).cloned(),
                );
            }
            for (n, _) in lang.reporters.iter().chain(&lang.extension_reporters) {
                add(
                    n.clone(),
                    CompletionKind::Reporter,
                    lang.signatures.get(n).cloned(),
                );
            }
            for n in &lang.constants {
                add(n.clone(), CompletionKind::Constant, None);
            }
            for n in lang
                .turtle_variables
                .iter()
                .chain(&lang.patch_variables)
                .chain(&lang.link_variables)
            {
                add(n.clone(), CompletionKind::Variable, None);
            }
            for b in &self.structure.breeds {
                let plural = lower(&b.name);
                let singular = b.singular.as_deref().map(lower).unwrap_or_default();
                for p in &lang.breed_primitives {
                    let fits = match p.breed_kind {
                        logos_protocol::BreedKind::Turtle => !b.is_link,
                        logos_protocol::BreedKind::DirectedLink => b.is_link && b.directed,
                        logos_protocol::BreedKind::UndirectedLink => b.is_link && !b.directed,
                    };
                    if fits {
                        let name = p
                            .pattern
                            .replace("<breeds>", &plural)
                            .replace("<breed>", &singular);
                        let kind = if p.command {
                            CompletionKind::Command
                        } else {
                            CompletionKind::Reporter
                        };
                        add(name, kind, lang.signatures.get(&p.pattern).cloned());
                    }
                }
            }
            for k in ["to", "to-report", "end"] {
                add(k.to_owned(), CompletionKind::Keyword, None);
            }
        }
        for (name, reporter, params) in &self.structure.procedures {
            let detail = format!(
                "{} {}{}",
                if *reporter { "to-report" } else { "to" },
                lower(name),
                if params.is_empty() {
                    String::new()
                } else {
                    format!(
                        " [{}]",
                        params
                            .iter()
                            .map(|p| lower(p))
                            .collect::<Vec<_>>()
                            .join(" ")
                    )
                }
            );
            let kind = if *reporter {
                CompletionKind::Reporter
            } else {
                CompletionKind::Command
            };
            add(lower(name), kind, Some(detail));
        }
        let s = &self.structure;
        for g in s.globals.iter().chain(&self.interface_globals) {
            add(lower(g), CompletionKind::Variable, Some("global".into()));
        }
        for v in s
            .turtles_own
            .iter()
            .chain(&s.patches_own)
            .chain(&s.links_own)
        {
            add(lower(v), CompletionKind::Variable, None);
        }
        for b in &s.breeds {
            for v in &b.owns {
                add(lower(v), CompletionKind::Variable, Some(lower(&b.name)));
            }
        }
        // Locals defined earlier in the same procedure.
        if let Parsed::Full(f) = &self.parsed[source] {
            let file = self.file(source);
            if let Some(p) = file.procedures().find(|p| {
                let r = p.span();
                r.start <= offset && offset <= r.end
            }) {
                let r = p.span();
                for l in &f.locals {
                    if l.span.start >= r.start && l.span.end <= offset {
                        add(
                            lower(&l.name),
                            CompletionKind::Variable,
                            Some("local".into()),
                        );
                    }
                }
            }
        }
        out.sort_by(|a, b| a.label.cmp(&b.label));
        out.dedup_by(|a, b| a.label == b.label);
        out
    }

    /// The range of the name at `offset` if it can be renamed: a procedure, a global or agent
    /// variable declared in the code, or a local. The error says why not.
    pub fn prepare_rename(&self, source: usize, offset: usize) -> Result<Range<usize>, String> {
        let key = self
            .key_at(source, offset)
            .ok_or("there is no procedure or variable name here")?;
        self.check_renamable(&key)?;
        self.name_range_at(source, offset)
            .ok_or_else(|| "there is no procedure or variable name here".to_owned())
    }

    fn name_range_at(&self, source: usize, offset: usize) -> Option<Range<usize>> {
        if let Parsed::Full(f) = &self.parsed[source]
            && let Some(r) = f
                .references
                .iter()
                .find(|r| r.span.start <= offset && offset <= r.span.end)
        {
            return Some(r.span.clone());
        }
        self.defs
            .iter()
            .find(|d| {
                d.loc.source == source && d.loc.range.start <= offset && offset <= d.loc.range.end
            })
            .map(|d| d.loc.range.clone())
    }

    fn check_renamable(&self, key: &Key) -> Result<(), String> {
        if self.language.is_none() {
            return Err("the NetLogo primitive table isn't loaded yet".into());
        }
        match key {
            Key::Breed(_) => return Err("renaming breeds isn't supported".into()),
            Key::Global(n) if self.interface_globals.contains(n) => {
                return Err(format!(
                    "{} is defined by an interface widget",
                    n.to_ascii_lowercase()
                ));
            }
            Key::Variable(_, n) => {
                let owners: Vec<&Def> = self
                    .defs
                    .iter()
                    .filter(|d| matches!(&d.key, Key::Variable(_, m) if m == n))
                    .collect();
                let distinct: std::collections::HashSet<&Key> =
                    owners.iter().map(|d| &d.key).collect();
                if distinct.len() > 1 {
                    return Err(format!(
                        "{} is declared for more than one kind of agent",
                        n.to_ascii_lowercase()
                    ));
                }
            }
            _ => {}
        }
        if self.definitions(key).is_empty() {
            return Err("this name is built into NetLogo".into());
        }
        Ok(())
    }

    /// The edits that rename what the name at `offset` refers to: every use and definition,
    /// in all sources. Fails if the name can't be renamed or `new_name` isn't a name NetLogo
    /// would accept there. Uses in strings (`run "go"`) are not changed; uses in a model's
    /// widgets and experiments are found with [`Analysis::uses_in_snippet`].
    pub fn rename(&self, source: usize, offset: usize, new_name: &str) -> Result<Vec<Loc>, String> {
        let key = self
            .key_at(source, offset)
            .ok_or("there is no procedure or variable name here")?;
        self.check_renamable(&key)?;
        let (tokens, errors) = logos_syntax::lex(new_name);
        if !errors.is_empty()
            || tokens.len() != 1
            || tokens[0].kind != SyntaxKind::IDENT
            || new_name.is_empty()
        {
            return Err(format!("{new_name:?} isn't a valid NetLogo name"));
        }
        if new_name.contains(['<', '>', '&']) {
            return Err(format!(
                "{new_name} has <, > or &, which Logos can't yet write into a model file"
            ));
        }
        let new_upper = new_name.to_ascii_uppercase();
        let old_upper = match &key {
            Key::Procedure(n) | Key::Global(n) | Key::Variable(_, n) | Key::Breed(n) => n.clone(),
            Key::Local(src, start) => {
                let Parsed::Full(f) = &self.parsed[*src] else {
                    return Err("this name is built into NetLogo".into());
                };
                f.locals
                    .iter()
                    .find(|l| l.span.start == *start)
                    .map(|l| l.name.clone())
                    .unwrap_or_default()
            }
        };
        if new_upper != old_upper && self.name_in_use(&new_upper, &key) {
            return Err(format!(
                "{new_name} is already used in this program or by NetLogo"
            ));
        }
        Ok(self.uses(&key, true))
    }

    /// Where `key` is used in a piece of code kept outside the code section: a button's
    /// commands, a monitor's reporter, a plot's or BehaviorSpace experiment's commands. The
    /// piece is parsed as the body of a command procedure, or as a reported expression when
    /// `reporter` is true. Byte ranges are in `snippet`.
    pub fn uses_in_snippet(&self, snippet: &str, reporter: bool, key: &Key) -> Vec<Range<usize>> {
        let Some(lang) = self.language.as_deref() else {
            return Vec::new();
        };
        let (prefix, suffix) = if reporter {
            ("to-report __logos-snippet report (\n", "\n)\nend\n")
        } else {
            ("to __logos-snippet\n", "\nend\n")
        };
        let code = format!("{prefix}{snippet}{suffix}");
        let f = parse_with(
            &code,
            &Context {
                language: lang,
                structure: &self.structure,
                interface_globals: &self.interface_globals,
            },
        );
        let end = prefix.len() + snippet.len();
        f.references
            .iter()
            .filter(|r| r.span.start >= prefix.len() && r.span.end <= end)
            .filter(|r| Key::of(&r.target, usize::MAX).as_ref() == Some(key))
            .map(|r| r.span.start - prefix.len()..r.span.end - prefix.len())
            .collect()
    }

    /// True if `name` (upper case) means something where `key` is defined: a primitive,
    /// keyword, constant, built-in or declared variable, breed or breed primitive, procedure,
    /// or a local that would clash with it.
    fn name_in_use(&self, name: &str, key: &Key) -> bool {
        let lower = name.to_ascii_lowercase();
        if let Some(lang) = self.language.as_deref() {
            if lang.is_keyword(&lower)
                || lang.constants.contains(&lower)
                || lang.commands.contains_key(&lower)
                || lang.reporters.contains_key(&lower)
                || lang.extension_commands.contains_key(&lower)
                || lang.extension_reporters.contains_key(&lower)
                || lang
                    .turtle_variables
                    .iter()
                    .chain(&lang.patch_variables)
                    .chain(&lang.link_variables)
                    .chain(&lang.observer_variables)
                    .any(|v| v.eq_ignore_ascii_case(name))
            {
                return true;
            }
            for b in &self.structure.breeds {
                let singular = b.singular.as_deref().unwrap_or_default();
                for p in &lang.breed_primitives {
                    let n = p
                        .pattern
                        .replace("<breeds>", &b.name.to_ascii_lowercase())
                        .replace("<breed>", &singular.to_ascii_lowercase());
                    if n == lower {
                        return true;
                    }
                }
            }
        }
        let s = &self.structure;
        let declared = s
            .globals
            .iter()
            .chain(&self.interface_globals)
            .chain(&s.turtles_own)
            .chain(&s.patches_own)
            .chain(&s.links_own)
            .chain(s.breeds.iter().flat_map(|b| b.owns.iter()))
            .chain(s.breeds.iter().map(|b| &b.name))
            .chain(s.breeds.iter().filter_map(|b| b.singular.as_ref()))
            .chain(s.procedures.iter().map(|p| &p.0))
            .any(|n| n == name);
        if declared {
            return true;
        }
        // Locals: for a local, those in the same procedure; for anything else, all of them,
        // since a procedure or global can't share a name with any local.
        let scope = match key {
            Key::Local(src, start) => {
                let file = self.file(*src);
                file.procedures()
                    .map(|p| p.span())
                    .find(|r| r.start <= *start && *start < r.end)
                    .map(|r| (*src, r))
            }
            _ => None,
        };
        self.parsed.iter().enumerate().any(|(i, p)| match p {
            Parsed::Full(f) => f.locals.iter().any(|l| {
                l.name == name
                    && scope.as_ref().is_none_or(|(src, r)| {
                        i == *src && r.start <= l.span.start && l.span.start < r.end
                    })
            }),
            Parsed::Structure(_) => false,
        })
    }

    /// Ranges to grow a selection through, smallest first: the part of a hyphenated or
    /// camel-case name the cursor is in, the whole name, then each enclosing node.
    #[allow(clippy::single_range_in_vec_init)]
    pub fn selection_ranges(&self, source: usize, offset: usize) -> Vec<Range<usize>> {
        let root = self.parsed[source].parse().syntax();
        let code_len = self.sources[source].code.len();
        let offset = offset.min(code_len);
        let mut out: Vec<Range<usize>> = Vec::new();
        let token = root
            .token_at_offset((offset as u32).into())
            .right_biased()
            .filter(|t| !t.kind().is_trivia())
            .or_else(|| root.token_at_offset((offset as u32).into()).left_biased());
        let Some(token) = token else {
            return vec![0..code_len];
        };
        let tstart: usize = token.text_range().start().into();
        let tend: usize = token.text_range().end().into();
        if token.kind() == SyntaxKind::IDENT {
            for seg in segments(token.text()) {
                let r = tstart + seg.start..tstart + seg.end;
                if r.start <= offset && offset <= r.end && r != (tstart..tend) {
                    out.push(r);
                    break;
                }
            }
        }
        out.push(tstart..tend);
        let mut node = token.parent();
        while let Some(n) = node {
            let r: Range<usize> = n.text_range().start().into()..n.text_range().end().into();
            if out.last().is_none_or(|l| *l != r) {
                out.push(r);
            }
            node = n.parent();
        }
        out
    }
}

/// The type of a number, string or `true`/`false` token.
fn literal_type(t: &logos_syntax::SyntaxToken) -> Option<String> {
    match t.kind() {
        SyntaxKind::NUMBER => Some("number".into()),
        SyntaxKind::STRING => Some("string".into()),
        SyntaxKind::IDENT
            if t.text().eq_ignore_ascii_case("true") || t.text().eq_ignore_ascii_case("false") =>
        {
            Some("TRUE/FALSE".into())
        }
        _ => None,
    }
}

/// Without a primitive table: the type of the literal after `report`, when nothing follows it
/// in its block (anything after it could be an infix reporter such as `+`).
fn literal_after(report: &logos_syntax::SyntaxToken) -> Option<String> {
    // The next sibling that isn't whitespace or a comment.
    let after = |mut e: Option<logos_syntax::SyntaxElement>| {
        while let Some(x) = e.as_ref().filter(|x| x.kind().is_trivia()) {
            e = x.next_sibling_or_token();
        }
        e
    };
    let value = after(report.next_sibling_or_token())?;
    let ty = match (value.as_token(), value.as_node()) {
        (Some(t), _) => literal_type(t)?,
        // A bracket group of literals only is a list.
        (_, Some(n))
            if n.kind() == SyntaxKind::BRACKET_GROUP
                && n.descendants_with_tokens().all(|e| {
                    e.kind().is_trivia()
                        || matches!(
                            e.kind(),
                            SyntaxKind::BRACKET_GROUP
                                | SyntaxKind::L_BRACKET
                                | SyntaxKind::R_BRACKET
                                | SyntaxKind::NUMBER
                                | SyntaxKind::STRING
                        )
                        || e.as_token().is_some_and(|t| literal_type(t).is_some())
                }) =>
        {
            "list".into()
        }
        _ => return None,
    };
    match after(value.next_sibling_or_token()) {
        None => Some(ty),
        Some(e) if matches!(e.kind(), SyntaxKind::R_BRACKET | SyntaxKind::R_PAREN) => Some(ty),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const CODE: &str = "globals [total]\nbreed [frogs frog]\nfrogs-own [age]\n\
to setup\n  create-frogs 3 [ set age 0 ]\n  set total count frogs\nend\n\
to-report older [n]\n  report n + 1\nend\n";

    #[test]
    fn outline_and_structure_without_a_table() {
        let a = Analysis::new(
            vec![Source {
                name: "m".into(),
                code: CODE.into(),
            }],
            vec![],
            None,
        );
        let names: Vec<(String, SymbolKind)> =
            a.outline(0).into_iter().map(|s| (s.name, s.kind)).collect();
        assert_eq!(
            names,
            vec![
                ("globals".into(), SymbolKind::Global),
                ("breed".into(), SymbolKind::Breed),
                ("frogs-own".into(), SymbolKind::Variable),
                ("setup".into(), SymbolKind::Command),
                ("older".into(), SymbolKind::Reporter),
            ]
        );
        // On a definition, the definition is found without a table.
        let at = CODE.find("older").unwrap() + 1;
        let d = a.definition(0, at);
        assert_eq!(&CODE[d[0].range.clone()], "older");
        // Selection grows from a word part to the name to the procedure.
        let at = CODE.find("frogs-own").unwrap() + 1;
        let sel = a.selection_ranges(0, at);
        assert_eq!(&CODE[sel[0].clone()], "frogs");
        assert_eq!(&CODE[sel[1].clone()], "frogs-own");
        let completions: Vec<String> = a
            .completions(0, CODE.find("count").unwrap() + 2)
            .into_iter()
            .map(|c| c.label)
            .collect();
        assert!(completions.is_empty(), "{completions:?}");
    }

    fn report_types_of(code: &str, language: Option<Arc<Language>>) -> Vec<(String, String)> {
        let a = Analysis::new(
            vec![Source {
                name: "m".into(),
                code: code.into(),
            }],
            vec![],
            language,
        );
        let mut t: Vec<_> = a.report_types(0).into_iter().collect();
        t.sort();
        t
    }

    fn pairs(p: &[(&str, &str)]) -> Vec<(String, String)> {
        p.iter()
            .map(|(a, b)| (a.to_string(), b.to_string()))
            .collect()
    }

    #[test]
    fn report_types_from_literals_without_a_table() {
        let code = "to-report a report 5 end\n\
            to-report b [x] report 5 + x end\n\
            to-report c report [1 \"a\" [true]] end\n\
            to-report d [x] ifelse x [ report true ] [ report false ] end\n\
            to-report e report \"s\" end\n\
            to-report f [x] ifelse x [ report 1 ] [ report \"one\" ] end\n\
            to-report g [x] report x end\n\
            to-report h report [ [x] -> x ] end\n\
            to go end\n";
        assert_eq!(
            report_types_of(code, None),
            pairs(&[
                ("A", "number"),
                ("C", "list"),
                ("D", "TRUE/FALSE"),
                ("E", "string")
            ])
        );
    }

    /// A small primitive table with made-up masks.
    fn table() -> Arc<Language> {
        let ty = |name: &str, mask: u32| serde_json::json!({"name": name, "mask": mask});
        let prim = |name: &str,
                    kind: &str,
                    left: serde_json::Value,
                    args: Vec<serde_json::Value>,
                    returns: serde_json::Value,
                    precedence: i32| {
            let n = args.len();
            serde_json::json!({
                "name": name, "kind": kind, "left": left, "args": args, "returns": returns,
                "defaultArgCount": n, "minimumArgCount": n, "variadic": false,
                "precedence": precedence, "isRightAssociative": false, "agentClass": "OTPL",
                "blockAgentClass": null, "introducesContext": false, "canBeConcise": false,
                "extension": null
            })
        };
        let (number, boolean, agentset, wildcard) = (1, 2, 16, 0xff);
        let null = serde_json::Value::Null;
        let t: logos_protocol::PrimitivesResult = serde_json::from_value(serde_json::json!({
            "netlogoVersion": "test",
            "primitives": [
                prim("report", "command", null.clone(), vec![ty("anything", wildcard)], null.clone(), 0),
                prim("+", "reporter", ty("number", number), vec![ty("number", number)], ty("number", number), 7),
                prim(">", "reporter", ty("number", number), vec![ty("number", number)], ty("TRUE/FALSE", boolean), 6),
                prim("count", "reporter", null.clone(), vec![ty("agentset", agentset)], ty("number", number), 10),
                prim("turtles", "reporter", null.clone(), vec![], ty("agentset", agentset), 10),
                prim("one-of", "reporter", null.clone(), vec![ty("anything", wildcard)], ty("anything", wildcard), 10),
            ],
            "constants": [{"name": "true", "value": true}, {"name": "false", "value": false}],
            "keywords": ["to", "to-report", "end", "globals"],
            "typeMasks": {
                "number": number, "list": 8, "command": 0x100, "reporter": 0x200,
                "reference": 0x400, "commandBlock": 0x800, "reporterBlock": 0x1000,
                "repeatable": 0x2000, "optional": 0x4000, "codeBlock": 0x8000,
                "symbol": 0x10000, "wildcard": wildcard, "commandPrecedence": 0,
                "normalPrecedence": 10
            }
        }))
        .unwrap();
        Arc::new(Language::from_table(&t).unwrap())
    }

    #[test]
    fn report_types_from_the_primitive_table() {
        let code = "to-report n report count turtles + 1 end\n\
            to-report b report 1 > 2 end\n\
            to-report s report \"x\" end\n\
            to-report m report (n) end\n\
            to-report a report one-of turtles end\n\
            to-report l [x] report x end\n\
            to-report r report r end\n\
            to-report q report [1 2] end\n";
        assert_eq!(
            report_types_of(code, Some(table())),
            pairs(&[
                ("B", "TRUE/FALSE"),
                ("M", "number"),
                ("N", "number"),
                ("Q", "list"),
                ("S", "string")
            ])
        );
    }
}

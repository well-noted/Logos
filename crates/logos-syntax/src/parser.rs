//! The structure parser. It builds a rowan green tree from the token list and records errors;
//! every token goes into the tree exactly once.

use std::collections::{HashMap, HashSet};
use std::ops::Range;

use rowan::{GreenNode, GreenNodeBuilder};

use crate::expr::{LocalDefinition, LocalKind, Names, Reference, parse_body};
use crate::lexer::Token;
use crate::{SyntaxError, SyntaxKind, SyntaxKind::*};

type Parsed = (
    GreenNode,
    Vec<SyntaxError>,
    Vec<Reference>,
    Vec<LocalDefinition>,
);

/// Parses the structure; with `names`, procedure bodies are parsed into statements too.
pub(crate) fn parse(source: &str, tokens: &[Token], names: Option<&Names>) -> Parsed {
    let mut p = Parser {
        source,
        tokens,
        pos: 0,
        builder: GreenNodeBuilder::new(),
        errors: Vec::new(),
        names,
        references: Vec::new(),
        locals: Vec::new(),
        declared: HashSet::new(),
        seen_procedure: false,
        breed_names: HashMap::new(),
    };
    p.source_file();
    (p.builder.finish(), p.errors, p.references, p.locals)
}

struct Parser<'a, 'n> {
    source: &'a str,
    tokens: &'a [Token],
    pos: usize,
    builder: GreenNodeBuilder<'static>,
    errors: Vec<SyntaxError>,
    names: Option<&'a Names<'n>>,
    references: Vec<Reference>,
    locals: Vec<LocalDefinition>,
    /// The keywords of the declarations seen so far in this source that NetLogo lets a source
    /// have once: `globals`, `extensions`, `__includes` and each `<breed>-own`.
    declared: HashSet<String>,
    /// Whether a procedure has been seen in this source: NetLogo 7.0.4 (recorded) refuses a
    /// declaration after one.
    seen_procedure: bool,
    /// The breed names (and singular names) declared so far, upper case, with what they are.
    breed_names: HashMap<String, &'static str>,
}

/// Keywords that start a declaration at the top level.
fn is_declaration_keyword(word: &str) -> bool {
    matches!(
        word,
        "globals"
            | "extensions"
            | "__includes"
            | "breed"
            | "directed-link-breed"
            | "undirected-link-breed"
    ) || (word.ends_with("-own") && word.len() > "-own".len())
}

impl Parser<'_, '_> {
    fn at_end(&self) -> bool {
        self.pos >= self.tokens.len()
    }

    fn kind(&self) -> Option<SyntaxKind> {
        self.tokens.get(self.pos).map(|t| t.kind)
    }

    fn span(&self) -> Range<usize> {
        self.tokens[self.pos].span.clone()
    }

    /// The current token's text in lower case, if it is an identifier.
    fn word(&self) -> Option<String> {
        let t = self.tokens.get(self.pos)?;
        (t.kind == IDENT).then(|| self.source[t.span.clone()].to_ascii_lowercase())
    }

    /// The kind of the next non-trivia token after the current one.
    fn peek_kind(&self) -> Option<SyntaxKind> {
        self.tokens[self.pos + 1..]
            .iter()
            .map(|t| t.kind)
            .find(|k| !k.is_trivia())
    }

    fn bump(&mut self) {
        let t = &self.tokens[self.pos];
        self.builder
            .token(t.kind.into(), &self.source[t.span.clone()]);
        self.pos += 1;
    }

    fn eat_trivia(&mut self) {
        while self.kind().is_some_and(SyntaxKind::is_trivia) {
            self.bump();
        }
    }

    fn error(&mut self, span: Range<usize>, message: impl Into<String>) {
        self.errors.push(SyntaxError {
            span,
            message: message.into(),
        });
    }

    fn at_procedure_start(&self) -> bool {
        matches!(self.word().as_deref(), Some("to" | "to-report"))
    }

    /// A declaration keyword followed by `[`. `breed` alone is also a turtle variable, so
    /// inside procedure bodies only the bracketed form ends a procedure that lacks `end`.
    fn at_declaration_start(&self) -> bool {
        self.word().is_some_and(|w| is_declaration_keyword(&w))
            && self.peek_kind() == Some(L_BRACKET)
    }

    fn source_file(&mut self) {
        self.builder.start_node(SOURCE_FILE.into());
        loop {
            self.eat_trivia();
            if self.at_end() {
                break;
            }
            if self.at_procedure_start() {
                self.procedure();
            } else if self.word().is_some_and(|w| is_declaration_keyword(&w)) {
                if self.seen_procedure {
                    self.misplaced_declaration();
                }
                self.declaration();
            } else {
                self.top_level_error();
            }
        }
        self.builder.finish_node();
    }

    /// Code outside any declaration or procedure, up to the next declaration or `to`.
    fn top_level_error(&mut self) {
        self.builder.start_node(ERROR.into());
        let start = self.span().start;
        let mut end = start;
        while !self.at_end() {
            if self.at_procedure_start() || self.word().is_some_and(|w| is_declaration_keyword(&w))
            {
                break;
            }
            if !self.kind().unwrap().is_trivia() {
                end = self.span().end;
            }
            self.bump();
        }
        self.builder.finish_node();
        self.error(start..end, "expected a declaration or TO / TO-REPORT");
    }

    /// NetLogo 7.0.4 (recorded, for each keyword, in the code tab and in an included file) refuses
    /// a declaration after a procedure, at its keyword: `Keyword GLOBALS cannot be used in this
    /// context.` for every one but a plain `breed`, which gets `TO or TO-REPORT expected`.
    fn misplaced_declaration(&mut self) {
        let word = self.word().unwrap();
        let message = if word == "breed" {
            "TO or TO-REPORT expected".to_owned()
        } else {
            format!(
                "Keyword {} cannot be used in this context.",
                word.to_uppercase()
            )
        };
        self.error(self.span(), message);
    }

    /// Whether the procedure body that ends here ended at a declaration other than `breed`,
    /// which NetLogo reports as the misplaced keyword and not as a missing `end`.
    fn ended_by_keyword(&self) -> bool {
        self.word()
            .is_some_and(|w| is_declaration_keyword(&w) && w != "breed")
            && self.peek_kind() == Some(L_BRACKET)
    }

    fn declaration(&mut self) {
        self.builder.start_node(DECLARATION.into());
        let keyword = self.span();
        let word = self.word().unwrap();
        self.bump();
        self.eat_trivia();
        // NetLogo 7.0.4 (recorded) rejects a second `globals`, `extensions`, `__includes`,
        // `turtles-own`, `patches-own`, `links-own` or `<breed>-own` in a source, at the second
        // keyword. Each included file is a source of its own: it may have one of each too.
        let once = matches!(word.as_str(), "globals" | "extensions" | "__includes")
            || word.ends_with("-own");
        if once && !self.declared.insert(word.clone()) {
            self.error(
                keyword.clone(),
                format!("Redeclaration of {}", word.to_uppercase()),
            );
        }
        if self.kind() == Some(L_BRACKET) {
            let first = self.pos;
            self.name_list(NAME_LIST, word == "__includes");
            if matches!(
                word.as_str(),
                "breed" | "directed-link-breed" | "undirected-link-breed"
            ) {
                self.breed_names(first, word != "breed");
            }
        } else {
            self.error(keyword, format!("expected [ after {}", word.to_uppercase()));
        }
        self.builder.finish_node();
    }

    /// Reports a breed's plural or singular name that an earlier breed in this source already
    /// has, in the words NetLogo 7.0.4 uses (recorded): what the earlier name is, then the name.
    /// The tokens from `first` are the declaration's name list.
    fn breed_names(&mut self, first: usize, link: bool) {
        let names: Vec<(Range<usize>, String)> = self.tokens[first..self.pos]
            .iter()
            .filter(|t| t.kind == IDENT)
            .take(2)
            .map(|t| {
                (
                    t.span.clone(),
                    self.source[t.span.clone()].to_ascii_uppercase(),
                )
            })
            .collect();
        for (i, (span, name)) in names.into_iter().enumerate() {
            let what = match (i, link) {
                (0, false) => "breed",
                (0, true) => "link breed",
                (_, false) => "singular breed name",
                (_, true) => "singular link breed name",
            };
            if let Some(earlier) = self.breed_names.get(&name) {
                self.error(span, format!("There is already a {earlier} called {name}"));
                break;
            }
            self.breed_names.insert(name, what);
        }
    }

    /// `[ name ... ]` for a declaration (`strings` for `__includes`) or a parameter list.
    fn name_list(&mut self, kind: SyntaxKind, strings: bool) {
        self.builder.start_node(kind.into());
        let open = self.span();
        self.bump();
        loop {
            self.eat_trivia();
            if self.at_end() || self.at_procedure_start() || self.at_declaration_start() {
                self.error(open, "missing ]");
                break;
            }
            match self.kind().unwrap() {
                R_BRACKET => {
                    self.bump();
                    break;
                }
                IDENT if !strings => self.bump(),
                STRING if strings => self.bump(),
                _ => {
                    let span = self.span();
                    self.builder.start_node(ERROR.into());
                    self.bump();
                    self.builder.finish_node();
                    self.error(
                        span,
                        if strings {
                            "expected a file name"
                        } else {
                            "expected a name"
                        },
                    );
                }
            }
        }
        self.builder.finish_node();
    }

    fn procedure(&mut self) {
        self.seen_procedure = true;
        self.builder.start_node(PROCEDURE.into());
        let header_start = self.span().start;
        let mut header_end = self.span().end;
        self.bump();
        self.eat_trivia();
        let named = self.kind() == Some(IDENT)
            && !self.at_procedure_start()
            && self.word().as_deref() != Some("end");
        if named {
            header_end = self.span().end;
            self.builder.start_node(PROCEDURE_NAME.into());
            self.bump();
            self.builder.finish_node();
        } else {
            self.error(header_start..header_end, "expected a procedure name");
        }
        // Trivia after the header stays in the procedure; the body starts after it.
        self.eat_trivia();
        let mut params = Vec::new();
        if self.kind() == Some(L_BRACKET) && named {
            let from = self.pos;
            self.name_list(PARAM_LIST, false);
            for t in &self.tokens[from..self.pos] {
                if t.kind == IDENT {
                    let name = self.source[t.span.clone()].to_ascii_uppercase();
                    self.locals.push(LocalDefinition {
                        name: name.clone(),
                        span: t.span.clone(),
                        kind: LocalKind::Parameter,
                    });
                    params.push((name, t.span.clone()));
                }
            }
            if let Some(names) = self.names {
                self.check_inputs(names, &params);
            }
        }
        if let Some(names) = self.names {
            self.full_body(header_start..header_end, names, &params);
        } else {
            self.body(header_start..header_end);
        }
        self.builder.finish_node();
    }

    /// NetLogo's errors for a procedure's inputs named like something that exists already.
    fn check_inputs(&mut self, names: &Names, params: &[(String, Range<usize>)]) {
        for (i, (name, span)) in params.iter().enumerate() {
            let message = names
                .name_clash(&name.to_ascii_lowercase(), LocalKind::Parameter, false)
                .or_else(|| {
                    // NetLogo marks the first of two inputs with the same name.
                    params[i + 1..]
                        .iter()
                        .any(|(n, _)| n == name)
                        .then(|| format!("There is already a local variable called {name} here"))
                });
            if let Some(message) = message {
                self.error(span.clone(), message);
            }
        }
    }

    /// Where the body that starts at the current token ends: at `end`, at the next `to` or
    /// `to-report`, or at a bracketed declaration outside any brackets. The same rules as
    /// [`Parser::body`].
    fn body_end(&self) -> usize {
        let mut depth = 0usize;
        let mut i = self.pos;
        while i < self.tokens.len() {
            let t = &self.tokens[i];
            if t.kind == IDENT {
                let w = self.source[t.span.clone()].to_ascii_lowercase();
                if w == "end" || w == "to" || w == "to-report" {
                    return i;
                }
                if depth == 0
                    && is_declaration_keyword(&w)
                    && self.tokens[i + 1..]
                        .iter()
                        .find(|t| !t.kind.is_trivia())
                        .is_some_and(|t| t.kind == L_BRACKET)
                {
                    return i;
                }
            }
            match t.kind {
                L_BRACKET | L_PAREN => depth += 1,
                R_BRACKET | R_PAREN => depth = depth.saturating_sub(1),
                _ => {}
            }
            i += 1;
        }
        i
    }

    fn full_body(
        &mut self,
        header: Range<usize>,
        names: &Names,
        params: &[(String, Range<usize>)],
    ) {
        let end = self.body_end();
        self.builder.start_node(BODY.into());
        let result = parse_body(
            self.source,
            self.tokens,
            self.pos..end,
            names,
            params,
            &mut self.builder,
        );
        self.builder.finish_node();
        self.errors.extend(result.errors);
        self.references.extend(result.references);
        self.locals.extend(result.locals);
        self.pos = end;
        if self.word().as_deref() == Some("end") {
            self.bump();
        } else if !self.ended_by_keyword() {
            self.error(header, "missing END");
        }
    }

    fn body(&mut self, header: Range<usize>) {
        self.builder.start_node(BODY.into());
        // Open groups: kind of group, span of its opening token.
        let mut open: Vec<(SyntaxKind, Range<usize>)> = Vec::new();
        loop {
            if self.at_end() {
                self.close_groups(&mut open, 0);
                self.builder.finish_node();
                self.error(header, "missing END");
                return;
            }
            let ends_here = self.word().as_deref() == Some("end");
            let next_starts =
                self.at_procedure_start() || (open.is_empty() && self.at_declaration_start());
            if ends_here || next_starts {
                self.close_groups(&mut open, 0);
                self.builder.finish_node();
                if ends_here {
                    self.bump();
                } else if !self.ended_by_keyword() {
                    self.error(header, "missing END");
                }
                return;
            }
            match self.kind().unwrap() {
                L_BRACKET | L_PAREN => {
                    let k = self.kind().unwrap();
                    open.push((k, self.span()));
                    self.builder.start_node(
                        if k == L_BRACKET {
                            BRACKET_GROUP
                        } else {
                            PAREN_GROUP
                        }
                        .into(),
                    );
                    self.bump();
                }
                R_BRACKET | R_PAREN => {
                    let opener = if self.kind() == Some(R_BRACKET) {
                        L_BRACKET
                    } else {
                        L_PAREN
                    };
                    match open.iter().rposition(|(k, _)| *k == opener) {
                        Some(i) => {
                            self.close_groups(&mut open, i + 1);
                            self.bump();
                            self.builder.finish_node();
                            open.pop();
                        }
                        None => {
                            let span = self.span();
                            let text = self.source[span.clone()].to_owned();
                            self.builder.start_node(ERROR.into());
                            self.bump();
                            self.builder.finish_node();
                            self.error(span, format!("{text} without a matching opening bracket"));
                        }
                    }
                }
                _ => self.bump(),
            }
        }
    }

    /// Closes open groups down to `keep` entries, reporting each as unclosed.
    fn close_groups(&mut self, open: &mut Vec<(SyntaxKind, Range<usize>)>, keep: usize) {
        while open.len() > keep {
            let (k, span) = open.pop().unwrap();
            self.builder.finish_node();
            self.error(
                span,
                if k == L_BRACKET {
                    "missing ]"
                } else {
                    "missing )"
                },
            );
        }
    }
}

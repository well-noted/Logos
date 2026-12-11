//! An anonymous procedure's text as NetLogo 7.0.4 shows it, rebuilt from its parse.

use super::*;

impl Lower<'_> {
    /// An anonymous procedure's text as NetLogo 7.0.4 shows it, rebuilt from its parse rather
    /// than as written (recorded in the native bridge's `tests/primitives.rs`): its parts one
    /// space apart, without comments or line breaks; parentheses only around a primitive given
    /// other than its default number of inputs, with spaces inside (`( word "a" 1 "b" )`), so
    /// `(x + 1) * 2` shows as `x + 1 * 2`; blocks in brackets with spaces inside (`[ fd 1 ]`,
    /// `[ ]`); a list as NetLogo writes its value (`[1 2 [3 "x"]]`); numbers and strings as
    /// written; and a primitive named alone as NetLogo spaces it (`sort-by   <  xs`).
    pub(super) fn netlogo_text(&self, node: &SyntaxNode) -> String {
        let mut words = Vec::new();
        self.words(node, &mut words);
        words.join(" ")
    }

    pub(super) fn words(&self, node: &SyntaxNode, out: &mut Vec<String>) {
        match node.kind() {
            ANON_COMMAND | ANON_REPORTER => {
                out.push("[".into());
                if let Some(p) = node.children().find(|c| c.kind() == ANON_PARAMS) {
                    let names: Vec<String> = p
                        .children()
                        .filter(|c| c.kind() == NAME)
                        .map(|n| n.text().to_string().trim().to_owned())
                        .collect();
                    if p.children_with_tokens().any(|e| e.kind() == L_BRACKET) {
                        out.push(format!("[{}]", names.join(" ")));
                    } else {
                        out.extend(names);
                    }
                }
                out.push("->".into());
                for child in node.children().filter(|c| c.kind() != ANON_PARAMS) {
                    self.words(&child, out);
                }
                out.push("]".into());
            }
            PARENS => {
                let inner: Vec<SyntaxNode> = node.children().collect();
                match inner.as_slice() {
                    [app] if self.keeps_parens(app) => {
                        out.push("(".into());
                        self.words(app, out);
                        out.push(")".into());
                    }
                    _ => {
                        for c in &inner {
                            self.words(c, out);
                        }
                    }
                }
            }
            COMMAND_BLOCK | REPORTER_BLOCK => {
                out.push("[".into());
                for c in node.children() {
                    self.words(&c, out);
                }
                out.push("]".into());
            }
            LITERAL_LIST => out.push(list_text(node)),
            CONCISE => out.push(format!("  {} ", node.text().to_string().trim())),
            _ => {
                for e in node.children_with_tokens() {
                    match e {
                        SyntaxElement::Token(t) if !t.kind().is_trivia() => {
                            out.push(t.text().to_owned());
                        }
                        SyntaxElement::Node(n) => self.words(&n, out),
                        SyntaxElement::Token(_) => {}
                    }
                }
            }
        }
    }

    /// Whether NetLogo keeps the parentheses around a primitive's application: when it has
    /// other than the primitive's default number of inputs.
    pub(super) fn keeps_parens(&self, app: &SyntaxNode) -> bool {
        if !matches!(app.kind(), REPORTER_APP | STATEMENT) {
            return false;
        }
        let Some(name) = app
            .children_with_tokens()
            .filter_map(|e| e.into_token())
            .find(|t| t.kind() == IDENT)
        else {
            return false;
        };
        let lang = self.scope.language;
        let name = name.text().to_ascii_lowercase();
        let syntax = lang
            .reporters
            .get(name.as_str())
            .or_else(|| lang.commands.get(name.as_str()));
        syntax.is_some_and(|s| app.children().count() != s.total_default(&lang.masks))
    }
}

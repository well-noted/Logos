//! Which error NetLogo reports first when the code has more than one: the order its parser
//! meets the parts of the code in, and the code read again without the names it doesn't
//! define, for an error of types met before the first of them.

use super::*;

/// The first error of types that NetLogo reads before the first name that isn't defined in
/// `errors`. A name that isn't defined cuts the parse of its statement short, so the code is read
/// again with each such name a `0`, where the primitives before it can be seen.
pub(super) fn type_error_before_names(
    source: &str,
    scope: &Scope,
    index: &HashMap<String, usize>,
    context: &Context,
    errors: &[SyntaxError],
) -> Option<Reread> {
    // A name that takes inputs (`lower-case "a"`) leaves them behind as a `0` takes none, so the
    // code is read with what follows each name cut away; a name that takes none is a `0` that
    // the rest of its statement reads as before. A type error is NetLogo's either way.
    let cut = reread_without_names(source, scope, index, context, errors, true)?;
    let plain = reread_without_names(source, scope, index, context, errors, false);
    // The order of a reading that parsed to the end is the one to take; of two, the plain one.
    let error = cut
        .error
        .clone()
        .or_else(|| plain.as_ref().and_then(|r| r.error.clone()));
    Some(match plain {
        Some(plain) if plain.clean => Reread { error, ..plain },
        _ => Reread { error, ..cut },
    })
}

pub(super) fn reread_without_names(
    source: &str,
    scope: &Scope,
    index: &HashMap<String, usize>,
    context: &Context,
    errors: &[SyntaxError],
    cut_tail: bool,
) -> Option<Reread> {
    let mut patched = source.as_bytes().to_vec();
    // Every use of a name that isn't defined, not only the first the parser told of. A second
    // name shows only once the first is out of the way, so the code is read again until the
    // parser has no more.
    let mut names: Vec<String> = Vec::new();
    let mut told = errors.to_vec();
    let mut again = None;
    for _ in 0..64 {
        let before = names.len();
        for e in &told {
            if e.message.starts_with("Nothing named ")
                && !e.span.is_empty()
                && e.span.end <= source.len()
                && let Some(name) = source.get(e.span.clone())
                && !names.contains(&name.to_ascii_lowercase())
            {
                names.push(name.to_ascii_lowercase());
            }
        }
        if names.is_empty() {
            return None;
        }
        if names.len() == before && again.is_some() {
            break;
        }
        patch_names(source, &names, &mut patched, cut_tail);
        let text = String::from_utf8(patched.clone()).ok()?;
        let reread = parse_with(&text, context);
        told = reread.parse.errors.clone();
        again = Some(reread);
    }
    let full = again?;
    let order = ParseOrder::of(&full.parse.syntax());
    let clean = full.parse.errors.iter().all(|e| {
        e.message.starts_with("Nothing named ")
            || e.message.starts_with("There is already")
            || e.message.starts_with("Expected a variable name")
            || e.message.starts_with("Expected variable name")
            || e.message
                .starts_with("An anonymous procedures of two or more")
            || e.message.starts_with("Keyword ")
    });
    let found = {
        let references = full
            .references
            .into_iter()
            .map(|r| (r.span.start, r.target))
            .collect();
        Lower::new(scope, index, references).first_type_error(&order)
    };
    // Any other error the statement has before the name: a local variable named twice.
    let mut best = found;
    for e in &full.parse.errors {
        // An error the first reading told of is not new; the order places it.
        // Only the errors of names are NetLogo's here: an error of a missing input or a
        // parenthesis is made by the patching (`precision 0` without its second input).
        let of_names = e.message.starts_with("There is already")
            || e.message.starts_with("Expected a variable name")
            || e.message.starts_with("Expected variable name")
            || e.message
                .starts_with("An anonymous procedures of two or more")
            || e.message.starts_with("There is already a primitive ")
            || e.message.starts_with("Keyword ");
        if !of_names || errors.iter().any(|o| o.span.start == e.span.start) {
            continue;
        }
        let rank = order.error_rank(source, e);
        if best.as_ref().is_none_or(|(b, _)| rank < *b) {
            best = Some((rank, e.clone()));
        }
    }
    let first = errors.iter().map(|e| order.error_rank(source, e)).min()?;
    let error = best.and_then(|(rank, error)| (rank < first).then_some(error));
    Some(Reread {
        error,
        order,
        clean,
    })
}

/// What the code read again says: an error of types or names met before the first error it was
/// first told of, and the order its tokens are met in.
pub(super) struct Reread {
    pub(super) error: Option<SyntaxError>,
    pub(super) order: ParseOrder,
    /// Whether the code read again has no error but those of names.
    pub(super) clean: bool,
}

/// Makes each whole word of `source` that is one of `names` (lower case) a `0` in `patched`, apart
/// from text in a string or a comment, and apart from a name being defined (an anonymous
/// procedure's argument, `[ x -> ...]` or `[ [x y] -> ...]`, or the name after `let`): that one
/// is not a use, and a `0` there would be a different error.
pub(super) fn patch_names(source: &str, names: &[String], patched: &mut [u8], cut_tail: bool) {
    let bytes = source.as_bytes();
    let blank = |c: u8| matches!(c, b' ' | b'\t' | b'\r' | b'\n' | b'[' | b']' | b'(' | b')');
    // The words and brackets in order: (b'w', start, end) is a word, (b'[' or b']', ..) a bracket.
    let mut tokens: Vec<(u8, usize, usize)> = Vec::new();
    let (mut i, mut in_string) = (0usize, false);
    while i < bytes.len() {
        let c = bytes[i];
        if in_string {
            if c == b'\\' {
                i += 1;
            } else if c == b'"' {
                in_string = false;
            }
            i += 1;
        } else if c == b'"' {
            in_string = true;
            i += 1;
        } else if c == b';' {
            while i < bytes.len() && bytes[i] != b'\n' {
                i += 1;
            }
        } else if matches!(c, b'[' | b']' | b'(' | b')') {
            tokens.push((c, i, i + 1));
            i += 1;
        } else if blank(c) {
            i += 1;
        } else {
            let start = i;
            while i < bytes.len() && !blank(bytes[i]) && bytes[i] != b'"' && bytes[i] != b';' {
                i += 1;
            }
            tokens.push((b'w', start, i));
        }
    }
    let word = |t: &(u8, usize, usize)| source[t.1..t.2].to_ascii_lowercase();
    let is_arrow = |k: usize| {
        tokens
            .get(k)
            .is_some_and(|t| t.0 == b'w' && word(t) == "->")
    };
    let mut defined = vec![false; tokens.len()];
    for k in 0..tokens.len() {
        if tokens[k].0 != b'w' {
            continue;
        }
        let name = word(&tokens[k]);
        if is_arrow(k + 1) || (k > 0 && tokens[k - 1].0 == b'w' && word(&tokens[k - 1]) == "let") {
            defined[k] = name != "->";
        }
        // `[ [x y] -> ...]`: the words inside brackets that are followed by the arrow.
        if name == "->" && k > 0 && tokens[k - 1].0 == b']' {
            let mut j = k - 1;
            while j > 0 && tokens[j - 1].0 == b'w' {
                j -= 1;
                defined[j] = true;
            }
        }
    }
    // The first close that has no open in the tokens after `from`: the end of the brackets
    // `from` is in.
    let close_after = |from: usize| -> usize {
        let mut depth = 0usize;
        for (i, u) in tokens.iter().enumerate().skip(from) {
            match u.0 {
                b'[' | b'(' => depth += 1,
                b']' | b')' if depth == 0 => return i,
                b']' | b')' => depth -= 1,
                _ => {}
            }
        }
        tokens.len()
    };
    // Where a name is defined its uses are not the undefined name: an anonymous procedure's
    // argument in the procedure's brackets, a `let`'s name from the `let` to the end of its
    // brackets.
    let mut protected: Vec<(String, usize, usize)> = Vec::new();
    for k in 0..tokens.len() {
        if !defined[k] {
            continue;
        }
        if k > 0 && tokens[k - 1].0 == b'w' && word(&tokens[k - 1]) == "let" {
            protected.push((word(&tokens[k]), k, close_after(k + 1)));
        } else if let Some(a) = (k + 1..tokens.len()).find(|&a| is_arrow(a)) {
            // `[ x -> ...]` or `[ [x y] -> ...]`: the procedure's bracket is before the
            // arguments.
            let open = if tokens[a - 1].0 == b']' {
                let mut j = a - 1;
                while j > 0 && tokens[j].0 != b'[' {
                    j -= 1;
                }
                j.saturating_sub(1)
            } else {
                a.saturating_sub(2)
            };
            protected.push((word(&tokens[k]), open, close_after(open + 1)));
        }
    }
    // What an earlier name cut away is not read.
    let mut cut_to = 0usize;
    for (k, t) in tokens.iter().enumerate() {
        if t.0 == b'w'
            && t.1 >= cut_to
            && !defined[k]
            && names.contains(&word(t))
            && !protected
                .iter()
                .any(|(n, from, to)| *n == word(t) && k > *from && k < *to)
        {
            patched[t.1] = b'0';
            patched[t.1 + 1..t.2].fill(b' ');
            // NetLogo stops at the name: what follows it in its brackets (the name's own
            // inputs, a name it takes none of) is read after the error, or not at all.
            let mut depth = 0usize;
            let mut end = source.len();
            for u in &tokens[k + 1..] {
                match u.0 {
                    b'[' | b'(' => depth += 1,
                    b']' | b')' if depth == 0 => {
                        end = u.1;
                        break;
                    }
                    b']' | b')' => depth -= 1,
                    // The end of the procedure the code is in.
                    b'w' if depth == 0 && word(u) == "end" => {
                        end = u.1;
                        break;
                    }
                    _ => {}
                }
            }
            if cut_tail {
                patched[t.2..end].fill(b' ');
                cut_to = end;
            }
        }
    }
}

/// The order in which NetLogo's parser meets the parts of code, to tell which of two errors it
/// finds first: a token is met where it stands, but the body of an anonymous procedure only
/// after the rest of the inputs of the primitive it is an input of (`map [ x -> v ] (n-values 2
/// [ 0 -> 1 ])` is refused for the `0`, not the `v`); and a primitive's inputs are checked for
/// their types once it has all of them (7.0.4, recorded).
pub(super) struct ParseOrder {
    pub(super) ranks: std::collections::BTreeMap<usize, usize>,
    /// Each primitive's application, with the rank at which its inputs have been read.
    /// and, for each of its inputs, the rank at which NetLogo has parsed it (a block's body
    /// included) and checked its type.
    pub(super) checks: Vec<(usize, SyntaxNode, Vec<usize>)>,
    pub(super) next: usize,
}

impl ParseOrder {
    pub(super) fn of(root: &SyntaxNode) -> ParseOrder {
        let mut order = ParseOrder {
            ranks: std::collections::BTreeMap::new(),
            checks: Vec::new(),
            next: 0,
        };
        order.visit(root);
        order
    }

    /// Where the token at `offset` is met, or the last one met before it.
    /// When NetLogo meets the error. A token is read when the parser asks for it, but the
    /// tokens of a block `[ ... ]` are read all at once when the parser reaches its `[`, through
    /// the stages that bind an anonymous procedure's arguments and look for the bracket that
    /// closes it: what they refuse is met at the outermost `[` the error is inside, before
    /// anything else of the block's statement (a name that nothing defines, say, in an input
    /// the parser reads after the block).
    pub(super) fn error_rank(&self, source: &str, e: &SyntaxError) -> usize {
        let eager = e.message == "Expected a variable name here"
            || e.message == "No closing bracket for this open bracket."
            || e.message
                .starts_with("An anonymous procedures of two or more arguments")
            || e.message
                .starts_with("There is already a local variable here called")
            || e.message.starts_with("There is already a primitive ");
        if eager {
            self.rank_at(innermost_open_bracket(source, e.span.start))
        } else if e.message == "No closing parenthesis for this open parenthesis." {
            // Met where the code ends, though the error is shown at the parenthesis.
            usize::MAX
        } else {
            self.rank_at(e.span.start)
        }
    }

    pub(super) fn rank_at(&self, offset: usize) -> usize {
        self.ranks
            .range(..=offset)
            .next_back()
            .map_or(0, |(_, rank)| *rank)
    }

    pub(super) fn token(&mut self, t: &SyntaxToken) {
        if !t.kind().is_trivia() {
            self.ranks.insert(token_start(t), self.next);
            self.next += 1;
        }
    }

    pub(super) fn visit(&mut self, node: &SyntaxNode) {
        // NetLogo reads the tokens of an application's inputs (a block's only up to its bracket,
        // an anonymous procedure's up to its arrow), and then takes the inputs in order: a
        // block's body is parsed, and the input's type checked.
        let mut deferred: Vec<(usize, Vec<SyntaxElement>)> = Vec::new();
        let mut inputs = 0usize;
        for e in node.children_with_tokens() {
            match e {
                SyntaxElement::Token(t) => self.token(&t),
                SyntaxElement::Node(c) if matches!(c.kind(), ANON_COMMAND | ANON_REPORTER) => {
                    // Its arguments now, its body after the other inputs.
                    let mut body = Vec::new();
                    let mut header = true;
                    for h in c.children_with_tokens() {
                        match h {
                            SyntaxElement::Token(t) if header => self.token(&t),
                            SyntaxElement::Node(n) if header && n.kind() == ANON_PARAMS => {
                                self.visit(&n);
                                header = false;
                            }
                            other => {
                                header = false;
                                body.push(other);
                            }
                        }
                    }
                    deferred.push((inputs, body));
                    inputs += 1;
                }
                SyntaxElement::Node(c)
                    if matches!(c.kind(), REPORTER_BLOCK | COMMAND_BLOCK | CODE_BLOCK) =>
                {
                    let mut body = Vec::new();
                    for (i, h) in c.children_with_tokens().enumerate() {
                        match h {
                            SyntaxElement::Token(t) if i == 0 => self.token(&t),
                            other => body.push(other),
                        }
                    }
                    deferred.push((inputs, body));
                    inputs += 1;
                }
                SyntaxElement::Node(c) => {
                    self.visit(&c);
                    inputs += 1;
                }
            }
        }
        let app = matches!(node.kind(), REPORTER_APP | STATEMENT);
        let mut slots = Vec::new();
        for i in 0..inputs {
            if let Some(at) = deferred.iter().position(|(n, _)| *n == i) {
                for e in std::mem::take(&mut deferred[at].1) {
                    match e {
                        SyntaxElement::Token(t) => self.token(&t),
                        SyntaxElement::Node(c) => self.visit(&c),
                    }
                }
            }
            if app {
                slots.push(self.next);
                self.next += 1;
            }
        }
        if app {
            self.checks.push((self.next, node.clone(), slots));
            self.next += 1;
        }
    }
}

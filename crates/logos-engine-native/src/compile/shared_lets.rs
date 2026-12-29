//! The `let` variables of a procedure as NetLogo 7.0.4's compiler stores them, where that shows.
//!
//! NetLogo keeps most `let` variables in slots of the procedure's call, one slot for each name:
//! all the `let`s of a name in a procedure share it (its `LocalsVisitor` looks a `let` up by its
//! name, not by which `let` it is), and the slot holds Java's null until one of them runs. It
//! looks names up the same way for the input of an anonymous reporter, so an input with the name
//! of a `let` written before it reads that slot instead of the value it was given: after
//! `if true [ let n 100 ]`, `map [ [n] -> n * 2 ] [1 2 3]` reports `[200 200 200]`, and with the
//! `let` not run it fails on the null (NetLogo's error, `tests/reporter_input_let.rs`). Measured
//! on NetLogo 7.0.4 (2026-12-26), and read off its compiler's classes:
//!
//! - A `let` gets the slot if its name has one already. Otherwise it gets a new one if some `let`
//!   of the name in the procedure is outside the commands of `ask` and `ask-concurrent`, and no
//!   anonymous procedure in the procedure uses a `let` of the name from outside itself (such a
//!   `let` stays where anonymous procedures can keep it, as do all of its name). `let`s of
//!   several names at once (`let [a b] ...`) and those in anonymous commands are not in slots.
//! - An anonymous reporter's input reads the slot of its name when a `let` in that slot is
//!   written before the reporter, unless the reporter is inside an anonymous command (NetLogo compiles
//!   that as a procedure of its own, whose `let`s it leaves alone). Anonymous commands' inputs
//!   read what they are given.
//! - Text given to `run` and `runresult` reads a `let` of the procedure through the slot too:
//!   what the last of the name to run gave it, or null.
//!
//! Elsewhere the sharing can't be seen: each `let` is read only inside its block, after it ran.
//! So Logos keeps a slot for each `let` and shares them only in a procedure where an input reads
//! one or text is run. Nothing here costs a run anything: it is decided as the code compiles.

use std::collections::{HashMap, HashSet};
use std::ops::Range;
use std::sync::Arc;

use logos_syntax::{SyntaxElement, SyntaxKind::*, SyntaxNode, Target};

/// The `let`s of one procedure that share a slot for their name, and the uses of anonymous
/// reporters' inputs that read it.
#[derive(Default)]
pub(super) struct Sharing {
    /// The `let`s in slots, by where their name is defined: the name in upper case.
    pub lets: HashMap<usize, Arc<str>>,
    /// The uses of an anonymous reporter's input that read the slot of its name instead, by
    /// where they are.
    pub reads: HashMap<usize, Arc<str>>,
}

/// What a procedure's body shares, or `None` where nothing would show it (most procedures).
/// Without `inputs_read_lets` ([`super::Scope::netlogo_let_quirk`]) anonymous reporters' inputs
/// read what they are given, and only text run shares.
pub(super) fn sharing(
    body: &SyntaxNode,
    references: &HashMap<usize, Target>,
    inputs_read_lets: bool,
) -> Option<Sharing> {
    let mut walk = Walk {
        references,
        lets: Vec::new(),
        let_starts: HashSet::new(),
        reporter_inputs: HashSet::new(),
        input_uses: Vec::new(),
        closed: HashSet::new(),
        runs_text: false,
        lambdas: Vec::new(),
    };
    walk.node(body, 0);
    if !inputs_read_lets {
        walk.input_uses.clear();
    }
    if walk.input_uses.is_empty() && !walk.runs_text {
        return None;
    }
    // A name gets a slot, from its first `let` on, when some `let` of it is outside `ask` and
    // anonymous procedures don't keep one.
    let eligible: HashSet<&Arc<str>> = walk
        .lets
        .iter()
        .filter(|l| l.ask_depth == 0 && !walk.closed.contains(&l.name))
        .map(|l| &l.name)
        .collect();
    let mut first: HashMap<Arc<str>, usize> = HashMap::new();
    let mut out = Sharing::default();
    for l in walk.lets.iter().filter(|l| eligible.contains(&l.name)) {
        first.entry(l.name.clone()).or_insert(l.start);
        out.lets.insert(l.start, l.name.clone());
    }
    for (at, name) in &walk.input_uses {
        if first.get(name).is_some_and(|&start| start < *at) {
            out.reads.insert(*at, name.clone());
        }
    }
    if (out.reads.is_empty() && !walk.runs_text) || out.lets.is_empty() {
        return None;
    }
    Some(out)
}

struct Let {
    start: usize,
    name: Arc<str>,
    /// How many `ask` and `ask-concurrent` command blocks it is in.
    ask_depth: u32,
}

struct Walk<'a> {
    references: &'a HashMap<usize, Target>,
    /// The single-name `let`s outside anonymous commands, in the order written.
    lets: Vec<Let>,
    /// Where every `let`'s name is defined, anonymous commands' too.
    let_starts: HashSet<usize>,
    /// Where the inputs of anonymous reporters outside anonymous commands are defined.
    reporter_inputs: HashSet<usize>,
    /// The uses of those inputs, outside anonymous commands: where, and the name.
    input_uses: Vec<(usize, Arc<str>)>,
    /// The names of the `let`s some anonymous procedure uses from outside itself.
    closed: HashSet<Arc<str>>,
    /// Whether `run` or `runresult` may be given text here.
    runs_text: bool,
    /// The anonymous procedures the walk is in: where, and whether each is a command.
    lambdas: Vec<(Range<usize>, bool)>,
}

impl Walk<'_> {
    fn in_command(&self) -> bool {
        self.lambdas.iter().any(|(_, command)| *command)
    }

    fn primitive(&self, start: usize) -> Option<&str> {
        match self.references.get(&start) {
            Some(Target::Primitive(name)) => Some(name),
            _ => None,
        }
    }

    fn node(&mut self, node: &SyntaxNode, ask_depth: u32) {
        let mut depth = ask_depth;
        match node.kind() {
            STATEMENT | REPORTER_APP => {
                let mut parts = node
                    .children_with_tokens()
                    .filter(|e| !e.kind().is_trivia());
                let first = parts.next();
                let head = match &first {
                    Some(SyntaxElement::Token(t)) => Some(t.clone()),
                    // An infix reporter: its name follows its left input.
                    _ => parts.next().and_then(|e| e.into_token()),
                };
                if let Some(head) = head {
                    let start = usize::from(head.text_range().start());
                    match self.primitive(start) {
                        Some("let") => self.a_let(node, ask_depth),
                        Some("ask" | "ask-concurrent") => depth += 1,
                        Some("run" | "runresult") => {
                            let given = node.children().next();
                            if !given
                                .is_some_and(|g| matches!(g.kind(), ANON_COMMAND | ANON_REPORTER))
                            {
                                self.runs_text = true;
                            }
                        }
                        _ => {}
                    }
                }
            }
            ANON_COMMAND | ANON_REPORTER => {
                let command = node.kind() == ANON_COMMAND;
                let r = node.text_range();
                if !command && !self.in_command() {
                    for p in node.children().filter(|c| c.kind() == ANON_PARAMS) {
                        for t in p.descendants_with_tokens().filter_map(|e| e.into_token()) {
                            if t.kind() == IDENT {
                                self.reporter_inputs
                                    .insert(usize::from(t.text_range().start()));
                            }
                        }
                    }
                }
                self.lambdas
                    .push((usize::from(r.start())..usize::from(r.end()), command));
                for e in node.children_with_tokens() {
                    self.element(e, depth);
                }
                self.lambdas.pop();
                return;
            }
            _ => {}
        }
        for e in node.children_with_tokens() {
            self.element(e, depth);
        }
    }

    fn element(&mut self, e: SyntaxElement, ask_depth: u32) {
        match e {
            SyntaxElement::Node(n) => self.node(&n, ask_depth),
            SyntaxElement::Token(t) => {
                let at = usize::from(t.text_range().start());
                let Some(Target::Local { name, definition }) = self.references.get(&at) else {
                    return;
                };
                let defined = definition.start;
                if defined == at {
                    return;
                }
                let name: Arc<str> = Arc::from(name.to_ascii_uppercase());
                // A `let` used by an anonymous procedure it is outside of.
                if self.let_starts.contains(&defined)
                    && self.lambdas.iter().any(|(r, _)| !r.contains(&defined))
                {
                    self.closed.insert(name.clone());
                }
                if self.reporter_inputs.contains(&defined) && !self.in_command() {
                    self.input_uses.push((at, name));
                }
            }
        }
    }

    /// A `let`: one name (several at once aren't in slots).
    fn a_let(&mut self, statement: &SyntaxNode, ask_depth: u32) {
        let Some(names) = statement.children().next() else {
            return;
        };
        let tokens: Vec<_> = names
            .descendants_with_tokens()
            .filter_map(|e| e.into_token())
            .filter(|t| t.kind() == IDENT)
            .collect();
        for t in &tokens {
            self.let_starts.insert(usize::from(t.text_range().start()));
        }
        if names.kind() != NAME || self.in_command() {
            return;
        }
        if let [t] = tokens.as_slice() {
            self.lets.push(Let {
                start: usize::from(t.text_range().start()),
                name: Arc::from(t.text().to_ascii_uppercase()),
                ask_depth,
            });
        }
    }
}

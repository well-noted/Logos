//! The schedule for ODD's "Process overview and scheduling" and "Initialization": what each
//! button and experiment runs, as a nested list. Each step is a procedure of the model, `tick`,
//! a `stop` that ends the run, or an extension's command, with what the code around it says:
//! the agents that run it (`ask`), the condition it runs under (`if`, `ifelse`, `while`, quoted
//! from the code), and how often (`repeat`, `foreach`). A called procedure's own steps are
//! listed under it, once; later calls say they are listed above.

use std::collections::{BTreeSet, HashMap, HashSet};

use logos_nlogox::{Nlogox, WidgetData};
use logos_syntax::{Context, SyntaxKind, SyntaxNode, Target, parse_with};

use super::program::{Half, code_text, short};

/// How deep the list goes: a procedure called this many calls below an entry isn't opened.
const MAX_DEPTH: usize = 8;
/// How long quoted code may be in a step.
const QUOTE: usize = 70;

/// Something that runs code of the model: a button, or an experiment's setup or go commands.
#[derive(Debug, Clone, PartialEq)]
pub struct Entry {
    /// "The **go** button (forever: ...)", "Each run of experiment `x` starts with".
    pub head: String,
    pub code: String,
    /// What follows the code in the heading: an experiment's stop condition and time limit.
    pub tail: String,
    /// The experiment's setup commands, or a button whose code calls `setup`.
    pub setup: bool,
    pub kind: Kind,
}

/// How an entry runs its code, which says what a `stop` in it ends.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Kind {
    /// A button run as the observer: once, or again and again for a forever button.
    Button {
        forever: bool,
    },
    /// A turtle, patch or link button: each agent runs the code.
    AgentButton,
    ExperimentSetup,
    ExperimentGo,
}

/// The model's entries: its buttons, then its experiments' setup and go commands.
pub fn entries(model: &Nlogox) -> Vec<Entry> {
    let mut out = Vec::new();
    for w in model.typed_widgets() {
        let WidgetData::Button {
            source,
            forever,
            agent_kind,
            ..
        } = &w.data
        else {
            continue;
        };
        if source.trim().is_empty() {
            continue;
        }
        let label = w
            .display
            .clone()
            .filter(|d| !d.trim().is_empty())
            .unwrap_or_else(|| short(&one_line(source), 30));
        let mut head = format!("The **{}** button", label.trim());
        let agents = format!("{agent_kind:?}").to_ascii_lowercase();
        let observer = agents == "observer";
        if !observer {
            head.push_str(&format!(" (its code runs as each of the {agents}s)"));
        }
        if *forever {
            head.push_str(
                " (a forever button: it runs its code again and again, until it is pressed again \
                 or the code stops)",
            );
        }
        head.push_str(" runs");
        out.push(Entry {
            head,
            tail: String::new(),
            setup: calls_setup(source),
            code: source.clone(),
            kind: if observer {
                Kind::Button { forever: *forever }
            } else {
                Kind::AgentButton
            },
        });
    }
    // Experiments that run the same commands are one entry, naming them all.
    let mut runs: Vec<(Kind, String, String, Vec<String>)> = Vec::new();
    let mut add = |kind: Kind, code: String, tail: String, name: &str| match runs
        .iter_mut()
        .find(|r| r.0 == kind && r.1 == code && r.2 == tail)
    {
        Some(r) => r.3.push(name.to_owned()),
        None => runs.push((kind, code, tail, vec![name.to_owned()])),
    };
    for e in model.experiment_elements() {
        let name = model.attribute_value(e, "name").unwrap_or_default();
        let text = |tag: &str| {
            e.child(tag)
                .and_then(|c| model.element_text(c).ok())
                .filter(|t| !t.trim().is_empty())
        };
        if let Some(code) = text("setup") {
            add(Kind::ExperimentSetup, code, String::new(), &name);
        }
        if let Some(code) = text("go") {
            let mut tail = String::new();
            if let Some(c) = text("exitCondition") {
                tail.push_str(&format!(
                    " until `{}` (its stop condition)",
                    short(&one_line(&c), QUOTE)
                ));
            }
            let limit = model
                .attribute_value(e, "timeLimit")
                .and_then(|t| t.trim().parse::<u64>().ok())
                .filter(|&t| t > 0);
            if let Some(l) = limit {
                let ticks = if l == 1 { "tick" } else { "ticks" };
                tail.push_str(&format!(", with a time limit of {l} {ticks}"));
            }
            add(Kind::ExperimentGo, code, tail, &name);
        }
    }
    for (kind, code, tail, names) in runs {
        let mut who = names
            .iter()
            .map(|n| format!("`{n}`"))
            .collect::<Vec<_>>()
            .join(", ");
        if names.len() > 1 {
            who = format!("experiments {who}");
        } else {
            who = format!("experiment {who}");
        }
        let setup = kind == Kind::ExperimentSetup;
        out.push(Entry {
            head: format!(
                "Each run of {who} {}",
                if setup { "starts with" } else { "then repeats" }
            ),
            tail,
            setup,
            code,
            kind,
        });
    }
    out
}

fn one_line(code: &str) -> String {
    code.split_whitespace().collect::<Vec<_>>().join(" ")
}

/// Whether button code calls a procedure named `setup` (its words, outside strings and comments).
fn calls_setup(code: &str) -> bool {
    let (tokens, _) = logos_syntax::lex(code);
    tokens
        .iter()
        .any(|t| t.kind == SyntaxKind::IDENT && code[t.span.clone()].eq_ignore_ascii_case("setup"))
}

/// The schedule of some entries in one half: Markdown lines, and the procedures it opened.
pub struct Listed {
    pub text: String,
    /// Lower-case procedure names whose steps were listed or that were called.
    pub procedures: Vec<String>,
    /// Entry code Logos couldn't parse: (head, first error).
    pub problems: Vec<(String, String)>,
}

/// The procedures in `display` are named and not opened: they only change how the world looks.
pub fn list(
    half: &Half,
    entries: &[&Entry],
    interface_globals: &[String],
    display: &HashSet<String>,
) -> Listed {
    let mut w = Walker {
        half,
        display,
        lines: Vec::new(),
        opened: HashMap::new(),
        called: Vec::new(),
        kind: Kind::ExperimentSetup,
    };
    let mut problems = Vec::new();
    let globals: Vec<String> = interface_globals
        .iter()
        .map(|g| g.to_ascii_uppercase())
        .collect();
    let language = logos_syntax::builtin::language();
    for (i, e) in entries.iter().enumerate() {
        // The entry's code as the body of a procedure no model has.
        let wrapped = format!("to logos-odd-entry\n{}\nend\n", e.code);
        let full = parse_with(
            &wrapped,
            &Context {
                language: &language,
                structure: &half.structure,
                interface_globals: &globals,
            },
        );
        if let Some(err) = full.parse.errors.first() {
            problems.push((e.head.clone(), err.message.clone()));
        }
        let refs: HashMap<usize, Target> = full
            .references
            .into_iter()
            .map(|r| (r.span.start, r.target))
            .collect();
        if i > 0 {
            w.lines.push(String::new());
        }
        w.kind = e.kind;
        w.lines.push(format!(
            "{} `{}`{}:",
            e.head,
            short(&one_line(&e.code), QUOTE),
            e.tail
        ));
        let root = full.parse.syntax();
        let Some(body) = root.descendants().find(|n| n.kind() == SyntaxKind::BODY) else {
            continue;
        };
        let before = w.lines.len();
        let mut path = Vec::new();
        w.block(&refs, &body, 0, &[], &mut path, Scope::Entry);
        if w.lines.len() == before {
            w.lines
                .push("- (no procedure of the model, `tick` or extension command)".into());
        }
    }
    Listed {
        text: collapse(&w.lines).join("\n"),
        procedures: w.called,
        problems,
    }
}

/// What a `stop` here would end (NetLogo Dictionary, `stop`): the entry's own code; the
/// procedure whose body this is (`top` when the entry calls it directly, so a forever button or
/// an experiment's go stops too); the agent's turn in an `ask` or a new agent's block; or, in an
/// anonymous procedure or an extension's block, something Logos doesn't describe.
#[derive(Debug, Clone, Copy, PartialEq)]
enum Scope {
    Entry,
    Proc { top: bool },
    Agent,
    Anon,
}

struct Walker<'a> {
    half: &'a Half,
    display: &'a HashSet<String>,
    lines: Vec<String>,
    /// Procedures whose steps were listed, and whether they had any.
    opened: HashMap<String, bool>,
    called: Vec<String>,
    kind: Kind,
}

/// A long run of steps that differ only in their condition and what they call (a chain of
/// `if`s choosing by case or place) says little line by line, so Initialization gives it as one
/// step that says how many there are and what they call. The code keeps the conditions.
pub fn summarize_conditions(text: &str) -> String {
    /// Shorter runs are read one by one.
    const RUN: usize = 8;
    /// Names given before the rest are counted.
    const NAMES: usize = 12;
    let lines: Vec<&str> = text.lines().collect();
    let indent = |l: &str| l.len() - l.trim_start().len();
    // A conditional step with no steps of its own listed under it.
    let conditional = |i: usize| {
        let l = lines[i];
        l.trim_start().starts_with("- `")
            && l.contains(", if `")
            && lines
                .get(i + 1)
                .is_none_or(|next| indent(next) <= indent(l))
    };
    let mut out: Vec<String> = Vec::new();
    let mut i = 0;
    while i < lines.len() {
        let mut j = i;
        while j < lines.len() && conditional(j) && indent(lines[j]) == indent(lines[i]) {
            j += 1;
        }
        if j - i < RUN {
            out.push(lines[i].to_string());
            i += 1;
            continue;
        }
        let mut names: Vec<&str> = Vec::new();
        for l in &lines[i..j] {
            if let Some(name) = l.split('`').nth(1)
                && !names.contains(&name)
            {
                names.push(name);
            }
        }
        let mut called = names
            .iter()
            .take(NAMES)
            .map(|n| format!("`{n}`"))
            .collect::<Vec<_>>()
            .join(", ");
        if names.len() > NAMES {
            called.push_str(&format!(" and {} more", names.len() - NAMES));
        }
        out.push(format!(
            "{}- {} steps, each under its own condition, calling {called}. The first is: {}",
            " ".repeat(indent(lines[i])),
            j - i,
            lines[i].trim_start().trim_start_matches("- "),
        ));
        i = j;
    }
    out.join("\n")
}

/// Runs of the same line made one line that says how many there are. (Code that lists no step,
/// such as a `set`, may stand between them: the count is of calls, not of lines in a row.)
fn collapse(lines: &[String]) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    let mut i = 0;
    while i < lines.len() {
        let mut j = i + 1;
        while j < lines.len() && lines[j] == lines[i] {
            j += 1;
        }
        if j - i > 1 {
            out.push(format!("{} ({} calls)", lines[i], j - i));
        } else {
            out.push(lines[i].clone());
        }
        i = j;
    }
    out
}

impl Walker<'_> {
    fn block(
        &mut self,
        refs: &HashMap<usize, Target>,
        node: &SyntaxNode,
        depth: usize,
        quals: &[String],
        path: &mut Vec<String>,
        scope: Scope,
    ) {
        for child in node.children() {
            match child.kind() {
                SyntaxKind::STATEMENT => self.statement(refs, &child, depth, quals, path, scope),
                SyntaxKind::PARENS => self.block(refs, &child, depth, quals, path, scope),
                _ => {}
            }
        }
    }

    fn statement(
        &mut self,
        refs: &HashMap<usize, Target>,
        st: &SyntaxNode,
        depth: usize,
        quals: &[String],
        path: &mut Vec<String>,
        scope: Scope,
    ) {
        let Some(head) = st
            .children_with_tokens()
            .filter_map(|e| e.into_token())
            .find(|t| t.kind() == SyntaxKind::IDENT)
        else {
            return;
        };
        let at: usize = head.text_range().start().into();
        let word = head.text().to_ascii_lowercase();
        let indent = "  ".repeat(depth);
        let q = |extra: &[String]| -> String {
            let all: Vec<String> = quals.iter().chain(extra).cloned().collect();
            if all.is_empty() {
                String::new()
            } else {
                format!(", {}", all.join(", "))
            }
        };
        let args: Vec<SyntaxNode> = st
            .children()
            .filter(|c| {
                !matches!(
                    c.kind(),
                    SyntaxKind::COMMAND_BLOCK | SyntaxKind::ANON_COMMAND | SyntaxKind::CONCISE
                )
            })
            .collect();
        let blocks: Vec<SyntaxNode> = st
            .children()
            .filter(|c| {
                matches!(
                    c.kind(),
                    SyntaxKind::COMMAND_BLOCK | SyntaxKind::ANON_COMMAND | SyntaxKind::CONCISE
                )
            })
            .collect();
        let arg = |i: usize| -> String {
            args.get(i)
                .map(|a| short(&code_text(a), QUOTE))
                .unwrap_or_default()
        };
        let under = |me: &mut Self, qual: Option<String>, scope: Scope, path: &mut Vec<String>| {
            let mut qs = quals.to_vec();
            qs.extend(qual);
            for b in &blocks {
                me.inner(refs, b, depth, &qs, path, scope);
            }
        };
        // A construct that runs its block for several agents or several times: with two or more
        // steps in the block, the steps go under one line for it, since each agent (or each
        // time) runs all of them in order; with one, the step takes the construct as a
        // qualifier.
        let group = |me: &mut Self, qual: String, scope: Scope, path: &mut Vec<String>| {
            let (len, opened, called) = (me.lines.len(), me.opened.clone(), me.called.clone());
            for b in &blocks {
                me.inner(refs, b, depth + 1, &[], path, scope);
            }
            let prefix = format!("{}- ", "  ".repeat(depth + 1));
            let steps = me.lines[len..]
                .iter()
                .filter(|l| l.starts_with(&prefix))
                .count();
            let mut qs = quals.to_vec();
            qs.push(qual);
            if steps >= 2 {
                me.lines.insert(
                    len,
                    format!("{indent}- {}, the steps below, in order:", qs.join(", ")),
                );
            } else {
                me.lines.truncate(len);
                me.opened = opened;
                me.called = called;
                for b in &blocks {
                    me.inner(refs, b, depth, &qs, path, scope);
                }
            }
        };
        match refs.get(&at) {
            Some(Target::Procedure(p)) => {
                let lower = p.to_ascii_lowercase();
                self.call(&lower, &q(&[]), depth, path, scope);
            }
            Some(Target::Primitive(p)) => match p.as_str() {
                "tick" => self.lines.push(format!(
                    "{indent}- `tick`{}: the tick counter advances by one",
                    q(&[])
                )),
                "tick-advance" => self.lines.push(format!(
                    "{indent}- `tick-advance {}`{}: the tick counter advances by that amount",
                    arg(0),
                    q(&[])
                )),
                "reset-ticks" => self.lines.push(format!(
                    "{indent}- `reset-ticks`{}: the tick counter starts again at 0",
                    q(&[])
                )),
                "stop" if scope != Scope::Anon => {
                    let agents = self.kind == Kind::AgentButton;
                    let then = match self.kind {
                        Kind::Button { forever: true } => ", and the forever button stops",
                        Kind::ExperimentGo => ", and the experiment's run ends",
                        _ => "",
                    };
                    let what = match (scope, path.last()) {
                        (Scope::Agent, _) => {
                            "the agent stops running this `ask` (or new agent's) block".to_owned()
                        }
                        (Scope::Proc { top: true }, Some(p)) if !agents => {
                            format!("`{p}` ends here{then}")
                        }
                        (Scope::Proc { .. }, Some(p)) => format!("`{p}` ends here"),
                        _ if agents => "the button's code ends here for this agent".to_owned(),
                        _ => format!("the code ends here{then}"),
                    };
                    self.lines
                        .push(format!("{indent}- `stop`{}: {what}", q(&[])));
                }
                "run" => self.lines.push(format!(
                    "{indent}- `run {}`{}: runs code given as a value while the model runs; \
                     Logos can't tell which",
                    arg(0),
                    q(&[])
                )),
                "ask" | "ask-concurrent" => {
                    let who = arg(0);
                    let qual = if args.first().is_some_and(|a| self.is_agentset(refs, a)) {
                        format!("by each of `{who}`, in a random order (`{p}`)")
                    } else {
                        format!("by `{who}` (`{p}`)")
                    };
                    group(self, qual, Scope::Agent, path);
                }
                "if" => under(self, Some(format!("if `{}`", arg(0))), scope, path),
                "ifelse" => {
                    // `ifelse c [ a ] [ b ]`, or `(ifelse c1 [ a ] c2 [ b ] [ c ])`.
                    let parts: Vec<SyntaxNode> = st.children().collect();
                    let two = args.len() == 1 && blocks.len() == 2;
                    let mut pending: Option<String> = None;
                    let mut first = true;
                    for n in &parts {
                        if matches!(n.kind(), SyntaxKind::COMMAND_BLOCK) {
                            let qual = match pending.take() {
                                Some(c) if first => format!("if `{c}`"),
                                Some(c) => format!("else, if `{c}`"),
                                None if two => format!("if not `{}`", arg(0)),
                                None => "otherwise (none of the conditions above holds)".into(),
                            };
                            first = false;
                            let mut qs = quals.to_vec();
                            qs.push(qual);
                            self.inner(refs, n, depth, &qs, path, scope);
                        } else {
                            pending = Some(short(&code_text(n), QUOTE));
                        }
                    }
                }
                "while" => {
                    let cond = args
                        .first()
                        .map(|a| short(code_text(a).trim_matches(['[', ']', ' ']), QUOTE))
                        .unwrap_or_default();
                    group(self, format!("repeated while `{cond}`"), scope, path);
                }
                "repeat" => group(self, format!("repeated `{}` times", arg(0)), scope, path),
                "loop" => group(self, "repeated until a `stop` (`loop`)".into(), scope, path),
                "foreach" => {
                    let lists: Vec<String> = (0..args.len()).map(arg).collect();
                    group(
                        self,
                        format!(
                            "for each item of `{}`, in the list's order (`foreach`)",
                            lists.join("` and `")
                        ),
                        Scope::Anon,
                        path,
                    );
                }
                "every" => group(
                    self,
                    format!("at most once every `{}` seconds (`every`)", arg(0)),
                    scope,
                    path,
                ),
                "with-local-randomness" => under(
                    self,
                    Some(
                        "with its random draws kept out of the model's random numbers \
                         (`with-local-randomness`)"
                            .into(),
                    ),
                    scope,
                    path,
                ),
                "without-interruption" => under(self, None, scope, path),
                "carefully" => {
                    for (i, b) in blocks.iter().enumerate() {
                        let mut qs = quals.to_vec();
                        qs.push(if i == 0 {
                            "inside `carefully`".into()
                        } else {
                            "if an error happens in the code before (`carefully`)".into()
                        });
                        self.inner(refs, b, depth, &qs, path, scope);
                    }
                }
                "create-turtles"
                | "crt"
                | "create-ordered-turtles"
                | "cro"
                | "hatch"
                | "sprout" => group(
                    self,
                    format!("by each new turtle (`{p} {}`)", arg(0)),
                    Scope::Agent,
                    path,
                ),
                "let" | "set" | "report" => {}
                ext if ext.contains(':') => {
                    let name = ext.split(':').next().unwrap_or_default();
                    // Data structures' commands (`array:set`, `table:put`) aren't steps.
                    if matches!(name, "array" | "table" | "matrix" | "string") {
                        if !blocks.is_empty() {
                            under(self, Some(format!("inside `{ext}`")), Scope::Anon, path);
                        }
                        return;
                    }
                    self.lines.push(format!(
                        "{indent}- `{ext}`{}: a command of the `{name}` extension",
                        q(&[])
                    ));
                    under(self, Some(format!("inside `{ext}`")), Scope::Anon, path);
                }
                other => {
                    if !blocks.is_empty() {
                        under(self, Some(format!("inside `{other}`")), Scope::Anon, path);
                    }
                }
            },
            Some(Target::BreedPrimitive { pattern, breed })
                if pattern.starts_with("create-")
                    || pattern.starts_with("hatch-")
                    || pattern.starts_with("sprout-") =>
            {
                let qual = format!(
                    "by each new one of the {} (`{word} {}`)",
                    breed.to_ascii_lowercase(),
                    arg(0)
                );
                group(self, qual, Scope::Agent, path);
            }
            _ => {
                if !blocks.is_empty() {
                    under(self, Some(format!("inside `{word}`")), Scope::Anon, path);
                }
            }
        }
    }

    /// A block argument: a command block, an anonymous command, or a procedure named alone.
    fn inner(
        &mut self,
        refs: &HashMap<usize, Target>,
        b: &SyntaxNode,
        depth: usize,
        quals: &[String],
        path: &mut Vec<String>,
        scope: Scope,
    ) {
        if b.kind() == SyntaxKind::CONCISE {
            let tok = b
                .descendants_with_tokens()
                .filter_map(|e| e.into_token())
                .find(|t| t.kind() == SyntaxKind::IDENT);
            if let Some(t) = tok {
                let at: usize = t.text_range().start().into();
                if let Some(Target::Procedure(p)) = refs.get(&at) {
                    let q = if quals.is_empty() {
                        String::new()
                    } else {
                        format!(", {}", quals.join(", "))
                    };
                    self.call(&p.to_ascii_lowercase(), &q, depth, path, Scope::Anon);
                }
            }
            return;
        }
        self.block(refs, b, depth, quals, path, scope);
    }

    /// A call of procedure `name`: its line, and its steps under it the first time.
    fn call(
        &mut self,
        name: &str,
        quals: &str,
        depth: usize,
        path: &mut Vec<String>,
        scope: Scope,
    ) {
        let indent = "  ".repeat(depth);
        let Some(p) = self.half.proc(name) else {
            return;
        };
        if p.reporter {
            return;
        }
        if !self.called.iter().any(|c| c == name) {
            self.called.push(name.to_owned());
        }
        let mut line = format!("{indent}- `{name}`{quals}");
        if path.iter().any(|x| x == name) {
            line.push_str(" (it is called again from within itself)");
            self.lines.push(line);
            return;
        }
        if let Some(&had) = self.opened.get(name) {
            if had {
                line.push_str(" (its steps are listed above)");
            }
            self.lines.push(line);
            return;
        }
        if depth >= MAX_DEPTH {
            line.push_str(" (this list doesn't go deeper)");
            self.lines.push(line);
            return;
        }
        if self.display.contains(name) {
            line.push_str(" (only changes how the world looks; not opened here)");
            self.lines.push(line);
            return;
        }
        let reporters = self.reporters_in(p.file, p.body.as_ref());
        if !reporters.is_empty() {
            let shown: Vec<String> = reporters.iter().take(6).map(|r| format!("`{r}`")).collect();
            let more = reporters.len().saturating_sub(6);
            line.push_str(&format!(
                " (uses the reporter{} {}{})",
                if reporters.len() == 1 { "" } else { "s" },
                shown.join(", "),
                if more > 0 {
                    format!(" and {more} more")
                } else {
                    String::new()
                }
            ));
        }
        self.lines.push(line);
        let before = self.lines.len();
        self.opened.insert(name.to_owned(), false);
        if let Some(body) = p.body.clone() {
            let file = p.file;
            let refs = self.half.files[file].refs.clone();
            path.push(name.to_owned());
            let inner_scope = Scope::Proc {
                top: scope == Scope::Entry,
            };
            self.block(&refs, &body, depth + 1, &[], path, inner_scope);
            path.pop();
        }
        let had = self.lines.len() > before;
        self.opened.insert(name.to_owned(), had);
    }

    /// The model's reporters a body names, in order, without repeats.
    fn reporters_in(&self, file: usize, body: Option<&SyntaxNode>) -> Vec<String> {
        let Some(body) = body else { return Vec::new() };
        let refs = &self.half.files[file].refs;
        let mut out: Vec<String> = Vec::new();
        for t in body
            .descendants_with_tokens()
            .filter_map(|e| e.into_token())
            .filter(|t| t.kind() == SyntaxKind::IDENT)
        {
            let at: usize = t.text_range().start().into();
            if let Some(Target::Procedure(p)) = refs.get(&at) {
                let lower = p.to_ascii_lowercase();
                if self.half.proc(&lower).is_some_and(|p| p.reporter) && !out.contains(&lower) {
                    out.push(lower);
                }
            }
        }
        out
    }

    /// Whether an expression is certainly a set of agents: a breed's plural name, or a
    /// primitive that reports an agentset.
    fn is_agentset(&self, refs: &HashMap<usize, Target>, node: &SyntaxNode) -> bool {
        let mut n = node.clone();
        while n.kind() == SyntaxKind::PARENS {
            match n.children().next() {
                Some(c) => n = c,
                None => return false,
            }
        }
        let Some(head) = n
            .children_with_tokens()
            .filter_map(|e| e.into_token())
            .find(|t| t.kind() == SyntaxKind::IDENT)
        else {
            return false;
        };
        let at: usize = head.text_range().start().into();
        match refs.get(&at) {
            Some(Target::BreedPrimitive { pattern, .. }) => pattern.contains("<breeds>"),
            Some(Target::Primitive(p)) => logos_syntax::builtin::language()
                .returns
                .get(p.as_str())
                .is_some_and(|r| r.name.ends_with("set")),
            _ => false,
        }
    }
}

/// The Interface globals (lower case) the listed procedures and the entries' code read.
pub fn globals_read(
    half: &Half,
    procedures: &[String],
    interface_globals: &[String],
) -> Vec<String> {
    let wanted: HashSet<String> = interface_globals
        .iter()
        .map(|g| g.to_ascii_uppercase())
        .collect();
    let mut out: BTreeSet<String> = BTreeSet::new();
    // Every procedure the listed ones reach, reporters included.
    let mut reach: Vec<String> = procedures.to_vec();
    let mut i = 0;
    while i < reach.len() {
        if let Some(proc) = half.proc(&reach[i]) {
            let span = proc.span();
            let mut called: Vec<String> = half.files[proc.file]
                .refs
                .iter()
                .filter(|(at, _)| span.contains(at))
                .filter_map(|(_, t)| match t {
                    Target::Procedure(p) => Some(p.to_ascii_lowercase()),
                    _ => None,
                })
                .collect();
            called.sort();
            for c in called {
                if !reach.contains(&c) {
                    reach.push(c);
                }
            }
        }
        i += 1;
    }
    for p in &reach {
        let Some(proc) = half.proc(p) else { continue };
        let span = proc.span();
        for (at, t) in &half.files[proc.file].refs {
            if span.contains(at)
                && let Target::Global(g) = t
                && wanted.contains(g)
            {
                out.insert(g.to_ascii_lowercase());
            }
        }
    }
    out.into_iter().collect()
}

#[cfg(test)]
mod summarize_tests {
    #[test]
    fn a_long_chain_of_conditions_is_one_step() {
        let mut text = String::from("The button runs `setup`:\n- `setup`");
        for n in 0..9 {
            text.push_str(&format!("\n  - `make-town`, if `place = {n}`"));
        }
        text.push_str("\n  - `finish`");
        let out = super::summarize_conditions(&text);
        assert_eq!(
            out,
            "The button runs `setup`:\n- `setup`\n  - 9 steps, each under its own condition, \
             calling `make-town`. The first is: `make-town`, if `place = 0`\n  - `finish`"
        );
        let short = "- `a`, if `x`\n- `b`, if `y`";
        assert_eq!(super::summarize_conditions(short), short);
    }
}

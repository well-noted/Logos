//! A concept chart drafted from the code: the time step `go` runs, broken
//! into a few concepts a person reads at a glance, as the chart's own edits ([`ConceptEdit`])
//! so the app applies them as one change that can be undone, and the user then merges, splits,
//! turns into notes or drops what the draft got wrong.
//!
//! The draft follows `go`'s body: each procedure it runs is a step; the procedures one `ask`
//! runs together are one concept standing for all of them (its parts); `ask X with [ R ]` and
//! `if C [ ... ]` are decisions with the steps they guard on their "yes" branch; a branch with
//! no step in it (bookkeeping such as `if month = 1 [ set storms-this-year 0 ]`) is left out;
//! a run of `if x = "a" [ ... ]` on one variable or reporter, each with a string of its own,
//! is one decision with an outcome for each string whose block runs a step;
//! procedures that only change how the view looks (`pcolor`, `color`, labels) go in a note
//! beside the flow. Each concept stands for the code it was drafted from, so it is bound from
//! the start.

use std::collections::{BTreeMap, BTreeSet};

use logos_syntax::{SyntaxKind, lex};

use super::concept::{ConceptEdit, ConceptKind};
use super::{BlockKind, Diagram, EdgeKind, FlowFile, PlannedBlock};

/// One statement of `go` that matters to the chart.
#[derive(Debug, Clone, PartialEq)]
enum Stmt {
    /// A command procedure, run by `agents` (`patches`), or by the observer.
    Call {
        proc: String,
        agents: Option<String>,
    },
    /// The procedures one `ask` runs together.
    Ask { agents: String, body: Vec<Stmt> },
    /// `if C [ yes ]`, `ifelse C [ yes ] [ no ]`, or `ask X with [ C ] [ yes ]`.
    If {
        condition: String,
        agents: Option<String>,
        yes: Vec<Stmt>,
        no: Vec<Stmt>,
    },
}

/// Reads the statements of a bracket-free run of tokens, from `i` to `end` (exclusive).
struct Reader<'a> {
    code: &'a str,
    tokens: Vec<logos_syntax::Token>,
    commands: &'a BTreeSet<String>,
}

impl Reader<'_> {
    fn word(&self, i: usize) -> String {
        self.tokens
            .get(i)
            .filter(|t| t.kind == SyntaxKind::IDENT)
            .map(|t| self.code[t.span.clone()].to_ascii_lowercase())
            .unwrap_or_default()
    }

    fn kind(&self, i: usize) -> Option<SyntaxKind> {
        self.tokens.get(i).map(|t| t.kind)
    }

    /// The bracket that closes the one at `open`.
    fn close(&self, open: usize, end: usize) -> usize {
        let mut depth = 0usize;
        for j in open..end {
            match self.kind(j) {
                Some(SyntaxKind::L_BRACKET) => depth += 1,
                Some(SyntaxKind::R_BRACKET) => {
                    depth -= 1;
                    if depth == 0 {
                        return j;
                    }
                }
                _ => {}
            }
        }
        end
    }

    fn text(&self, from: usize, to: usize) -> String {
        if from >= to {
            return String::new();
        }
        let s = &self.code[self.tokens[from].span.start..self.tokens[to - 1].span.end];
        s.split_whitespace().collect::<Vec<_>>().join(" ")
    }

    /// The first bracket at this level from `i`.
    fn next_open(&self, i: usize, end: usize) -> Option<usize> {
        (i..end).find(|&j| self.kind(j) == Some(SyntaxKind::L_BRACKET))
    }

    fn read(&self, mut i: usize, end: usize, agents: Option<&str>) -> Vec<Stmt> {
        let mut out = Vec::new();
        while i < end {
            let w = self.word(i);
            match (w.as_str(), self.kind(i)) {
                ("if" | "ifelse" | "ifelse-value", _) => {
                    let Some(open) = self.next_open(i + 1, end) else {
                        break;
                    };
                    let close = self.close(open, end);
                    let yes = self.read(open + 1, close, agents);
                    let mut next = close + 1;
                    let mut no = Vec::new();
                    if w == "ifelse" && self.kind(next) == Some(SyntaxKind::L_BRACKET) {
                        let c2 = self.close(next, end);
                        no = self.read(next + 1, c2, agents);
                        next = c2 + 1;
                    }
                    out.push(Stmt::If {
                        condition: self.text(i + 1, open),
                        agents: agents.map(str::to_owned),
                        yes,
                        no,
                    });
                    i = next;
                }
                ("ask", _) => {
                    // The agents run to the block of commands; a block right after `with` (or
                    // the like) is part of which agents.
                    let mut j = i + 1;
                    let mut filter: Option<(usize, usize)> = None;
                    let body = loop {
                        let Some(open) = self.next_open(j, end) else {
                            break None;
                        };
                        let close = self.close(open, end);
                        if self.word(open - 1).starts_with("with") {
                            filter = Some((open + 1, close));
                            j = close + 1;
                            continue;
                        }
                        break Some((open, close));
                    };
                    let Some((open, close)) = body else {
                        break;
                    };
                    let who_end = filter.map_or(open, |(s, _)| s - 2);
                    let who = self.text(i + 1, who_end.max(i + 1));
                    let inner = self.read(open + 1, close, Some(&who));
                    match filter {
                        Some((s, e)) => out.push(Stmt::If {
                            condition: self.text(s, e),
                            agents: Some(who),
                            yes: inner,
                            no: Vec::new(),
                        }),
                        None => out.push(Stmt::Ask {
                            agents: who,
                            body: inner,
                        }),
                    }
                    i = close + 1;
                }
                (_, Some(SyntaxKind::L_BRACKET)) => {
                    // A block of another command (`repeat 4 [ ... ]`, `with-local-randomness`):
                    // its steps run here.
                    let close = self.close(i, end);
                    out.extend(self.read(i + 1, close, agents));
                    i = close + 1;
                }
                (w, Some(SyntaxKind::IDENT)) if self.commands.contains(w) => {
                    out.push(Stmt::Call {
                        proc: w.to_owned(),
                        agents: agents.map(str::to_owned),
                    });
                    i += 1;
                }
                _ => i += 1,
            }
        }
        out
    }
}

/// `go`'s statements, or none when the code has no `go`.
fn statements(code: &str, commands: &BTreeSet<String>) -> Vec<Stmt> {
    let (tokens, _) = lex(code);
    let tokens: Vec<_> = tokens
        .into_iter()
        .filter(|t| !matches!(t.kind, SyntaxKind::WHITESPACE | SyntaxKind::COMMENT))
        .collect();
    let r = Reader {
        code,
        tokens,
        commands,
    };
    let Some(start) = (0..r.tokens.len()).find(|&i| r.word(i) == "to" && r.word(i + 1) == "go")
    else {
        return Vec::new();
    };
    let end = (start..r.tokens.len())
        .find(|&i| r.word(i) == "end")
        .unwrap_or(r.tokens.len());
    r.read(start + 2, end, None)
}

/// A name of the code in plain words: `harvest-and-sell-wheat` is "Harvest and sell wheat".
pub fn humanized(name: &str) -> String {
    let words: Vec<&str> = name
        .trim_end_matches('?')
        .split(['-', '_'])
        .filter(|w| !w.is_empty())
        .collect();
    let mut s = words.join(" ");
    if let Some(c) = s.get(0..1) {
        s.replace_range(0..1, &c.to_uppercase());
    }
    s
}

/// One name for several steps, sharing their words: `update-moisture`, `update-cover`,
/// `erode-topsoil`, `restore-topsoil` are "Update moisture and cover; erode and restore topsoil".
pub fn joined_name(names: &[String]) -> String {
    let split: Vec<Vec<String>> = names
        .iter()
        .map(|n| {
            n.trim_end_matches('?')
                .split(['-', '_'])
                .filter(|w| !w.is_empty())
                .map(str::to_owned)
                .collect()
        })
        .collect();
    let mut groups: Vec<String> = Vec::new();
    let mut i = 0;
    while i < split.len() {
        let w = &split[i];
        // A run sharing the first word (update moisture, update cover).
        let mut j = i + 1;
        while j < split.len() && split[j].len() > 1 && w.len() > 1 && split[j][0] == w[0] {
            j += 1;
        }
        if j > i + 1 {
            let rest: Vec<String> = split[i..j].iter().map(|s| s[1..].join(" ")).collect();
            groups.push(format!("{} {}", w[0], and_list(&rest)));
            i = j;
            continue;
        }
        // A run sharing the last word (erode topsoil, restore topsoil).
        let mut j = i + 1;
        while j < split.len() && split[j].len() > 1 && w.len() > 1 && split[j].last() == w.last() {
            j += 1;
        }
        if j > i + 1 {
            let first: Vec<String> = split[i..j]
                .iter()
                .map(|s| s[..s.len() - 1].join(" "))
                .collect();
            groups.push(format!("{} {}", and_list(&first), w.last().unwrap()));
            i = j;
            continue;
        }
        groups.push(w.join(" "));
        i += 1;
    }
    let s = groups.join("; ");
    let mut s = s.to_owned();
    if let Some(c) = s.get(0..1) {
        s.replace_range(0..1, &c.to_uppercase());
    }
    s
}

fn and_list(items: &[String]) -> String {
    match items {
        [] => String::new(),
        [one] => one.clone(),
        [rest @ .., last] => format!("{} and {last}", rest.join(", ")),
    }
}

const MONTHS: [&str; 12] = [
    "January",
    "February",
    "March",
    "April",
    "May",
    "June",
    "July",
    "August",
    "September",
    "October",
    "November",
    "December",
];

/// A decision's question from its condition: `month = 7` is "July?", `debt-too-high?` is
/// "Debt too high?", anything else is the condition with a question mark.
pub fn question(condition: &str) -> String {
    let c = condition.trim();
    let c = c.trim_start_matches('(').trim_end_matches(')').trim();
    let parts: Vec<&str> = c.split_whitespace().collect();
    if let [v, "=", n] = parts.as_slice()
        && v.eq_ignore_ascii_case("month")
        && let Ok(m) = n.parse::<usize>()
        && (1..=12).contains(&m)
    {
        return format!("{}?", MONTHS[m - 1]);
    }
    if parts.len() == 1 && c.ends_with('?') {
        return format!("{}?", humanized(c));
    }
    if c.ends_with('?') {
        c.to_owned()
    } else {
        format!("{c}?")
    }
}

/// NetLogo's color names, which are values rather than formulas.
pub const COLORS: [&str; 16] = [
    "black",
    "gray",
    "white",
    "red",
    "orange",
    "brown",
    "yellow",
    "green",
    "lime",
    "turquoise",
    "cyan",
    "sky",
    "blue",
    "violet",
    "magenta",
    "pink",
];

/// Variables that only say how the view looks.
const DISPLAY: [&str; 9] = [
    "PCOLOR",
    "COLOR",
    "LABEL",
    "PLABEL",
    "LABEL-COLOR",
    "PLABEL-COLOR",
    "SHAPE",
    "SIZE",
    "HIDDEN?",
];

/// The variables procedure `name` sets, upper case, or `None` when it runs a procedure of the
/// model (`commands`) or isn't in `code`.
fn sets_of(code: &str, name: &str, commands: &BTreeSet<String>) -> Option<Vec<String>> {
    let (tokens, _) = lex(code);
    let words: Vec<String> = tokens
        .iter()
        .filter(|t| t.kind == SyntaxKind::IDENT)
        .map(|t| code[t.span.clone()].to_ascii_lowercase())
        .collect();
    let start = (0..words.len())
        .find(|&i| words[i] == "to" && words.get(i + 1).map(String::as_str) == Some(name))?;
    let end = (start..words.len()).find(|&i| words[i] == "end")?;
    let body = &words[start + 2..end];
    if body.iter().any(|w| commands.contains(w)) {
        return None;
    }
    Some(
        body.windows(2)
            .filter(|w| w[0] == "set")
            .map(|w| w[1].to_ascii_uppercase())
            .collect(),
    )
}

/// A step of the draft: what the chart shows, and the code it stands for.
#[derive(Debug, Clone, PartialEq)]
enum Node {
    Step {
        name: String,
        procs: Vec<String>,
        agents: Option<String>,
    },
    Decision {
        question: String,
        code: Option<String>,
        agents: Option<String>,
        yes: Vec<Node>,
        no: Vec<Node>,
    },
    /// A decision with outcomes: each one's label and the steps it runs.
    Choice {
        question: String,
        code: Option<String>,
        agents: Option<String>,
        branches: Vec<(String, Vec<Node>)>,
    },
}

/// What a condition `x = "a"` (or `"a" = x`) tests and the string: `("x", "a")`.
fn equals_string(condition: &str) -> Option<(String, String)> {
    let c = condition.trim();
    let c = c
        .strip_prefix('(')
        .and_then(|c| c.strip_suffix(')'))
        .unwrap_or(c);
    let (a, b) = c.split_once('=')?;
    let (a, b) = (a.trim(), b.trim());
    let lit = |t: &str| {
        let inner = t.strip_prefix('"')?.strip_suffix('"')?;
        (!inner.is_empty() && !inner.contains(['"', '\\'])).then(|| inner.to_owned())
    };
    let word = |t: &str| {
        (!t.is_empty() && !t.contains([' ', '"', '[', ']', '(', ')', '<', '>', '!']))
            .then(|| t.to_ascii_lowercase())
    };
    match (lit(a), lit(b)) {
        (None, Some(l)) => Some((word(a)?, l)),
        (Some(l), None) => Some((word(b)?, l)),
        _ => None,
    }
}

/// How many statements from the start of `stmts` are one choice: `if x = "a" [ ... ]`, each
/// on the same `x` and run by the same agents, with no `else` and a string of its own; at
/// least two, or none.
fn choice_run(stmts: &[Stmt]) -> usize {
    let test = |s: &Stmt| match s {
        Stmt::If {
            condition,
            agents,
            no,
            ..
        } if no.is_empty() => equals_string(condition).map(|(x, l)| (x, l, agents.clone())),
        _ => None,
    };
    let Some((x, first, agents)) = test(&stmts[0]) else {
        return 0;
    };
    let mut labels = vec![first];
    let mut n = 1;
    while let Some((y, l, a)) = stmts.get(n).and_then(test) {
        if y != x || a != agents || labels.contains(&l) {
            break;
        }
        labels.push(l);
        n += 1;
    }
    if n >= 2 { n } else { 0 }
}

/// The draft's edits for a chart `f` whose model's diagram is `d` and code is `code`: removing
/// the chart's steps and decisions when `replace` (its states, agent types and notes stay), and
/// adding the drafted ones, linked to the code, with a note of what the time step also does.
/// Empty when the code has no `go`.
pub fn draft(f: &FlowFile, d: &Diagram, code: &str, replace: bool) -> Vec<ConceptEdit> {
    let procs: BTreeMap<String, &super::Block> = d
        .blocks
        .iter()
        .filter(|b| b.id.starts_with("proc:"))
        .map(|b| (b.name.to_ascii_lowercase(), b))
        .collect();
    let commands: BTreeSet<String> = procs
        .iter()
        .filter(|(_, b)| b.kind == BlockKind::Process)
        .map(|(n, _)| n.clone())
        .collect();
    let stmts = statements(code, &commands);
    if stmts.is_empty() {
        return Vec::new();
    }
    // A procedure that only changes how the view looks goes beside the flow: every variable
    // it sets is one of the view's, and it runs no procedure of the model.
    let display = |p: &str| {
        let sets = sets_of(code, p, &commands);
        sets.is_some_and(|s| !s.is_empty() && s.iter().all(|v| DISPLAY.contains(&v.as_str())))
    };
    let mut aside: Vec<String> = Vec::new();
    #[allow(clippy::type_complexity)]
    fn nodes(
        stmts: &[Stmt],
        display: &dyn Fn(&str) -> bool,
        aside: &mut Vec<String>,
        subject: &dyn Fn(&str) -> (String, Option<String>),
    ) -> Vec<Node> {
        let mut out = Vec::new();
        let mut i = 0;
        while i < stmts.len() {
            let run = choice_run(&stmts[i..]);
            if run > 0 {
                let mut x = String::new();
                let mut agents = None;
                let mut branches = Vec::new();
                for st in &stmts[i..i + run] {
                    if let Stmt::If {
                        condition,
                        agents: a,
                        yes,
                        ..
                    } = st
                        && let Some((v, label)) = equals_string(condition)
                    {
                        x = v;
                        agents = a.clone();
                        let inner = nodes(yes, display, aside, subject);
                        // An outcome running no step (bookkeeping) is left out.
                        if !inner.is_empty() {
                            branches.push((label, inner));
                        }
                    }
                }
                if branches.len() >= 2 {
                    let (question, code) = subject(&x);
                    out.push(Node::Choice {
                        question,
                        code,
                        agents,
                        branches,
                    });
                    i += run;
                    continue;
                }
            }
            let s = &stmts[i];
            i += 1;
            match s {
                Stmt::Call { proc, agents } => {
                    if display(proc) {
                        aside.push(proc.clone());
                    } else {
                        out.push(Node::Step {
                            name: humanized(proc),
                            procs: vec![proc.clone()],
                            agents: agents.clone(),
                        });
                    }
                }
                Stmt::Ask { agents, body } => {
                    let inner = nodes(body, display, aside, subject);
                    // The steps one ask runs together are one concept.
                    let all_steps = inner.iter().all(|n| matches!(n, Node::Step { .. }));
                    if all_steps && inner.len() > 1 {
                        let procs: Vec<String> = inner
                            .iter()
                            .flat_map(|n| match n {
                                Node::Step { procs, .. } => procs.clone(),
                                Node::Decision { .. } | Node::Choice { .. } => Vec::new(),
                            })
                            .collect();
                        out.push(Node::Step {
                            name: joined_name(&procs),
                            procs,
                            agents: Some(agents.clone()),
                        });
                    } else {
                        out.extend(inner);
                    }
                }
                Stmt::If {
                    condition,
                    agents,
                    yes,
                    no,
                } => {
                    let (yes, no) = (
                        nodes(yes, display, aside, subject),
                        nodes(no, display, aside, subject),
                    );
                    // Bookkeeping: no step is guarded, so the decision is not drawn.
                    if yes.is_empty() && no.is_empty() {
                        continue;
                    }
                    let one = condition.trim();
                    let code =
                        (!one.contains(' ')).then(|| format!("proc:{}", one.to_ascii_uppercase()));
                    out.push(Node::Decision {
                        question: question(condition),
                        code,
                        agents: agents.clone(),
                        yes,
                        no,
                    });
                }
            }
        }
        out
    }
    // What a choice tests, in plain words, and the block of the code it stands for: a
    // reporter (Build code's `the-<reporter>` is the reporter's answer) or a variable.
    let subject = |x: &str| -> (String, Option<String>) {
        let up = x.to_ascii_uppercase();
        let reporter = |n: &str| {
            procs
                .get(n)
                .filter(|b| b.kind == BlockKind::Reporter)
                .map(|b| b.id.clone())
        };
        if let Some(id) = x
            .strip_prefix("the-")
            .and_then(reporter)
            .or_else(|| reporter(x))
        {
            let name = id.trim_start_matches("proc:").to_ascii_lowercase();
            return (humanized(&name), Some(id));
        }
        let var = d
            .blocks
            .iter()
            .filter(|b| b.id.starts_with("var:") && b.id.ends_with(&format!(":{up}")))
            .map(|b| b.id.clone())
            .collect::<Vec<_>>();
        (humanized(x), (var.len() == 1).then(|| var[0].clone()))
    };
    let flow = nodes(&stmts, &display, &mut aside, &subject);
    let present: BTreeSet<&str> = d.blocks.iter().map(|b| b.id.as_str()).collect();

    let mut edits = Vec::new();
    if replace {
        let ids: Vec<String> = f
            .planned
            .iter()
            .filter(|p| {
                super::concept::is_concept(&p.id)
                    && matches!(p.kind, BlockKind::Process | BlockKind::Decision)
            })
            .map(|p| p.id.clone())
            .collect();
        if !ids.is_empty() {
            edits.push(ConceptEdit::Remove { ids });
        }
    }
    let mut next = super::concept::next_id(f)
        .trim_start_matches("concept:")
        .parse::<u32>()
        .unwrap_or(1);
    let mut id = || {
        let s = format!("concept:{next}");
        next += 1;
        s
    };
    // Who runs a step says whether it is natural or social: agents (turtles, breeds) act;
    // the patches and the world are nature, except a market or a price.
    let breeds: BTreeSet<String> = d
        .blocks
        .iter()
        .filter(|b| {
            b.kind == BlockKind::Agent && b.id != "agent:PATCHES" && b.id != "agent:OBSERVER"
        })
        .map(|b| b.name.to_ascii_lowercase())
        .collect();
    let social = |name: &str, agents: &Option<String>| {
        let a = agents
            .as_deref()
            .unwrap_or("")
            .split_whitespace()
            .next()
            .unwrap_or("")
            .to_ascii_lowercase();
        let n = name.to_ascii_lowercase();
        breeds.contains(&a)
            || a == "turtles"
            || ["price", "market", "sell", "buy", "trade", "policy", "tax"]
                .iter()
                .any(|w| n.contains(w))
    };
    let owner_of = |agents: &Option<String>| -> Option<String> {
        let a = agents
            .as_deref()?
            .split_whitespace()
            .next()?
            .to_ascii_lowercase();
        if a == "patches" {
            return Some("agent:PATCHES".into());
        }
        let b = d
            .blocks
            .iter()
            .find(|b| b.kind == BlockKind::Agent && b.name.eq_ignore_ascii_case(&a))?;
        Some(b.id.clone())
    };

    // Places: down a spine; a decision's "no" branch beside it, to the right.
    const STEP: f64 = 110.0;
    const SIDE: f64 = 240.0;
    struct Placed {
        first: String,
        // The ends that lead on to what comes next, with the kind of edge from each (and an
        // outcome's label).
        ends: Vec<(String, EdgeKind, Option<String>)>,
    }
    #[allow(clippy::too_many_arguments)]
    fn place(
        seq: &[Node],
        x: f64,
        y: &mut f64,
        id: &mut dyn FnMut() -> String,
        edits: &mut Vec<ConceptEdit>,
        present: &BTreeSet<&str>,
        social: &dyn Fn(&str, &Option<String>) -> bool,
        owner_of: &dyn Fn(&Option<String>) -> Option<String>,
    ) -> Option<Placed> {
        let mut first: Option<String> = None;
        let mut ends: Vec<(String, EdgeKind, Option<String>)> = Vec::new();
        for n in seq {
            let me = id();
            let (kind, role, name, owner) = match n {
                Node::Step {
                    name,
                    agents,
                    procs,
                } => {
                    let (k, role) = if social(&procs.join(" "), agents) {
                        ConceptKind::Social.block_kind()
                    } else {
                        ConceptKind::Natural.block_kind()
                    };
                    (k, role, name.clone(), owner_of(agents))
                }
                Node::Decision {
                    question, agents, ..
                }
                | Node::Choice {
                    question, agents, ..
                } => {
                    let (k, role) = ConceptKind::Decision.block_kind();
                    (k, role, question.clone(), owner_of(agents))
                }
            };
            let code = match n {
                Node::Step { procs, .. } if procs.len() == 1 => {
                    Some(format!("proc:{}", procs[0].to_ascii_uppercase()))
                }
                Node::Decision { code, .. } | Node::Choice { code, .. } => code.clone(),
                _ => None,
            }
            .filter(|c| present.contains(c.as_str()));
            edits.push(ConceptEdit::Add {
                block: PlannedBlock {
                    id: me.clone(),
                    kind,
                    name,
                    owner,
                    detail: None,
                    x,
                    y: *y,
                    note: None,
                    role,
                    description: None,
                    code,
                    slider: false,
                    conventions: Vec::new(),
                    style: None,
                },
            });
            if let Node::Step { procs, .. } = n
                && procs.len() > 1
            {
                let parts: Vec<String> = procs
                    .iter()
                    .map(|p| format!("proc:{}", p.to_ascii_uppercase()))
                    .filter(|c| present.contains(c.as_str()))
                    .collect();
                edits.push(ConceptEdit::Parts {
                    id: me.clone(),
                    parts,
                });
            }
            for (from, kind, label) in ends.drain(..) {
                edits.push(ConceptEdit::Connect {
                    from,
                    to: me.clone(),
                    kind: Some(kind),
                    sign: None,
                    label,
                });
            }
            first.get_or_insert(me.clone());
            *y += STEP;
            match n {
                Node::Step { .. } => ends.push((me, EdgeKind::LeadsTo, None)),
                Node::Choice { branches, .. } => {
                    // The outcomes side by side, the first in the decision's column.
                    let top = *y;
                    let mut bottom = top;
                    for (k, (label, seq)) in branches.iter().enumerate() {
                        let mut by = top;
                        let x = x + SIDE * k as f64;
                        let placed = place(seq, x, &mut by, id, edits, present, social, owner_of);
                        bottom = bottom.max(by);
                        if let Some(p) = placed {
                            edits.push(ConceptEdit::Connect {
                                from: me.clone(),
                                to: p.first,
                                kind: Some(EdgeKind::Outcome),
                                sign: None,
                                label: Some(label.clone()),
                            });
                            ends.extend(p.ends);
                        }
                    }
                    *y = bottom;
                }
                Node::Decision { yes, no, .. } => {
                    let top = *y;
                    let mut yy = top;
                    let yes_p = place(yes, x, &mut yy, id, edits, present, social, owner_of);
                    let mut ny = top;
                    let no_p = place(no, x + SIDE, &mut ny, id, edits, present, social, owner_of);
                    *y = yy.max(ny);
                    match yes_p {
                        Some(p) => {
                            edits.push(ConceptEdit::Connect {
                                from: me.clone(),
                                to: p.first,
                                kind: Some(EdgeKind::Yes),
                                sign: None,
                                label: None,
                            });
                            ends.extend(p.ends);
                        }
                        None => ends.push((me.clone(), EdgeKind::Yes, None)),
                    }
                    match no_p {
                        Some(p) => {
                            edits.push(ConceptEdit::Connect {
                                from: me.clone(),
                                to: p.first,
                                kind: Some(EdgeKind::No),
                                sign: None,
                                label: None,
                            });
                            ends.extend(p.ends);
                        }
                        None => ends.push((me, EdgeKind::No, None)),
                    }
                }
            }
        }
        Some(Placed {
            first: first?,
            ends,
        })
    }
    let mut y = 0.0;
    let placed = place(
        &flow, 0.0, &mut y, &mut id, &mut edits, &present, &social, &owner_of,
    );
    // The flow's last ends lead back to go through the chart's loop, which the view draws; a
    // decision's missing branch is one of them, so none of these edges is drawn.
    drop(placed);
    if !aside.is_empty() {
        let (k, role) = ConceptKind::Note.block_kind();
        let names: Vec<String> = aside.iter().map(|p| humanized(p)).collect();
        edits.push(ConceptEdit::Add {
            block: PlannedBlock {
                id: id(),
                kind: k,
                name: format!(
                    "Each time step go also runs, for the view: {}.",
                    and_list(&names).to_lowercase()
                ),
                owner: None,
                detail: None,
                x: SIDE * 2.0,
                y: 0.0,
                note: None,
                role,
                description: None,
                code: None,
                slider: false,
                conventions: Vec::new(),
                style: None,
            },
        });
    }
    edits
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn names_and_questions_in_plain_words() {
        assert_eq!(
            humanized("harvest-and-sell-wheat"),
            "Harvest and sell wheat"
        );
        assert_eq!(
            joined_name(
                &[
                    "update-moisture",
                    "update-cover",
                    "erode-topsoil",
                    "restore-topsoil"
                ]
                .map(String::from)
            ),
            "Update moisture and cover; erode and restore topsoil"
        );
        assert_eq!(
            joined_name(&["weather", "plow-land"].map(String::from)),
            "Weather; plow land"
        );
        assert_eq!(question("month = 7"), "July?");
        assert_eq!(question("debt-too-high?"), "Debt too high?");
        assert_eq!(question("any? fields"), "any? fields?");
    }
}

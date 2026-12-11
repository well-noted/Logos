//! What `setup` starts the model with, for the concept chart's Setup box:
//! each variable it gives a value, who owns it (the globals, the patches, an agent type), and
//! where the value comes from: a widget on the Interface, a number or other value, data read
//! from a file, or a formula of other values, with the line's own comment as a note; and how
//! many of each agent type it makes.
//!
//! It reads `setup`'s lines and the procedures it runs that `go` doesn't (`read-data`,
//! `setup-calendar`), each line `set <variable> <value>` to the end of its line or of its
//! brackets, as models are written; `ask`, `create-`, `sprout-` and `hatch-` say whose variables
//! the lines in their blocks set. A variable set more than once shows where its value can come
//! from first (data before a widget before a formula before a plain value).

use std::collections::{BTreeMap, BTreeSet};

use logos_syntax::{SyntaxKind, Token, lex};
use serde::{Deserialize, Serialize};

use super::{BlockKind, Diagram, EdgeKind};

/// Where a starting value comes from.
#[derive(
    Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize, schemars::JsonSchema,
)]
#[serde(rename_all = "camelCase")]
pub enum Source {
    /// Data read from a file, in a procedure that reads one.
    Data,
    /// A slider, chooser, switch or input box (`widget` names which).
    Widget,
    /// An expression of other values.
    Formula,
    /// A number, a word, a list, a color or `nobody`.
    Value,
}

/// One variable `setup` gives a value.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct Start {
    /// The agent block that owns it (`agent:OBSERVER` for a global).
    pub owner: String,
    pub variable: String,
    pub source: Source,
    /// The value as written (`initial-topsoil`, `40`, `800 * initial-farm-size`).
    pub value: String,
    /// For a widget: its kind (`slider`, `chooser`, `switch`, `input box`).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub widget: Option<String>,
    /// The procedure setup runs that sets it, when not setup itself (`read-data`).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub via: Option<String>,
    /// The comment at the end of its line.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub note: Option<String>,
}

/// How many agents of a type setup makes.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct Count {
    pub owner: String,
    pub count: String,
}

/// What setup starts the model with.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct Setup {
    pub starts: Vec<Start>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub counts: Vec<Count>,
}

struct Reader<'a> {
    code: &'a str,
    tokens: Vec<Token>,
    /// Each procedure's body: from after its name (and parameters) to its `end`.
    bodies: BTreeMap<String, (usize, usize)>,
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

    fn line_of(&self, i: usize) -> usize {
        self.code[..self.tokens[i].span.start].matches('\n').count()
    }

    /// The tokens of a value from `i`: to the end of its line, or past the brackets it opens.
    fn value_end(&self, i: usize, end: usize) -> usize {
        let line = self.line_of(i);
        let mut j = i;
        while j < end {
            match self.kind(j) {
                Some(SyntaxKind::COMMENT) => return j,
                Some(SyntaxKind::L_BRACKET) | Some(SyntaxKind::L_PAREN) => {
                    let close = if self.kind(j) == Some(SyntaxKind::L_BRACKET) {
                        self.close(j, end)
                    } else {
                        self.close_paren(j, end)
                    };
                    j = close + 1;
                    continue;
                }
                Some(SyntaxKind::R_BRACKET) => return j,
                _ => {}
            }
            if self.line_of(j) != line {
                return j;
            }
            j += 1;
        }
        end
    }

    fn close_paren(&self, open: usize, end: usize) -> usize {
        let mut depth = 0usize;
        for j in open..end {
            match self.kind(j) {
                Some(SyntaxKind::L_PAREN) => depth += 1,
                Some(SyntaxKind::R_PAREN) => {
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
        let toks: Vec<&Token> = self.tokens[from..to]
            .iter()
            .filter(|t| t.kind != SyntaxKind::COMMENT)
            .collect();
        let (Some(a), Some(b)) = (toks.first(), toks.last()) else {
            return String::new();
        };
        self.code[a.span.start..b.span.end]
            .split_whitespace()
            .collect::<Vec<_>>()
            .join(" ")
    }

    /// The comment lines right above the line of token `i`, joined, when they end on the line
    /// before it.
    fn comment_above(&self, i: usize) -> Option<String> {
        let mut line = self.line_of(i);
        let mut lines: Vec<String> = Vec::new();
        let mut j = i;
        while j > 0 {
            j -= 1;
            let t = &self.tokens[j];
            // A line of comment alone, not the end of the line above.
            let alone = j == 0 || self.line_of(j - 1) < self.line_of(j);
            if t.kind != SyntaxKind::COMMENT || self.line_of(j) + 1 != line || !alone {
                break;
            }
            line -= 1;
            lines.push(
                self.code[t.span.clone()]
                    .trim_start_matches(';')
                    .trim()
                    .to_owned(),
            );
        }
        lines.reverse();
        let s = lines.join(" ");
        (!s.is_empty()).then_some(s)
    }

    /// The comment on the line a value ends on.
    fn comment_after(&self, end: usize) -> Option<String> {
        let last = end.checked_sub(1)?;
        let line = self.line_of(last);
        let t = self
            .tokens
            .get(end)
            .filter(|t| t.kind == SyntaxKind::COMMENT && self.line_of(end) == line)?;
        let c = self.code[t.span.clone()].trim_start_matches(';').trim();
        (!c.is_empty()).then(|| c.to_owned())
    }
}

struct Walk<'a> {
    r: &'a Reader<'a>,
    /// Procedures `go` runs: their lines are the time step's, not the start's.
    stepped: BTreeSet<String>,
    /// Procedures that read a file, or run one that does.
    reading: BTreeSet<String>,
    /// The model's variables, as `agent:<OWNER>:<NAME>`.
    vars: BTreeSet<String>,
    params: BTreeMap<String, String>,
    breeds: BTreeMap<String, String>,
    found: Vec<(Start, usize)>,
    counts: Vec<Count>,
    order: usize,
}

impl Walk<'_> {
    fn owner_of_agents(&self, agents: &str) -> String {
        let a = agents
            .split_whitespace()
            .next()
            .unwrap_or("")
            .to_ascii_lowercase();
        let a = a
            .strip_prefix("one-of")
            .map(str::trim)
            .unwrap_or(&a)
            .to_owned();
        if a.starts_with("patch") || a == "neighbors" || a == "neighbors4" {
            return "agent:PATCHES".into();
        }
        self.breeds
            .get(&a)
            .cloned()
            .unwrap_or_else(|| "agent:TURTLES".into())
    }

    fn source(&self, value: &str, via: &Option<String>) -> (Source, Option<String>) {
        if via.as_ref().is_some_and(|v| self.reading.contains(v)) {
            return (Source::Data, None);
        }
        let v = value.trim().to_ascii_lowercase();
        if let Some(w) = self.params.get(&v) {
            return (Source::Widget, Some(w.clone()));
        }
        let plain = v.parse::<f64>().is_ok()
            || v.starts_with('"')
            || v.starts_with('[')
            || ["true", "false", "nobody"].contains(&v.as_str())
            || (v.split_whitespace().count() == 1 && super::draft::COLORS.contains(&v.as_str()));
        if plain {
            (Source::Value, None)
        } else {
            (Source::Formula, None)
        }
    }

    fn walk(
        &mut self,
        from: usize,
        end: usize,
        owner: &str,
        via: &Option<String>,
        depth: usize,
        times: &Option<String>,
    ) {
        let r = self.r;
        let mut i = from;
        while i < end {
            let w = r.word(i);
            if r.kind(i) == Some(SyntaxKind::L_BRACKET) {
                let close = r.close(i, end);
                self.walk(i + 1, close, owner, via, depth, times);
                i = close + 1;
                continue;
            }
            if w == "set" {
                let name = r.word(i + 1);
                let v_end = r.value_end(i + 2, end);
                let value = r.text(i + 2, v_end);
                let up = name.to_ascii_uppercase();
                // A global is the globals' wherever it is set; an agent variable is the agents'
                // whose block sets it. A `let` variable is neither.
                let who = if self.vars.contains(&format!("agent:OBSERVER:{up}")) {
                    Some("agent:OBSERVER".to_owned())
                } else if self.vars.contains(&format!("{owner}:{up}")) || owner == "agent:TURTLES" {
                    Some(owner.to_owned())
                } else {
                    None
                };
                if let Some(o) = who
                    && !name.is_empty()
                    && !name.starts_with("logos-")
                {
                    let (source, widget) = self.source(&value, via);
                    self.found.push((
                        Start {
                            owner: o,
                            variable: name,
                            source,
                            value,
                            widget,
                            via: via.clone(),
                            note: r.comment_after(v_end).or_else(|| r.comment_above(i)),
                        },
                        self.order,
                    ));
                    self.order += 1;
                }
                i = v_end.max(i + 2);
                continue;
            }
            if w == "let" {
                i = r.value_end(i + 2, end).max(i + 2);
                continue;
            }
            if w == "repeat" {
                let Some(open) = (i + 1..end).find(|&j| r.kind(j) == Some(SyntaxKind::L_BRACKET))
                else {
                    break;
                };
                let n = r.text(i + 1, open);
                let close = r.close(open, end);
                self.walk(open + 1, close, owner, via, depth, &Some(n));
                i = close + 1;
                continue;
            }
            let make = ["create-ordered-", "create-", "sprout-", "hatch-"]
                .iter()
                .find_map(|p| w.strip_prefix(p));
            if w == "ask" || make.is_some() {
                let Some(open) = (i + 1..end).find(|&j| r.kind(j) == Some(SyntaxKind::L_BRACKET))
                else {
                    break;
                };
                let close = r.close(open, end);
                let who = match make {
                    Some(b) => {
                        let o = self
                            .breeds
                            .get(b)
                            .cloned()
                            .unwrap_or_else(|| "agent:TURTLES".into());
                        let n = r.text(i + 1, open);
                        let count = match (times, n.as_str()) {
                            (Some(t), "1") => t.clone(),
                            (Some(t), n) => format!("{t} × {n}"),
                            (None, n) => n.to_owned(),
                        };
                        if !self.counts.iter().any(|c| c.owner == o) {
                            self.counts.push(Count {
                                owner: o.clone(),
                                count,
                            });
                        }
                        o
                    }
                    None => self.owner_of_agents(&r.text(i + 1, open)),
                };
                // An ask inside a repeat runs as often (`repeat n [ ask one-of patches [ sprout 1 ] ]`).
                let again = if make.is_some() { None } else { times.clone() };
                self.walk(open + 1, close, &who, via, depth, &again);
                i = close + 1;
                continue;
            }
            // A procedure of the model that only setup runs: its lines are setup's too.
            if let Some(&(s, e)) = r.bodies.get(&w)
                && !self.stepped.contains(&w)
                && depth < 4
                && via.as_deref() != Some(w.as_str())
            {
                let v = Some(via.clone().unwrap_or_else(|| w.clone()));
                self.walk(s, e, owner, &v, depth + 1, times);
            }
            i += 1;
        }
    }
}

/// What `setup` in `code` starts the model with, from the diagram `d` of the model; empty when
/// there is no `setup`.
pub fn setup(d: &Diagram, code: &str) -> Setup {
    let (tokens, _) = lex(code);
    let tokens: Vec<Token> = tokens
        .into_iter()
        .filter(|t| t.kind != SyntaxKind::WHITESPACE)
        .collect();
    let mut r = Reader {
        code,
        tokens,
        bodies: BTreeMap::new(),
    };
    let mut i = 0;
    while i < r.tokens.len() {
        if matches!(r.word(i).as_str(), "to" | "to-report") {
            let name = r.word(i + 1);
            let mut s = i + 2;
            if r.kind(s) == Some(SyntaxKind::L_BRACKET) {
                s = r.close(s, r.tokens.len()) + 1;
            }
            let e = (s..r.tokens.len())
                .find(|&j| r.word(j) == "end")
                .unwrap_or(r.tokens.len());
            r.bodies.insert(name, (s, e));
            i = e;
        }
        i += 1;
    }
    let Some(&(s, e)) = r.bodies.get("setup") else {
        return Setup::default();
    };
    let calls = |from: &str| -> Vec<String> {
        d.edges
            .iter()
            .filter(|x| x.from == from && x.kind == EdgeKind::Calls)
            .map(|x| x.to.clone())
            .collect()
    };
    // What go runs, and what that runs.
    let mut stepped: BTreeSet<String> = BTreeSet::new();
    let mut todo = vec!["proc:GO".to_owned()];
    while let Some(p) = todo.pop() {
        for c in calls(&p) {
            if stepped.insert(c.clone()) {
                todo.push(c);
            }
        }
    }
    let name_of = |id: &str| id.trim_start_matches("proc:").to_ascii_lowercase();
    // What reads a file, and what runs something that does.
    let mut reading: BTreeSet<String> = d
        .edges
        .iter()
        .filter(|x| x.to.starts_with("data:") && x.from.starts_with("proc:"))
        .map(|x| x.from.clone())
        .collect();
    loop {
        let more: Vec<String> = d
            .edges
            .iter()
            .filter(|x| {
                x.kind == EdgeKind::Calls && reading.contains(&x.to) && !reading.contains(&x.from)
            })
            .map(|x| x.from.clone())
            .collect();
        if more.is_empty() {
            break;
        }
        reading.extend(more);
    }
    let vars: BTreeSet<String> = d
        .blocks
        .iter()
        .filter(|b| b.kind == BlockKind::Variable && b.id.starts_with("var:"))
        .map(|b| b.id.replacen("var:", "agent:", 1))
        .collect();
    let params: BTreeMap<String, String> = d
        .blocks
        .iter()
        .filter(|b| b.kind == BlockKind::Parameter)
        .map(|b| {
            let kind = b
                .detail
                .as_deref()
                .unwrap_or("widget")
                .split_whitespace()
                .next()
                .unwrap_or("widget");
            let kind = if kind == "input" { "input box" } else { kind };
            (b.name.to_ascii_lowercase(), kind.to_owned())
        })
        .collect();
    let breeds: BTreeMap<String, String> = d
        .blocks
        .iter()
        .filter(|b| b.kind == BlockKind::Agent && b.id.starts_with("agent:"))
        .map(|b| (b.name.to_ascii_lowercase(), b.id.clone()))
        .collect();
    let mut w = Walk {
        r: &r,
        stepped: stepped.iter().map(|p| name_of(p)).collect(),
        reading: reading.iter().map(|p| name_of(p)).collect(),
        vars,
        params,
        breeds,
        found: Vec::new(),
        counts: Vec::new(),
        order: 0,
    };
    w.walk(s, e, "agent:OBSERVER", &None, 0, &None);
    // One line a variable: the source that says the most about where its value comes from.
    let mut best: BTreeMap<(String, String), (Start, usize)> = BTreeMap::new();
    for (st, at) in w.found {
        let key = (st.owner.clone(), st.variable.clone());
        match best.get(&key) {
            Some((b, _)) if b.source <= st.source => {}
            _ => {
                let at = best.get(&key).map_or(at, |(_, a)| *a);
                best.insert(key, (st, at));
            }
        }
    }
    let mut starts: Vec<(Start, usize)> = best.into_values().collect();
    starts.sort_by_key(|(_, at)| *at);
    Setup {
        starts: starts.into_iter().map(|(s, _)| s).collect(),
        counts: w.counts,
    }
}

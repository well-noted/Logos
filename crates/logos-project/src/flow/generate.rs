//! Writing code from the diagram.
//!
//! [`generate`] turns blocks and calls drawn in the diagram into NetLogo: `breed [ ... ]`,
//! names in `globals` and `-own` lists, `to ... end` skeletons, and call lines in the order the
//! user chose. It only inserts text; nothing already in the code is changed or removed, which
//! the result's `insertions` show. Parameters become widgets, which the caller adds to
//! the model in the same edit.
//!
//! Where a new procedure goes follows the agents it runs as and the procedures near it: after
//! the caller's other steps for the same agents, then after the caller, then after the last
//! procedure for the same agents, then at the end of that agent type's code section, then at
//! the end of the code.

use std::collections::BTreeSet;
use std::ops::Range;

use logos_syntax::{SyntaxKind, lex, parse};
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

use super::{BlockKind, BlockState, Diagram};
use crate::split;

/// Something to add to the model.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(tag = "add", rename_all = "camelCase")]
pub enum Addition {
    /// A turtle breed.
    #[serde(rename_all = "camelCase")]
    Agent { plural: String, singular: String },
    /// A global (`owner` is `agent:OBSERVER`) or an agent variable.
    #[serde(rename_all = "camelCase")]
    Variable { owner: String, name: String },
    /// A global defined by a widget: `slider`, `switch`, `chooser` or `input`.
    #[serde(rename_all = "camelCase")]
    Parameter { name: String, widget: String },
    #[serde(rename_all = "camelCase")]
    Procedure {
        name: String,
        reporter: bool,
        /// The agent block it runs as.
        #[serde(default)]
        owner: Option<String>,
    },
    /// `from` runs `to` (both procedure blocks), after its step number `after` (an index into
    /// `from`'s steps), or as its last step (before `tick` when `from` has it). With `when`, a
    /// reporter or condition in NetLogo, `to` runs only where it holds, asked of the agents
    /// that run `to`: `ask homesteads [ if debt-too-high? [ abandon-land ] ]` (a decision's
    /// branch).
    #[serde(rename_all = "camelCase")]
    Call {
        from: String,
        to: String,
        #[serde(default)]
        after: Option<usize>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        when: Option<String>,
    },
    /// `procedure` (a procedure block in the code, usually `proc:SETUP`) sets `name`, a
    /// variable of `owner`, to `value`, a NetLogo expression: `set` for a global, inside `ask`
    /// for an agent variable, before `reset-ticks` when the procedure has it and otherwise as
    /// its last line. The variable is in the code or added with it (a drag from setup to
    /// patches or globals on the Flowchart).
    #[serde(rename_all = "camelCase")]
    Set {
        procedure: String,
        owner: String,
        name: String,
        value: String,
    },
}

impl Addition {
    /// The id of the block the addition makes, for those that make one.
    pub fn block_id(&self) -> Option<String> {
        Some(match self {
            Addition::Agent { plural, .. } => format!("agent:{}", up(plural)),
            Addition::Variable { owner, name } => {
                format!("var:{}:{}", owner.trim_start_matches("agent:"), up(name))
            }
            Addition::Parameter { name, .. } => format!("param:{}", up(name)),
            Addition::Procedure { name, .. } => format!("proc:{}", up(name)),
            Addition::Call { .. } | Addition::Set { .. } => return None,
        })
    }
}

/// A widget to add with the code.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct NewWidget {
    pub kind: String,
    pub name: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct Generated {
    /// The model's code with the additions.
    pub code: String,
    /// What was inserted where, as offsets in the original code; nothing else changed.
    pub insertions: Vec<Insertion>,
    pub widgets: Vec<NewWidget>,
    /// One line per addition, for the undo history and the activity list.
    pub summary: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct Insertion {
    pub at: usize,
    pub text: String,
}

fn up(s: &str) -> String {
    s.to_ascii_uppercase()
}

pub(super) fn valid_name(name: &str) -> bool {
    let (tokens, errors) = lex(name);
    errors.is_empty()
        && tokens.len() == 1
        && tokens[0].kind == SyntaxKind::IDENT
        && !name.contains(':')
        && name.parse::<f64>().is_err()
}

/// Takes a new name, or says why it can't be used.
fn check_name(name: &str, taken: &mut BTreeSet<String>) -> Result<(), String> {
    if !valid_name(name) {
        return Err(format!("\"{name}\" can't be a NetLogo name."));
    }
    if !taken.insert(up(name)) {
        return Err(format!("{name} is already defined."));
    }
    Ok(())
}

/// Whether `s` can stand as one value on a line: it lexes, it has no line break or comment
/// (which would hide the rest of the line), and its brackets and parentheses match.
fn one_expression(s: &str) -> bool {
    let (tokens, errors) = lex(s);
    if tokens.iter().any(|t| t.kind == SyntaxKind::COMMENT) {
        return false;
    }
    let mut depth: Vec<SyntaxKind> = Vec::new();
    for t in tokens.iter().filter(|t| !t.kind.is_trivia()) {
        match t.kind {
            SyntaxKind::L_BRACKET | SyntaxKind::L_PAREN => depth.push(t.kind),
            SyntaxKind::R_BRACKET if depth.pop() != Some(SyntaxKind::L_BRACKET) => return false,
            SyntaxKind::R_PAREN if depth.pop() != Some(SyntaxKind::L_PAREN) => return false,
            _ => {}
        }
    }
    errors.is_empty() && depth.is_empty() && !s.is_empty() && !s.contains('\n')
}

/// The start of the line `at` is on.
pub(super) fn line_start(code: &str, at: usize) -> usize {
    code[..at].rfind('\n').map_or(0, |i| i + 1)
}

/// The end of the line `at` is on, before its line break.
pub(super) fn line_end(code: &str, at: usize) -> usize {
    code[at..].find('\n').map_or(code.len(), |i| at + i)
}

pub(super) fn indent_of(code: &str, at: usize) -> String {
    let s = line_start(code, at);
    code[s..]
        .chars()
        .take_while(|c| *c == ' ' || *c == '\t')
        .collect()
}

/// The code before `at` on its line is only spaces.
pub(super) fn starts_line(code: &str, at: usize) -> bool {
    code[line_start(code, at)..at].trim().is_empty()
}

struct Decl {
    keyword: String,
    span: Range<usize>,
    /// The closing bracket of its name list.
    close: Option<usize>,
}

pub(super) struct Proc {
    pub(super) upper: String,
    pub(super) span: Range<usize>,
    /// The `end` keyword, when the procedure has one.
    pub(super) end: Option<Range<usize>>,
    /// Significant tokens of the body: (kind, span).
    pub(super) body: Vec<(SyntaxKind, Range<usize>)>,
}

pub(super) struct Code<'a> {
    text: &'a str,
    decls: Vec<Decl>,
    pub(super) procs: Vec<Proc>,
}

impl<'a> Code<'a> {
    pub(super) fn read(text: &'a str) -> Code<'a> {
        let parsed = parse(text);
        let file = parsed.source_file();
        let (tokens, _) = lex(text);
        let decls = file
            .declarations()
            .map(|d| {
                let span = d.span();
                let close = tokens
                    .iter()
                    .filter(|t| {
                        t.kind == SyntaxKind::R_BRACKET
                            && t.span.start >= span.start
                            && t.span.end <= span.end
                    })
                    .map(|t| t.span.start)
                    .next_back();
                Decl {
                    keyword: d.keyword_lower(),
                    span,
                    close,
                }
            })
            .collect();
        let procs = file
            .procedures()
            .filter_map(|p| {
                let name = p.name()?;
                let span = p.span();
                let body_range: Range<usize> = match p.body() {
                    Some(b) => b.text_range().start().into()..b.text_range().end().into(),
                    None => span.end..span.end,
                };
                let body = tokens
                    .iter()
                    .filter(|t| {
                        !t.kind.is_trivia()
                            && t.span.start >= body_range.start
                            && t.span.end <= body_range.end
                    })
                    .map(|t| (t.kind, t.span.clone()))
                    .collect();
                let end = p.has_end().then(|| {
                    tokens
                        .iter()
                        .rfind(|t| t.kind == SyntaxKind::IDENT && t.span.end <= span.end)
                        .map(|t| t.span.clone())
                        .unwrap_or(span.end..span.end)
                });
                Some(Proc {
                    upper: up(name.text()),
                    span,
                    end,
                    body,
                })
            })
            .collect();
        Code { text, decls, procs }
    }

    pub(super) fn proc(&self, upper: &str) -> Option<&Proc> {
        self.procs.iter().find(|p| p.upper == upper)
    }

    /// The offset after the line a declaration ends on, with its line break.
    fn after_line(&self, at: usize) -> usize {
        let e = line_end(self.text, at);
        if e < self.text.len() { e + 1 } else { e }
    }
}

/// What the generator knows of an agent block: the plural as written, and the singular.
struct AgentNames {
    id: String,
    plural: String,
    singular: String,
}

/// The model's code with the additions. Errors name what can't be added and why; nothing is
/// generated then.
pub fn generate(code: &str, d: &Diagram, additions: &[Addition]) -> Result<Generated, String> {
    let src = Source {
        code,
        c: Code::read(code),
        d,
        additions,
    };
    let mut out = Edits::default();

    // Names already taken in the code, and the ones this batch takes. Planned blocks have no
    // code yet, so their names are free.
    let mut taken = src.taken_names();
    // Agent types in the code; planned ones come from the additions.
    let mut agents = src.agent_names();

    // New breeds, with the variables of new breeds on the line after.
    let new_agent_ids = src.add_breeds(&mut agents, &mut taken, &mut out)?;
    // Variables of breeds that exist, and globals.
    src.add_variables(&agents, &new_agent_ids, &mut taken, &mut out)?;
    // Parameters: widgets.
    src.add_parameters(&mut taken, &mut out)?;

    // Procedures: what each new one runs as, and the calls into and out of it.
    let procs = Procedures::new(&src, &agents, &mut taken)?;
    procs.add_new(&mut out);
    // Calls from procedures in the code.
    procs.add_calls(&mut out)?;
    // Values a procedure in the code sets.
    procs.add_sets(&mut out)?;
    Ok(out.finish(code))
}

/// The insertions `generate` makes, each with its offset and the order it was made in, and
/// what it reports.
#[derive(Default)]
struct Edits {
    ins: Vec<(usize, usize, String)>,
    order: usize,
    summary: Vec<String>,
    widgets: Vec<NewWidget>,
}

impl Edits {
    fn push(&mut self, at: usize, text: String) {
        self.ins.push((at, self.order, text));
        self.order += 1;
    }

    /// The code with the insertions made, at their offsets, in the order they were made.
    fn finish(self, code: &str) -> Generated {
        let Edits {
            mut ins,
            widgets,
            summary,
            ..
        } = self;
        ins.sort_by_key(|(at, order, _)| (*at, *order));
        let mut out = String::with_capacity(code.len() + 256);
        let mut last = 0;
        for (at, _, text) in &ins {
            out.push_str(&code[last..*at]);
            out.push_str(text);
            last = *at;
        }
        out.push_str(&code[last..]);
        Generated {
            code: out,
            insertions: ins
                .into_iter()
                .map(|(at, _, text)| Insertion { at, text })
                .collect(),
            widgets,
            summary,
        }
    }
}

/// What `generate` reads: the model's code, its declarations and procedures, the diagram
/// and the additions.
struct Source<'a> {
    code: &'a str,
    c: Code<'a>,
    d: &'a Diagram,
    additions: &'a [Addition],
}

impl Source<'_> {
    /// The names the code's blocks take.
    fn taken_names(&self) -> BTreeSet<String> {
        let d = self.d;
        d.blocks
            .iter()
            .filter(|b| b.state == BlockState::Bound)
            .filter(|b| b.kind != BlockKind::Metric && b.kind != BlockKind::Data)
            .map(|b| up(&b.name))
            .collect()
    }

    /// The agent types in the code, and the observer, turtles, patches and links.
    fn agent_names(&self) -> Vec<AgentNames> {
        let code = self.code;
        let d = self.d;
        let mut agents: Vec<AgentNames> = d
            .blocks
            .iter()
            .filter(|b| b.kind == BlockKind::Agent && b.state == BlockState::Bound)
            .map(|b| AgentNames {
                id: b.id.clone(),
                // The observer's block is named "globals", which isn't an agentset.
                plural: if b.id == "agent:OBSERVER" {
                    "observer".into()
                } else {
                    b.name.clone()
                },
                singular: match b.id.as_str() {
                    "agent:TURTLES" => "turtle".into(),
                    "agent:PATCHES" => "patch".into(),
                    "agent:LINKS" => "link".into(),
                    "agent:OBSERVER" => "observer".into(),
                    _ => singular_in(code, &b.name).unwrap_or_else(|| b.name.clone()),
                },
            })
            .collect();
        for (id, plural, singular) in [
            ("agent:OBSERVER", "observer", "observer"),
            ("agent:TURTLES", "turtles", "turtle"),
            ("agent:PATCHES", "patches", "patch"),
            ("agent:LINKS", "links", "link"),
        ] {
            if !agents.iter().any(|a| a.id == id) {
                agents.push(AgentNames {
                    id: id.into(),
                    plural: plural.into(),
                    singular: singular.into(),
                });
            }
        }
        agents
    }

    /// Declares the new breeds, with the variables of new breeds on the line after, and
    /// returns their ids.
    fn add_breeds(
        &self,
        agents: &mut Vec<AgentNames>,
        taken: &mut BTreeSet<String>,
        out: &mut Edits,
    ) -> Result<BTreeSet<String>, String> {
        let code = self.code;
        let c = &self.c;
        let additions = self.additions;
        let new_agents: Vec<(&String, &String)> = additions
            .iter()
            .filter_map(|a| match a {
                Addition::Agent { plural, singular } => Some((plural, singular)),
                _ => None,
            })
            .collect();
        for (plural, singular) in &new_agents {
            check_name(plural, taken)?;
            check_name(singular, taken)?;
            agents.push(AgentNames {
                id: format!("agent:{}", up(plural)),
                plural: (*plural).clone(),
                singular: (*singular).clone(),
            });
        }
        if !new_agents.is_empty() {
            let mut text = String::new();
            for (plural, singular) in &new_agents {
                text.push_str(&format!("breed [ {plural} {singular} ]\n"));
                let vars: Vec<&String> = additions
                    .iter()
                    .filter_map(|a| match a {
                        Addition::Variable { owner, name }
                            if *owner == format!("agent:{}", up(plural)) =>
                        {
                            Some(name)
                        }
                        _ => None,
                    })
                    .collect();
                if !vars.is_empty() {
                    for v in &vars {
                        check_name(v, taken)?;
                    }
                    let names: Vec<&str> = vars.iter().map(|v| v.as_str()).collect();
                    text.push_str(&format!("{plural}-own [ {} ]\n", names.join(" ")));
                    out.summary.push(format!("Added the breed {plural}"));
                    out.summary
                        .push(format!("Added {} to {plural}-own", names.join(", ")));
                    continue;
                }
                out.summary.push(format!("Added the breed {plural}"));
            }
            let at = match c.decls.iter().rfind(|d| d.keyword == "breed") {
                Some(d) => c.after_line(d.span.end),
                None => match c.decls.first() {
                    Some(d) => line_start(code, d.span.start),
                    None => c
                        .procs
                        .first()
                        .map_or(0, |p| line_start(code, p.span.start)),
                },
            };
            let text = if at == code.len() && !code.is_empty() && !code.ends_with('\n') {
                format!("\n{text}")
            } else {
                text
            };
            out.push(at, text);
        }
        Ok(new_agents
            .iter()
            .map(|(p, _)| format!("agent:{}", up(p)))
            .collect())
    }

    /// Declares the variables of breeds that exist, and globals.
    fn add_variables(
        &self,
        agents: &[AgentNames],
        new_agent_ids: &BTreeSet<String>,
        taken: &mut BTreeSet<String>,
        out: &mut Edits,
    ) -> Result<(), String> {
        let code = self.code;
        let c = &self.c;
        let additions = self.additions;
        let mut by_owner: Vec<(String, Vec<String>)> = Vec::new();
        for a in additions {
            if let Addition::Variable { owner, name } = a {
                if new_agent_ids.contains(owner) {
                    continue;
                }
                check_name(name, taken)?;
                match by_owner.iter_mut().find(|(o, _)| o == owner) {
                    Some((_, v)) => v.push(name.clone()),
                    None => by_owner.push((owner.clone(), vec![name.clone()])),
                }
            }
        }
        for (owner, names) in by_owner {
            let agent = agents
                .iter()
                .find(|a| a.id == owner)
                .ok_or_else(|| format!("There is no agent type {owner}."))?;
            let keyword = match owner.as_str() {
                "agent:OBSERVER" => "globals".to_owned(),
                _ => format!("{}-own", agent.plural.to_ascii_lowercase()),
            };
            match c.decls.iter().find(|d| d.keyword == keyword) {
                Some(decl) if decl.close.is_some() => {
                    let close = decl.close.unwrap_or(decl.span.end);
                    let open_to_close = &code[decl.span.start..close];
                    if open_to_close.contains('\n') && starts_line(code, close) {
                        // One name per line: the new ones go on lines of their own.
                        let indent = previous_name_indent(code, decl.span.start, close);
                        let text: String = names.iter().map(|n| format!("{indent}{n}\n")).collect();
                        out.push(line_start(code, close), text);
                    } else {
                        let before = code[..close].chars().next_back().unwrap_or(' ');
                        let joined = names.join(" ");
                        let text = if before.is_whitespace() {
                            format!("{joined} ")
                        } else {
                            format!(" {joined}")
                        };
                        out.push(close, text);
                    }
                }
                _ => {
                    // No list yet: a new line after the breed's declaration, or after the last
                    // declaration.
                    let after = c
                        .decls
                        .iter()
                        .rfind(|d| d.keyword == "breed" && breed_named(code, d, &agent.plural))
                        .or_else(|| c.decls.last());
                    let at = match after {
                        Some(d) => c.after_line(d.span.end),
                        None => c
                            .procs
                            .first()
                            .map_or(0, |p| line_start(code, p.span.start)),
                    };
                    let text = format!("{keyword} [ {} ]\n", names.join(" "));
                    let text = if at == code.len() && !code.is_empty() && !code.ends_with('\n') {
                        format!("\n{text}")
                    } else {
                        text
                    };
                    out.push(at, text);
                }
            }
            out.summary
                .push(format!("Added {} to {keyword}", names.join(", ")));
        }
        Ok(())
    }

    /// The new parameters, as widgets.
    fn add_parameters(&self, taken: &mut BTreeSet<String>, out: &mut Edits) -> Result<(), String> {
        let additions = self.additions;
        for a in additions {
            if let Addition::Parameter { name, widget } = a {
                check_name(name, taken)?;
                if !matches!(widget.as_str(), "slider" | "switch" | "chooser" | "input") {
                    return Err(format!("{widget} isn't a widget that defines a global."));
                }
                out.widgets.push(NewWidget {
                    kind: widget.clone(),
                    name: name.clone(),
                });
                out.summary.push(format!("Added a {widget} for {name}"));
            }
        }
        Ok(())
    }
}

/// The procedures `generate` adds and the calls it adds into and out of them.
struct Procedures<'a> {
    src: &'a Source<'a>,
    agents: &'a [AgentNames],
    /// Each new procedure: its name, whether it is a reporter, and the agents it runs as.
    new_procs: Vec<(&'a String, bool, &'a Option<String>)>,
    /// Each call: from, to, the step it comes after, and the condition it runs on.
    calls: Vec<(&'a String, &'a String, Option<usize>, Option<&'a str>)>,
}

impl<'a> Procedures<'a> {
    /// The new procedures and calls, with the new names and the calls checked.
    fn new(
        src: &'a Source<'a>,
        agents: &'a [AgentNames],
        taken: &mut BTreeSet<String>,
    ) -> Result<Procedures<'a>, String> {
        let additions = src.additions;
        let new_procs: Vec<(&String, bool, &Option<String>)> = additions
            .iter()
            .filter_map(|a| match a {
                Addition::Procedure {
                    name,
                    reporter,
                    owner,
                } => Some((name, *reporter, owner)),
                _ => None,
            })
            .collect();
        for (name, _, _) in &new_procs {
            check_name(name, taken)?;
        }
        let calls: Vec<(&String, &String, Option<usize>, Option<&str>)> = additions
            .iter()
            .filter_map(|a| match a {
                Addition::Call {
                    from,
                    to,
                    after,
                    when,
                } => Some((from, to, *after, when.as_deref().map(str::trim))),
                _ => None,
            })
            .collect();
        let procs = Procedures {
            src,
            agents,
            new_procs,
            calls,
        };
        procs.check_calls()?;
        Ok(procs)
    }

    /// Checks each call: its condition, its ends, and that its caller is in the code.
    fn check_calls(&self) -> Result<(), String> {
        let c = &self.src.c;
        let d = self.src.d;
        let calls = &self.calls;
        for (from, to, _, when) in calls {
            if let Some(w) = when
                && !one_expression(w)
            {
                return Err(format!(
                    "\"{w}\" can't be the condition of {}.",
                    self.name_of(to)
                ));
            }
            let exists = |id: &str| {
                self.is_new(id)
                    || d.blocks
                        .iter()
                        .any(|b| b.id == id && b.state == BlockState::Bound)
            };
            if !exists(from) || !exists(to) {
                return Err(format!(
                    "{} or {} isn't a procedure of the model.",
                    self.name_of(from),
                    self.name_of(to)
                ));
            }
            if self.is_reporter(to) {
                return Err(format!(
                    "{} is a reporter: it gives a value, so it can't be a step of {}; to run a step only where it holds, give it as the step's \"when\".",
                    self.name_of(to),
                    self.name_of(from)
                ));
            }
            if !self.is_new(from) && c.proc(from.trim_start_matches("proc:")).is_none() {
                return Err(format!(
                    "{} isn't in the model's code (it may be in an included file); add the step there.",
                    self.name_of(from)
                ));
            }
        }
        Ok(())
    }

    /// Whether `id` is a new procedure.
    fn is_new(&self, id: &str) -> bool {
        let new_procs = &self.new_procs;
        new_procs
            .iter()
            .any(|(n, _, _)| format!("proc:{}", up(n)) == id)
    }

    /// The agents procedure `id` runs as.
    fn owner_of(&self, id: &str) -> Option<String> {
        let d = self.src.d;
        let new_procs = &self.new_procs;
        new_procs
            .iter()
            .find(|(n, _, _)| format!("proc:{}", up(n)) == id)
            .map(|(_, _, o)| (*o).clone())
            .unwrap_or_else(|| {
                d.blocks
                    .iter()
                    .find(|b| b.id == id)
                    .and_then(|b| b.owner.clone())
            })
    }

    /// The name of procedure `id`, as written.
    fn name_of(&self, id: &str) -> String {
        let d = self.src.d;
        let new_procs = &self.new_procs;
        new_procs
            .iter()
            .find(|(n, _, _)| format!("proc:{}", up(n)) == id)
            .map(|(n, _, _)| (*n).clone())
            .or_else(|| d.blocks.iter().find(|b| b.id == id).map(|b| b.name.clone()))
            .unwrap_or_else(|| id.trim_start_matches("proc:").to_ascii_lowercase())
    }

    /// Whether procedure `id` is a reporter.
    fn is_reporter(&self, id: &str) -> bool {
        let d = self.src.d;
        let new_procs = &self.new_procs;
        new_procs
            .iter()
            .find(|(n, _, _)| format!("proc:{}", up(n)) == id)
            .map(|(_, r, _)| *r)
            .unwrap_or_else(|| {
                d.blocks
                    .iter()
                    .any(|b| b.id == id && b.kind == BlockKind::Reporter)
            })
    }

    /// The line that runs `to` from code running as `here`, where `when` holds.
    fn call_line(&self, to: &str, here: &Option<String>, when: Option<&str>) -> String {
        let agents = self.agents;
        let name = self.name_of(to);
        let step = match when {
            Some(w) => format!("if {w} [ {name} ]"),
            None => name,
        };
        match self.owner_of(to) {
            Some(o) if o != "agent:OBSERVER" && Some(&o) != here.as_ref() && here.is_some() => {
                let plural = agents
                    .iter()
                    .find(|a| a.id == o)
                    .map(|a| a.plural.clone())
                    .unwrap_or_else(|| o.trim_start_matches("agent:").to_ascii_lowercase());
                format!("ask {plural} [ {step} ]")
            }
            _ => step,
        }
    }

    /// Writes each new procedure with its calls, near its caller and the procedures for the
    /// same agents.
    fn add_new(&self, out: &mut Edits) {
        let code = self.src.code;
        let c = &self.src.c;
        let d = self.src.d;
        let agents = self.agents;
        let new_procs = &self.new_procs;
        let calls = &self.calls;
        for (name, reporter, owner) in new_procs {
            let id = format!("proc:{}", up(name));
            let comment = owner.as_ref().map(|o| {
                let singular = agents
                    .iter()
                    .find(|a| a.id == *o)
                    .map(|a| a.singular.clone())
                    .unwrap_or_else(|| o.trim_start_matches("agent:").to_ascii_lowercase());
                format!(
                    "  ; {singular} {}",
                    if *reporter { "reporter" } else { "procedure" }
                )
            });
            let mut text = format!(
                "{} {name}{}\n",
                if *reporter { "to-report" } else { "to" },
                comment.unwrap_or_default()
            );
            for (from, to, _, when) in calls {
                if **from == id {
                    text.push_str(&format!("  {}\n", self.call_line(to, owner, *when)));
                }
            }
            if *reporter {
                text.push_str("  report 0\n");
            }
            text.push_str("end\n");
            // Where it goes: near its caller and the procedures for the same agents.
            let caller = calls
                .iter()
                .find(|(_, to, _, _)| **to == id)
                .map(|(from, _, _, _)| (*from).clone());
            let anchor = place_after(c, d, &id, owner, caller.as_deref());
            let at = match anchor {
                Some(end) => {
                    text = format!("\n\n{}", text.trim_end_matches('\n'));
                    end
                }
                None => match section_end_for(code, owner, agents) {
                    Some(at) => {
                        text = format!("\n\n{}", text.trim_end_matches('\n'));
                        at
                    }
                    None => {
                        text = if code.is_empty() || code.ends_with("\n\n") {
                            text
                        } else if code.ends_with('\n') {
                            format!("\n{text}")
                        } else {
                            format!("\n\n{text}")
                        };
                        code.len()
                    }
                },
            };
            out.push(at, text);
            out.summary.push(format!(
                "Added the {} {name}",
                if *reporter { "reporter" } else { "procedure" }
            ));
        }
    }

    /// Adds the calls from procedures in the code.
    fn add_calls(&self, out: &mut Edits) -> Result<(), String> {
        let code = self.src.code;
        let c = &self.src.c;
        let d = self.src.d;
        let agents = self.agents;
        let calls = &self.calls;
        for (from, to, after, when) in calls {
            if self.is_new(from) {
                continue;
            }
            let p = c
                .proc(from.trim_start_matches("proc:"))
                .expect("checked above");
            let here = self.owner_of(from);
            let line = self.call_line(to, &here, *when);
            let steps: Vec<(usize, Range<usize>)> = p
                .body
                .iter()
                .enumerate()
                .filter(|(_, (k, r))| {
                    *k == SyntaxKind::IDENT && {
                        let u = up(&code[r.clone()]);
                        d.blocks
                            .iter()
                            .any(|b| b.kind == BlockKind::Process && b.id == format!("proc:{u}"))
                    }
                })
                .map(|(i, (_, r))| (i, r.clone()))
                .collect();
            match after.and_then(|k| steps.get(k).cloned()) {
                Some((ti, tr)) => {
                    // Inside an `ask` of the agents `to` runs as, the step goes right after; else
                    // after the whole statement the step is part of.
                    let (inside, outer_close) = enclosing(code, &p.body, ti, agents);
                    let target = self.owner_of(to);
                    let same = inside.is_some() && inside == target;
                    let (at, indent, line) = if same {
                        let bare = match when {
                            Some(w) => format!("if {w} [ {} ]", self.name_of(to)),
                            None => self.name_of(to),
                        };
                        (line_end(code, tr.end), indent_of(code, tr.start), bare)
                    } else {
                        let end = outer_close.unwrap_or(tr.end);
                        let first = p.body.first().map_or(tr.start, |(_, r)| r.start);
                        (line_end(code, end), indent_of(code, first), line.clone())
                    };
                    out.push(at, format!("\n{indent}{line}"));
                }
                None => {
                    if after.is_some() {
                        return Err(format!("{} has no such step.", self.name_of(from)));
                    }
                    // The last step of a time step comes before its `tick`, not after it.
                    let tick = p.body.iter().find(|(k, r)| {
                        *k == SyntaxKind::IDENT
                            && code[r.clone()].eq_ignore_ascii_case("tick")
                            && starts_line(code, r.start)
                    });
                    if let Some((_, r)) = tick {
                        out.push(
                            line_start(code, r.start),
                            format!("{}{line}\n", indent_of(code, r.start)),
                        );
                        out.summary.push(format!(
                            "Added {} as a step of {}",
                            self.name_of(to),
                            self.name_of(from)
                        ));
                        continue;
                    }
                    let end = p.end.clone().unwrap_or(p.span.end..p.span.end);
                    let indent = p
                        .body
                        .first()
                        .map(|(_, r)| indent_of(code, r.start))
                        .filter(|i| !i.is_empty())
                        .unwrap_or_else(|| "  ".into());
                    if starts_line(code, end.start) {
                        out.push(line_start(code, end.start), format!("{indent}{line}\n"));
                    } else {
                        out.push(end.start, format!("\n{indent}{line}\n"));
                    }
                }
            }
            out.summary.push(format!(
                "Added {} as a step of {}",
                self.name_of(to),
                self.name_of(from)
            ));
        }
        Ok(())
    }

    /// Adds the values a procedure in the code sets.
    fn add_sets(&self, out: &mut Edits) -> Result<(), String> {
        let code = self.src.code;
        let c = &self.src.c;
        let d = self.src.d;
        let additions = self.src.additions;
        let agents = self.agents;
        for a in additions {
            let Addition::Set {
                procedure,
                owner,
                name,
                value,
            } = a
            else {
                continue;
            };
            let value = value.trim();
            if !one_expression(value) {
                return Err(format!("\"{value}\" can't be the value of {name}."));
            }
            let var = format!("var:{}:{}", owner.trim_start_matches("agent:"), up(name));
            let declared = d
                .blocks
                .iter()
                .any(|b| b.id == var && b.state == BlockState::Bound)
                || additions
                    .iter()
                    .any(|b| b.block_id().as_deref() == Some(var.as_str()));
            let owners = agents
                .iter()
                .find(|x| x.id == *owner)
                .map(|x| x.plural.clone())
                .unwrap_or_else(|| owner.trim_start_matches("agent:").to_ascii_lowercase());
            if !declared {
                return Err(format!("{name} isn't a variable of {owners}."));
            }
            let p = c
                .proc(procedure.trim_start_matches("proc:"))
                .filter(|_| !self.is_new(procedure))
                .ok_or_else(|| {
                    format!(
                        "{} isn't in the model's code (it may be in an included file); set {name} there.",
                        self.name_of(procedure)
                    )
                })?;
            let line = if owner == "agent:OBSERVER" {
                format!("set {name} {value}")
            } else {
                format!("ask {owners} [ set {name} {value} ]")
            };
            let reset = p.body.iter().find(|(k, r)| {
                *k == SyntaxKind::IDENT && code[r.clone()].eq_ignore_ascii_case("reset-ticks")
            });
            match reset {
                Some((_, r)) if starts_line(code, r.start) => out.push(
                    line_start(code, r.start),
                    format!("{}{line}\n", indent_of(code, r.start)),
                ),
                Some((_, r)) => out.push(r.start, format!("{line} ")),
                None => {
                    let end = p.end.clone().unwrap_or(p.span.end..p.span.end);
                    let indent = p
                        .body
                        .first()
                        .map(|(_, r)| indent_of(code, r.start))
                        .filter(|i| !i.is_empty())
                        .unwrap_or_else(|| "  ".into());
                    if starts_line(code, end.start) {
                        out.push(line_start(code, end.start), format!("{indent}{line}\n"));
                    } else {
                        out.push(end.start, format!("\n{indent}{line}\n"));
                    }
                }
            }
            out.summary.push(format!(
                "{} sets {name} to {value}",
                self.name_of(procedure)
            ));
        }
        Ok(())
    }
}

/// The singular a `breed [ plural singular ]` declaration gives, as written.
fn singular_in(code: &str, plural: &str) -> Option<String> {
    let c = Code::read(code);
    let d = c
        .decls
        .iter()
        .find(|d| d.keyword == "breed" && breed_named(code, d, plural))?;
    let (tokens, _) = lex(&code[d.span.clone()]);
    let text = &code[d.span.clone()];
    tokens
        .iter()
        .filter(|t| t.kind == SyntaxKind::IDENT)
        .map(|t| text[t.span.clone()].to_owned())
        .nth(2)
}

fn breed_named(code: &str, d: &Decl, plural: &str) -> bool {
    let (tokens, _) = lex(&code[d.span.clone()]);
    let text = &code[d.span.clone()];
    tokens
        .iter()
        .filter(|t| t.kind == SyntaxKind::IDENT)
        .nth(1)
        .is_some_and(|t| text[t.span.clone()].eq_ignore_ascii_case(plural))
}

/// The indentation of the last name line in a one-name-per-line list.
fn previous_name_indent(code: &str, open: usize, close: usize) -> String {
    let inner = &code[open..line_start(code, close)];
    inner
        .lines()
        .rev()
        .find(|l| !l.trim().is_empty() && !l.contains('['))
        .map(|l| l.chars().take_while(|c| c.is_whitespace()).collect())
        .unwrap_or_else(|| "  ".into())
}

/// The procedure a new one goes after: its offset (after `end`), or `None` for none.
fn place_after(
    c: &Code,
    d: &Diagram,
    _id: &str,
    owner: &Option<String>,
    caller: Option<&str>,
) -> Option<usize> {
    let ctx = |upper: &str| -> Option<String> {
        d.blocks
            .iter()
            .find(|b| b.id == format!("proc:{upper}"))
            .and_then(|b| b.owner.clone())
    };
    let end_of = |p: &Proc| p.end.as_ref().map_or(p.span.end, |e| e.end);
    if let Some(caller) = caller
        && let Some(cp) = c.proc(caller.trim_start_matches("proc:"))
    {
        // The caller's other steps that run as the same agents; the last one in the code.
        let callees: BTreeSet<String> = d
            .edges
            .iter()
            .filter(|e| e.from == caller && e.kind == super::EdgeKind::Calls)
            .map(|e| e.to.trim_start_matches("proc:").to_owned())
            .collect();
        if owner.is_some()
            && let Some(p) = c
                .procs
                .iter()
                .filter(|p| callees.contains(&p.upper) && ctx(&p.upper) == *owner)
                .max_by_key(|p| p.span.start)
        {
            return Some(end_of(p));
        }
        if ctx(&cp.upper) == *owner || owner.is_none() {
            return Some(end_of(cp));
        }
    }
    if owner.is_some()
        && let Some(p) = c
            .procs
            .iter()
            .filter(|p| ctx(&p.upper) == *owner)
            .max_by_key(|p| p.span.start)
    {
        return Some(end_of(p));
    }
    if let Some(caller) = caller
        && let Some(cp) = c.proc(caller.trim_start_matches("proc:"))
    {
        return Some(end_of(cp));
    }
    None
}

/// The end of the code section named after an agent type, when the code is split.
fn section_end_for(code: &str, owner: &Option<String>, agents: &[AgentNames]) -> Option<usize> {
    let o = owner.as_ref()?;
    let plural = agents
        .iter()
        .find(|a| a.id == *o)?
        .plural
        .to_ascii_lowercase();
    if !split::is_split(code) {
        return None;
    }
    let mut at = 0;
    for s in split::sections(code) {
        let len = s.marker.as_ref().map_or(0, |m| m.len()) + s.text.len();
        if s.name.eq_ignore_ascii_case(&plural) {
            // Before the blank lines at the end of the section.
            let text = &code[at..at + len];
            return Some(at + text.trim_end().len());
        }
        at += len;
    }
    None
}

/// For the body token at `i`: the agents of the innermost `ask` around it (if it names them),
/// and the end of the outermost bracket around it.
fn enclosing(
    code: &str,
    body: &[(SyntaxKind, Range<usize>)],
    i: usize,
    agents: &[AgentNames],
) -> (Option<String>, Option<usize>) {
    let mut stack: Vec<(usize, Option<String>)> = Vec::new();
    let word = |j: usize| -> String {
        body.get(j)
            .filter(|(k, _)| *k == SyntaxKind::IDENT)
            .map(|(_, r)| code[r.clone()].to_ascii_lowercase())
            .unwrap_or_default()
    };
    // The agents an `ask` names right after it.
    let agent_of = |w: &str| -> Option<String> {
        let w = w.to_ascii_lowercase();
        agents
            .iter()
            .find(|a| a.plural.eq_ignore_ascii_case(&w))
            .map(|a| a.id.clone())
    };
    let mut ask_at: Option<(usize, Option<String>)> = None;
    for (j, (k, _)) in body.iter().enumerate().take(i) {
        match k {
            SyntaxKind::L_BRACKET => {
                let ctx = match ask_at.take() {
                    Some((depth, ctx)) if depth == stack.len() => ctx,
                    other => {
                        ask_at = other;
                        None
                    }
                };
                stack.push((j, ctx));
            }
            SyntaxKind::R_BRACKET => {
                stack.pop();
            }
            SyntaxKind::IDENT if word(j) == "ask" => {
                ask_at = Some((stack.len(), agent_of(&word(j + 1))));
            }
            _ => {}
        }
    }
    let inside = stack.iter().rev().find_map(|(_, c)| c.clone());
    let outer_close = stack.first().map(|(open, _)| {
        let mut depth = 0i32;
        for (k, r) in &body[*open..] {
            match k {
                SyntaxKind::L_BRACKET => depth += 1,
                SyntaxKind::R_BRACKET => {
                    depth -= 1;
                    if depth == 0 {
                        return r.start;
                    }
                }
                _ => {}
            }
        }
        body.last().map_or(0, |(_, r)| r.end)
    });
    (inside, outer_close)
}

#[cfg(test)]
mod tests;

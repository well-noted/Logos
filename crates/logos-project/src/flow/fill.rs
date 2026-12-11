//! Filling the gaps that building code from a concept chart leaves.
//!
//! [`super::build`] marks what a chart doesn't determine with lines that hold [`TODO`]: a
//! comment of its own, or a placeholder statement that keeps the model running with the
//! comment after it. [`todos`] lists those lines; [`fill`] replaces some of them with code and
//! changes nothing else, so a proposal that goes through it (the assistant's, through
//! `flow.fill`) can't change what the chart determined. [`describe`] writes the chart as text
//! for the assistant.

use std::collections::{BTreeMap, BTreeSet};

use logos_syntax::{parse, structure_of};
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

use super::concept::{self, ConceptKind, Sign};
use super::generate::{Code, indent_of, line_end, line_start};
use super::{EdgeKind, FlowFile};

/// What marks a line for filling in.
pub const TODO: &str = "; TODO (fill in):";

/// A line marked [`TODO`].
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct Todo {
    /// The line number, from 1.
    pub line: usize,
    /// The procedure the line is in, in lower case.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub procedure: Option<String>,
    /// What the line says is missing: its text after "TODO (fill in):".
    pub text: String,
    /// The whole line as it is now, without its indentation.
    pub current: String,
}

/// Code for one line marked [`TODO`].
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct Fill {
    /// The line's text after "TODO (fill in):", as [`todos`] lists it.
    pub todo: String,
    /// The procedure the line is in; needed only when several marked lines say the same.
    #[serde(default)]
    pub procedure: Option<String>,
    /// The NetLogo that takes the line's place: one or more statements, without `to` or `end`.
    pub code: String,
}

fn normal(s: &str) -> String {
    s.split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
        .to_lowercase()
}

/// The lines of `code` marked [`TODO`], in order.
pub fn todos(code: &str) -> Vec<Todo> {
    let c = Code::read(code);
    let mut out = Vec::new();
    let mut at = 0;
    for (i, line) in code.split_inclusive('\n').enumerate() {
        if let Some(k) = line.find(TODO) {
            let procedure = c
                .procs
                .iter()
                .find(|p| p.span.start <= at && at < p.span.end)
                .map(|p| p.upper.to_lowercase());
            out.push(Todo {
                line: i + 1,
                procedure,
                text: line[k + TODO.len()..].trim().to_owned(),
                current: line.trim().to_owned(),
            });
        }
        at += line.len();
    }
    out
}

/// The code with each fill in place of its marked line: a comment with what the line said,
/// then the fill's code at the line's indentation. Nothing else changes. Returns the code and
/// one line per fill.
pub fn fill(code: &str, fills: &[Fill]) -> Result<(String, Vec<String>), String> {
    if fills.is_empty() {
        return Err("There is nothing to fill in.".into());
    }
    let marked = todos(code);
    let starts: Vec<usize> = code
        .split_inclusive('\n')
        .scan(0, |at, l| {
            let s = *at;
            *at += l.len();
            Some(s)
        })
        .collect();
    let mut used: BTreeSet<usize> = BTreeSet::new();
    let mut edits: Vec<(usize, usize, String)> = Vec::new();
    let mut summary = Vec::new();
    for f in fills {
        if f.code.trim().is_empty() {
            return Err(format!("The code for \"{}\" is empty.", f.todo));
        }
        let want = normal(f.todo.trim().trim_start_matches(TODO));
        let place = f.procedure.as_deref().map(normal);
        let t = marked
            .iter()
            .find(|t| {
                !used.contains(&t.line)
                    && normal(&t.text) == want
                    && place
                        .as_ref()
                        .is_none_or(|p| t.procedure.as_deref() == Some(p.as_str()))
            })
            .ok_or_else(|| {
                format!(
                    "No line marked \"TODO (fill in)\" says \"{}\"{}; only those lines can be filled in.",
                    f.todo.trim(),
                    f.procedure
                        .as_deref()
                        .map(|p| format!(" in {p}"))
                        .unwrap_or_default()
                )
            })?;
        used.insert(t.line);
        let start = starts[t.line - 1];
        let end = line_end(code, start);
        let indent = indent_of(code, start);
        let mut text = format!("{indent}; {}", t.text);
        for l in dedent(&f.code) {
            text.push('\n');
            if !l.is_empty() {
                text.push_str(&indent);
                text.push_str(&l);
            }
        }
        edits.push((line_start(code, start), end, text));
        summary.push(format!(
            "Filled in {}{}",
            t.text,
            t.procedure
                .as_deref()
                .map(|p| format!(" ({p})"))
                .unwrap_or_default()
        ));
    }
    edits.sort_by_key(|(s, _, _)| *s);
    let mut out = code.to_owned();
    for (s, e, text) in edits.iter().rev() {
        out.replace_range(*s..*e, text);
    }
    // The fills stay inside their lines: the procedures and declarations are the same, and the
    // brackets still match.
    let (a, b) = (structure_of([code]), structure_of([out.as_str()]));
    let shape = |s: &logos_syntax::Structure| {
        (
            s.procedures.clone(),
            s.globals.clone(),
            s.turtles_own.clone(),
            s.patches_own.clone(),
            s.breeds.iter().map(|b| b.name.clone()).collect::<Vec<_>>(),
        )
    };
    if shape(&a) != shape(&b) {
        return Err(
            "A fill can only hold statements; it can't add or change procedures or declarations."
                .into(),
        );
    }
    if parse(&out).errors.len() > parse(code).errors.len() {
        return Err("The fills leave brackets that don't match.".into());
    }
    Ok((out, summary))
}

/// The lines of `text` without the indentation they all share, and without blank lines at the
/// start and end.
fn dedent(text: &str) -> Vec<String> {
    let lines: Vec<&str> = text.trim_matches('\n').lines().collect();
    let common = lines
        .iter()
        .filter(|l| !l.trim().is_empty())
        .map(|l| l.len() - l.trim_start().len())
        .min()
        .unwrap_or(0);
    lines
        .iter()
        .map(|l| {
            if l.trim().is_empty() {
                String::new()
            } else {
                l[common..].trim_end().to_owned()
            }
        })
        .collect()
}

/// [`describe`], then what the model already has: its agent types (patches, globals, the breeds
/// in the code and those planned with Add) with their ids and variables, its procedures and its
/// interface values, so the assistant gives chart blocks to those and uses their names instead
/// of adding them again. `d` is the model's diagram.
pub fn describe_with(f: &FlowFile, d: &super::Diagram) -> String {
    use super::{BlockKind, BlockState};
    let mut out = describe(f);
    // A block a concept block was built into is described with the chart already.
    let built: BTreeSet<&str> = d
        .blocks
        .iter()
        .filter(|b| concept::is_concept(&b.id))
        .flat_map(|b| b.code.iter().chain(&b.parts).map(String::as_str))
        .collect();
    let mut lines = Vec::new();
    for a in d
        .blocks
        .iter()
        .filter(|b| b.kind == BlockKind::Agent && !concept::is_concept(&b.id))
        .filter(|b| !built.contains(b.id.as_str()))
    {
        let vars: Vec<&str> = d
            .blocks
            .iter()
            .filter(|v| v.kind == BlockKind::Variable && v.owner.as_deref() == Some(a.id.as_str()))
            .filter(|v| !built.contains(v.id.as_str()))
            .map(|v| v.name.as_str())
            .collect();
        let what = match (a.id.as_str(), a.state) {
            ("agent:OBSERVER", _) => "globals, the world",
            ("agent:PATCHES", _) => "the patches",
            (_, BlockState::Planned) => "an agent type planned, not yet in the code",
            _ => "an agent type in the code",
        };
        lines.push(format!(
            "- {} \"{}\": {what}{}",
            a.id,
            a.name,
            if vars.is_empty() {
                String::new()
            } else {
                format!("; its variables: {}", vars.join(", "))
            }
        ));
    }
    let names = |kinds: &[BlockKind]| -> Vec<&str> {
        d.blocks
            .iter()
            .filter(|b| kinds.contains(&b.kind) && b.state == BlockState::Bound)
            .filter(|b| !concept::is_concept(&b.id) && !built.contains(b.id.as_str()))
            .map(|b| b.name.as_str())
            .collect()
    };
    let procs = names(&[BlockKind::Process, BlockKind::Reporter]);
    if !procs.is_empty() {
        lines.push(format!("- Procedures in the code: {}", procs.join(", ")));
    }
    let params = names(&[BlockKind::Parameter]);
    if !params.is_empty() {
        lines.push(format!(
            "- Sliders and other interface values: {}",
            params.join(", ")
        ));
    }
    out.push_str(
        "\nAlready in the model. Give a state, process or decision to one of these agent types \
         by its id as the owner, and name a state after a variable listed here to use that \
         variable; Build code then uses them instead of adding new ones:\n",
    );
    for l in lines {
        out.push_str(&l);
        out.push('\n');
    }
    out
}

/// The concept chart as text: the time unit and the chart's default for rates and thresholds,
/// each block with its id, kind, owner, the code it was built into, its marks (a
/// starting value or count that is a slider, a process that varies at random) and its
/// description, then the sequence, the decisions' branches and the influences, each influence
/// with whether its rate, threshold or effect is a slider.
pub fn describe(f: &FlowFile) -> String {
    let chart = f.chart.clone().unwrap_or_default();
    let blocks: BTreeMap<&str, &super::PlannedBlock> = f
        .planned
        .iter()
        .filter(|p| concept::is_concept(&p.id))
        .map(|p| (p.id.as_str(), p))
        .collect();
    let name = |id: &str| -> String {
        match id {
            "agent:OBSERVER" => "the world".into(),
            "agent:PATCHES" => "patches".into(),
            _ => blocks
                .get(id)
                .map(|p| format!("\"{}\"", p.name))
                .unwrap_or_else(|| id.trim_start_matches("agent:").to_lowercase()),
        }
    };
    let mut out = format!(
        "Concept chart. One step of the sequence is one {}. Rates and thresholds are {} unless \
         an influence says otherwise. Every chart also has two blocks of its own: agent:PATCHES \
         (the patches) and agent:OBSERVER (globals, the world); give a state, process or decision \
         to them as its owner, and don't add an agent type for the patches or the world.\
         \n\nBlocks:\n",
        chart.time_unit,
        if chart.rate_sliders {
            "sliders on the Interface"
        } else {
            "values set in setup"
        }
    );
    for p in blocks.values() {
        let Some(k) = ConceptKind::of(p.kind, p.role) else {
            continue;
        };
        let kind = match k {
            ConceptKind::Natural => "natural process",
            ConceptKind::Social => "social process",
            ConceptKind::State => "state",
            ConceptKind::Decision => "yes/no decision",
            ConceptKind::Agent => "agent type",
            ConceptKind::Note => "note",
        };
        out.push_str(&format!("- {} \"{}\": {kind}", p.id, p.name));
        if let Some(o) = &p.owner {
            let verb = match k {
                ConceptKind::State => "of",
                ConceptKind::Decision => "decided by",
                _ => "done by",
            };
            out.push_str(&format!(", {verb} {}", name(o)));
        }
        if let Some(c) = &p.code {
            out.push_str(&format!(
                "; in the code: {}",
                c.rsplit(':').next().unwrap_or(c).to_lowercase()
            ));
        }
        match k {
            ConceptKind::State if p.slider => out.push_str(if p.name.trim_end().ends_with('?') {
                "; its starting value is a switch on the Interface"
            } else {
                "; its starting value is a slider on the Interface"
            }),
            ConceptKind::Agent if p.slider => {
                out.push_str("; how many there are at the start is a slider on the Interface")
            }
            ConceptKind::Natural | ConceptKind::Social
                if p.conventions.contains(&concept::Convention::Random) =>
            {
                out.push_str("; varies at random")
            }
            _ => {}
        }
        if let Some(d) = &p.description {
            out.push_str(&format!(
                ". {}",
                d.split_whitespace().collect::<Vec<_>>().join(" ")
            ));
        }
        out.push('\n');
    }
    let edges = |kinds: &[EdgeKind]| -> Vec<String> {
        f.planned_edges
            .iter()
            .filter(|e| kinds.contains(&e.kind))
            .filter(|e| blocks.contains_key(e.from.as_str()) && blocks.contains_key(e.to.as_str()))
            .map(|e| {
                let outcome;
                let what = match (e.kind, e.sign) {
                    (EdgeKind::LeadsTo, _) => "leads to",
                    (EdgeKind::Outcome, _) => {
                        outcome = format!("if {:?}, leads to", e.label.as_deref().unwrap_or(""));
                        outcome.as_str()
                    }
                    (EdgeKind::Yes, _) => "if yes, leads to",
                    (EdgeKind::No, _) => "if no, leads to",
                    (_, Some(Sign::Plus)) => "raises (+)",
                    (_, Some(Sign::Minus)) => "lowers (-)",
                    _ => "influences",
                };
                // What the influence gives Build code, which can be a slider.
                let kind_of =
                    |id: &str| blocks.get(id).and_then(|p| ConceptKind::of(p.kind, p.role));
                let value = match (kind_of(&e.from), kind_of(&e.to)) {
                    _ if e.kind != EdgeKind::Influences => None,
                    (Some(ConceptKind::State), Some(ConceptKind::State)) => Some("effect"),
                    (
                        Some(ConceptKind::Natural | ConceptKind::Social),
                        Some(ConceptKind::State),
                    ) => Some("rate"),
                    (Some(ConceptKind::State), Some(ConceptKind::Decision)) => Some("threshold"),
                    _ => None,
                };
                let mark = match value {
                    Some(v) if e.slider.unwrap_or(chart.rate_sliders) => {
                        format!("; its {v} is a slider on the Interface")
                    }
                    Some(v) => format!("; its {v} is set in setup"),
                    None => String::new(),
                };
                format!("- {} {what} {}{mark}\n", name(&e.from), name(&e.to))
            })
            .collect()
    };
    let seq = edges(&[
        EdgeKind::LeadsTo,
        EdgeKind::Yes,
        EdgeKind::No,
        EdgeKind::Outcome,
    ]);
    if !seq.is_empty() {
        out.push_str(&format!(
            "\nOrder within one {}:\n{}",
            chart.time_unit,
            seq.concat()
        ));
    }
    let inf = edges(&[EdgeKind::Influences]);
    if !inf.is_empty() {
        out.push_str(&format!("\nInfluences:\n{}", inf.concat()));
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    const CODE: &str = "globals [ price ]

to setup
  clear-all
  set price 0  ; TODO (fill in): what \"Price\" starts at
  reset-ticks
end

to trade  ; trader procedure
  ; TODO (fill in): what \"Trade\" does
end

to-report sell?  ; trader reporter
  report random-float 1 < 0.5  ; TODO (fill in): when the answer to \"Sell?\" is yes
end
";

    fn one(todo: &str, code: &str) -> Fill {
        Fill {
            todo: todo.into(),
            procedure: None,
            code: code.into(),
        }
    }

    #[test]
    fn marked_lines_are_listed_with_their_procedures() {
        let t = todos(CODE);
        assert_eq!(t.len(), 3);
        assert_eq!(t[0].line, 5);
        assert_eq!(t[0].procedure.as_deref(), Some("setup"));
        assert_eq!(t[0].text, "what \"Price\" starts at");
        assert_eq!(t[1].procedure.as_deref(), Some("trade"));
        assert_eq!(
            t[2].current,
            "report random-float 1 < 0.5  ; TODO (fill in): when the answer to \"Sell?\" is yes"
        );
    }

    #[test]
    fn a_fill_replaces_its_line_and_nothing_else() {
        let (out, summary) = fill(
            CODE,
            &[
                one(
                    "what \"Trade\" does",
                    "  if sell? [\n    set price price + 1\n  ]",
                ),
                one("WHAT \"Price\"   starts at", "set price 10"),
            ],
        )
        .unwrap();
        assert_eq!(summary.len(), 2);
        assert!(out.contains("  ; what \"Price\" starts at\n  set price 10\n  reset-ticks"));
        assert!(
            out.contains(
                "  ; what \"Trade\" does\n  if sell? [\n    set price price + 1\n  ]\nend"
            )
        );
        // Every other line is as it was.
        let kept = |s: &str| {
            s.lines()
                .filter(|l| {
                    !l.to_lowercase().contains("price")
                        && !l.contains("Trade")
                        && !l.contains("sell? [")
                        && l.trim() != "]"
                })
                .map(str::to_owned)
                .collect::<Vec<_>>()
        };
        assert_eq!(kept(&out), kept(CODE));
        assert_eq!(todos(&out).len(), 1);
    }

    #[test]
    fn the_chart_as_text_gives_ids_and_marks() {
        let mut f = FlowFile::parse(include_str!(
            "../../../../app/dev/examples/fishery/Fishery.flow.json"
        ))
        .unwrap();
        let text = describe(&f);
        assert!(text.contains("Rates and thresholds are values set in setup unless"));
        assert!(text.contains(
            "- concept:1 \"Fishers\": agent type; how many there are at the start is a slider \
             on the Interface. Families who fish the bay."
        ));
        assert!(text.contains(
            "- concept:2 \"Weather\": natural process, done by the world; varies at random."
        ));
        assert!(text.contains(
            "- concept:5 \"Fish stock\": state, of the world; its starting value is a slider on the Interface."
        ));
        assert!(text.contains("- concept:3 \"Storminess\": state, of the world. How rough"));
        // An influence's rate, threshold or effect: its own mark, else the chart's default.
        assert!(text.contains(
            "- \"Fish\" lowers (-) \"Fish stock\"; its rate is a slider on the Interface\n"
        ));
        assert!(text.contains(
            "- \"Fish stock\" raises (+) \"Go out fishing?\"; its threshold is set in setup\n"
        ));
        assert!(
            text.contains(
                "- \"Fish stock\" lowers (-) \"Fish price\"; its effect is set in setup\n"
            )
        );
        assert!(text.contains("- \"Fish price\" raises (+) \"Sell the catch\"\n"));
        f.chart.as_mut().unwrap().rate_sliders = true;
        let text = describe(&f);
        assert!(text.contains("Rates and thresholds are sliders on the Interface unless"));
        assert!(text.contains(
            "- \"Fish stock\" lowers (-) \"Fish price\"; its effect is a slider on the Interface\n"
        ));
    }

    #[test]
    fn the_chart_as_text_lists_what_the_model_has() {
        let code = "breed [ homesteads homestead ]\nhomesteads-own [ debt ]\npatches-own [ topsoil ]\n\nto setup\n  clear-all\nend\n";
        let model = logos_nlogox::Nlogox::parse(format!(
            "<?xml version=\"1.0\" encoding=\"utf-8\"?>\n<model version=\"NetLogo 7.0.4\" snapToGrid=\"true\">\n  <code><![CDATA[{code}]]></code>\n  <widgets>\n  </widgets>\n  <info></info>\n  <turtleShapes></turtleShapes>\n  <linkShapes></linkShapes>\n</model>\n"
        ))
        .unwrap();
        let f = FlowFile::default();
        let d = super::super::diagram(&model, &[], Some(&f));
        let text = describe_with(&f, &d);
        assert!(
            text.contains("- agent:OBSERVER \"globals\": globals, the world\n"),
            "{text}"
        );
        assert!(
            text.contains("- agent:PATCHES \"patches\": the patches; its variables: topsoil\n"),
            "{text}"
        );
        assert!(text.contains("- agent:HOMESTEADS \"homesteads\": an agent type in the code; its variables: debt\n"), "{text}");
        assert!(text.contains("- Procedures in the code: setup\n"), "{text}");
    }

    #[test]
    fn only_marked_lines_can_be_filled() {
        // A line that isn't marked.
        assert!(fill(CODE, &[one("clear-all", "clear-all show 1")]).is_err());
        // The same line twice.
        assert!(
            fill(
                CODE,
                &[
                    one("what \"Trade\" does", "show 1"),
                    one("what \"Trade\" does", "show 2")
                ]
            )
            .is_err()
        );
        // A new procedure, or brackets that don't match.
        assert!(
            fill(
                CODE,
                &[one("what \"Trade\" does", "end\nto cheat\n  set price 0")]
            )
            .is_err()
        );
        assert!(fill(CODE, &[one("what \"Trade\" does", "ask turtles [")]).is_err());
        // In a procedure it isn't in.
        let mut f = one("what \"Trade\" does", "show 1");
        f.procedure = Some("setup".into());
        assert!(fill(CODE, &[f]).is_err());
        assert!(fill(CODE, &[]).is_err());
    }
}

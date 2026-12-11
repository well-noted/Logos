//! Model flowcharts as capabilities: `flow.read` gives the
//! diagram the Flowchart tab draws, with the process overview and scheduling text of ODD, and
//! `flow.add` adds agent types, variables, parameters, procedures and steps the way the
//! Flowchart's Add does, inserting text only. `flow.fill` fills in the lines that
//! building code from a concept chart marked, and changes nothing else. `flow.concept`
//! edits the concept chart, with the edits waiting on the canvas for the user's approval
//! where the app shows them, and `flow.build` is Build code. The reading and the writing are
//! `logos_project::flow`; this module adds the decision rules and analyses kept in other
//! files. A model can have several charts (`logos_project::flow::charts`): `flow.read` and
//! `flow.concept` take the one they act on, the main chart if left out, and `flow.build`
//! builds from the main chart only.

use std::collections::HashMap;
use std::path::Path;

use logos_nlogox::Nlogox;
use logos_project::flow::charts::{self, Chart};
use logos_project::flow::concept::ConceptEdit;
use logos_project::flow::fill::Fill;
use logos_project::flow::proposal::{self, ChangeKind, Proposal};
use logos_project::flow::{self, Addition, BlockKind, Diagram, EdgeKind, Extra, FlowFile};
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use toml_edit::DocumentMut;

use crate::edit::{Edit, EditSpec};
use crate::host::{ChartEdited, ModelEdit};
use crate::proposals::{Decided, Proposer};
use crate::{
    Actor, Approve, CallError, Capability, Category, Change, Channel, ChartRule, Context, Entry,
    ErrorKind, Preview, chart_entry, entry,
};

pub(crate) fn entries() -> Vec<Entry> {
    vec![
        entry::<FlowRead>(),
        entry::<Edit<FlowAdd>>(),
        chart_entry::<Edit<FlowFill>>(ChartRule::Card(ChangeKind::Fill)),
        chart_entry::<FlowConcept>(ChartRule::Canvas),
        chart_entry::<FlowBuild>(ChartRule::Card(ChangeKind::Build)),
    ]
}

fn invalid(message: impl Into<String>) -> CallError {
    CallError::new(ErrorKind::InvalidParams, message)
}

/// The chart a call acts on: the one named `chart`, or the model's main chart.
pub fn chart_of(model_path: &Path, chart: Option<&str>) -> Result<Chart, CallError> {
    charts::find(model_path, chart).map_err(invalid)
}

/// Refuses a chart other than the main one, which is the only one Build code builds from.
pub fn main_only(model_path: &Path, chart: Option<&str>, what: &str) -> Result<(), CallError> {
    let c = chart_of(model_path, chart)?;
    if c.main {
        return Ok(());
    }
    Err(invalid(format!(
        "{what} builds from the model's main chart, \"{}\", not \"{}\"; the Flowchart can make \"{}\" the main chart",
        charts::main(model_path).name,
        c.name,
        c.name
    )))
}

/// A chart file as text, empty when there is none.
pub fn chart_text(path: &Path) -> Result<String, CallError> {
    match std::fs::read_to_string(path) {
        Ok(t) => Ok(t),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(String::new()),
        Err(e) => Err(CallError::failed(format!(
            "{} can't be read: {e}",
            path.display()
        ))),
    }
}

/// A chart file, or an empty one.
pub fn read_chart(path: &Path) -> Result<FlowFile, CallError> {
    let text = chart_text(path)?;
    if text.is_empty() {
        return Ok(FlowFile::default());
    }
    FlowFile::parse(&text)
        .map_err(|e| CallError::failed(format!("{} can't be read: {e}", path.display())))
}

/// Writes a chart file.
pub fn write_chart(path: &Path, f: &FlowFile) -> Result<(), CallError> {
    std::fs::write(path, f.to_json())
        .map_err(|e| CallError::failed(format!("can't write {}: {e}", path.display())))
}

/// Adds the widgets Build code made from the model's concept chart to what the
/// Interface's drawer lists ([`flow::build::waiting`]): a slider or switch takes the chart's
/// values in place of the ones guessed from how the code uses its name, and the monitors and
/// plots come as a list of their own. `f` is the model's diagram file.
pub fn with_chart_widgets(
    report: &mut logos_lsp::unbound::UnboundReport,
    model: &Nlogox,
    f: &FlowFile,
) {
    use flow::build::WidgetKind;
    use logos_lsp::unbound::UnboundItem;
    let code = model.code().unwrap_or_default();
    let blank = |name: &str, role: &str, kind: &str, reason: String| UnboundItem {
        name: name.to_owned(),
        role: role.to_owned(),
        widget_kind: kind.to_owned(),
        reason,
        line: 0,
        column: 0,
        start: 0,
        end: 0,
        min: None,
        max: None,
        step: None,
        default_value: None,
        on: None,
        choices: Vec::new(),
        forever: None,
        display: None,
        source: None,
        x_axis: None,
        y_axis: None,
    };
    for w in flow::build::waiting(model, f) {
        let reason = format!("From the flowchart: {}", w.reason);
        match w.kind {
            WidgetKind::Slider | WidgetKind::Switch => {
                let kind = if w.kind == WidgetKind::Slider {
                    "slider"
                } else {
                    "switch"
                };
                let at = report
                    .parameters
                    .iter()
                    .position(|p| p.name.eq_ignore_ascii_case(&w.name));
                let item = match at {
                    Some(i) => &mut report.parameters[i],
                    None => {
                        // Not guessed (without a primitive table): from its first use in the code.
                        let (toks, _) = logos_syntax::lex(&code);
                        let Some(t) = toks.iter().find(|t| {
                            t.kind == logos_syntax::SyntaxKind::IDENT
                                && code[t.span.clone()].eq_ignore_ascii_case(&w.name)
                        }) else {
                            continue;
                        };
                        let before = &code[..t.span.start];
                        let mut item = blank(&w.name, "parameter", kind, String::new());
                        item.line = before.matches('\n').count() + 1;
                        item.column = before[before.rfind('\n').map_or(0, |i| i + 1)..]
                            .chars()
                            .count()
                            + 1;
                        item.start = t.span.start;
                        item.end = t.span.end;
                        report.parameters.push(item);
                        report.parameters.last_mut().expect("just pushed")
                    }
                };
                item.widget_kind = kind.to_owned();
                item.reason = reason;
                item.min = w.min.map(|v| v.to_string());
                item.max = w.max.map(|v| v.to_string());
                item.step = w.step.map(|v| v.to_string());
                item.default_value = w.value;
                item.on = w.on;
                item.choices.clear();
            }
            WidgetKind::Monitor | WidgetKind::Plot => {
                let kind = if w.kind == WidgetKind::Monitor {
                    "monitor"
                } else {
                    "plot"
                };
                report.chart.push(UnboundItem {
                    display: Some(w.name.clone()),
                    source: w.source.clone(),
                    x_axis: w.x_axis.clone(),
                    y_axis: w.y_axis.clone(),
                    ..blank(&w.name, "output", kind, reason)
                });
            }
        }
    }
}

/// The decision rules (`behavior.toml`) and analyses (the experiments'
/// settings in `<model>.experiments.toml`) of a model, as blocks for its diagram.
pub fn extras(model_path: &Path, model: &Nlogox) -> Vec<Extra> {
    let mut out = Vec::new();
    let dir = model_path.parent().unwrap_or(Path::new("."));
    let code = model.code().unwrap_or_default();
    if let Ok(Some(mut b)) = crate::behavior::BehaviorSettings::load_for(dir, &code) {
        b.legacy = crate::behavior::uses_legacy_names(&code);
        for (breed, cfg) in &b.breeds {
            let up = breed.to_ascii_uppercase();
            let n = b.breed_names(breed);
            let mut edges: Vec<(String, EdgeKind)> = [n.init, n.decide, n.observe]
                .into_iter()
                .map(|p| (format!("proc:{}", p.to_ascii_uppercase()), EdgeKind::Calls))
                .collect();
            edges.push((format!("agent:{up}"), EdgeKind::Writes));
            out.push(Extra {
                id: format!("decision:{up}"),
                kind: BlockKind::Decision,
                name: cfg.paradigm.label().to_owned(),
                detail: Some(format!("decision rule; peers: {}", cfg.topology.label())),
                owner: Some(format!("agent:{up}")),
                edges,
            });
        }
    }
    let stem = model_path
        .file_stem()
        .map(|s| s.to_string_lossy().into_owned())
        .unwrap_or_default();
    let settings = model_path.with_file_name(format!("{stem}.experiments.toml"));
    let Some(doc) = std::fs::read_to_string(&settings)
        .ok()
        .and_then(|t| t.parse::<DocumentMut>().ok())
    else {
        return out;
    };
    let titles: HashMap<String, String> = crate::notebook::analysis_catalog()
        .templates
        .into_iter()
        .map(|t| (t.kind, t.title))
        .collect();
    for e in model.experiment_elements() {
        let Some(name) = model.attribute_value(e, "name") else {
            continue;
        };
        let cfg = crate::notebook::AnalysisConfig::from_doc(&doc, &name);
        for (i, item) in cfg.items.iter().enumerate() {
            let mut metrics: Vec<String> = Vec::new();
            let mut note = |m: &str| {
                let m = m.trim().to_ascii_lowercase();
                if !m.is_empty() && !metrics.contains(&m) {
                    metrics.push(m);
                }
            };
            note(&item.metric);
            item.metrics.iter().for_each(|m| note(m));
            item.bindings.values().for_each(|m| note(m));
            out.push(Extra {
                id: format!("analysis:{name}:{i}"),
                kind: BlockKind::Analysis,
                name: titles
                    .get(&item.kind)
                    .cloned()
                    .unwrap_or_else(|| item.kind.replace('_', " ")),
                detail: Some(if item.discipline.is_empty() {
                    format!("analysis of {name}")
                } else {
                    format!("{}, analysis of {name}", item.discipline)
                }),
                owner: None,
                edges: metrics
                    .into_iter()
                    .map(|m| (format!("metric:experiment:{m}"), EdgeKind::Reads))
                    .collect(),
            });
        }
    }
    out
}

#[derive(Debug, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct FlowReadParams {
    /// A `.nlogox` path relative to the session's model folder; the session's model if left
    /// out.
    pub model: Option<String>,
    /// Which of the model's charts, by name (the result lists them); the main chart if left
    /// out.
    #[serde(default)]
    pub chart: Option<String>,
}

#[derive(Debug, Serialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct FlowReadOutput {
    /// Blocks (agent types with their variables, parameters, procedures, decision rules,
    /// outputs, data files, analyses, and planned blocks), edges, and the steps of each
    /// command procedure in code order, entries first.
    pub diagram: Diagram,
    /// The "process overview and scheduling" part of ODD, in Markdown, from the steps of the
    /// procedures that buttons and experiments run.
    pub odd_schedule: Option<String>,
    /// The chart read.
    pub chart: Chart,
    /// Every chart of the model: the first (`<model>.flow.json`), then the others
    /// (`<model>.<name>.flow.json`). Build code builds from the main one.
    pub charts: Vec<Chart>,
}

pub struct FlowRead;

impl Capability for FlowRead {
    const NAME: &'static str = "flow.read";
    const DESCRIPTION: &'static str = "Reads the model's flowchart: agent types and variables, parameters, procedures with the agents they run as, what each calls, reads, writes, creates and removes, the order of steps in setup and go, outputs, data files, decision rules and analyses, and the ODD process overview built from it. A model can have several concept charts (an annual one beside a monthly one, say): the result lists them, and \"chart\" picks one by name; the main chart, which Build code builds from, if left out.";
    const CATEGORIES: &'static [Category] = &[Category::Read];
    type Params = FlowReadParams;
    type Output = FlowReadOutput;

    fn call(cx: &Context, p: FlowReadParams) -> Result<FlowReadOutput, CallError> {
        let path = cx.model(p.model.as_deref())?;
        let text = cx
            .host
            .text(&path)
            .ok_or_else(|| CallError::not_found(format!("cannot read {}", path.display())))?;
        let model = Nlogox::parse(text).map_err(|e| CallError::failed(e.to_string()))?;
        let code = model.code().unwrap_or_default();
        let dir = path.parent().unwrap_or(Path::new("."));
        let includes: Vec<(String, String)> = logos_syntax::structure_of([code.as_str()])
            .includes
            .iter()
            .filter_map(|inc| Some((inc.clone(), cx.host.text(&dir.join(inc))?)))
            .collect();
        let chart = chart_of(&path, p.chart.as_deref())?;
        let saved = std::fs::read_to_string(chart.path(&path))
            .ok()
            .and_then(|t| FlowFile::parse(&t).ok());
        let mut diagram =
            flow::diagram_with(&model, &includes, saved.as_ref(), &extras(&path, &model));
        let names: Vec<String> = includes.iter().map(|(n, _)| n.clone()).collect();
        if let Some(s) = cx
            .host
            .text(&dir.join(flow::behavior::settings_file(&names)))
        {
            flow::behavior::name(&mut diagram, &s);
        }
        Ok(FlowReadOutput {
            odd_schedule: flow::odd_schedule(&diagram),
            diagram,
            chart,
            charts: charts::list(&path),
        })
    }
}

#[derive(Debug, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct FlowAddParams {
    /// A `.nlogox` path relative to the session's model folder; the session's model if left
    /// out.
    pub model: Option<String>,
    /// What to add. Each is `{"add": "agent", "plural", "singular"}`, `{"add": "variable",
    /// "owner": "agent:SHEEP", "name"}` (`agent:OBSERVER` for a global), `{"add": "parameter",
    /// "name", "widget": "slider"}`, `{"add": "procedure", "name", "reporter", "owner"}` or
    /// `{"add": "call", "from": "proc:GO", "to": "proc:GRAZE", "after": 2}` (after the
    /// caller's step 2, counting from 0, as `flow.read` lists its steps; the last step if
    /// left out).
    pub additions: Vec<Addition>,
}

pub struct FlowAdd;

impl EditSpec for FlowAdd {
    const NAME: &'static str = "flow.add";
    const DESCRIPTION: &'static str = "Adds agent types, variables, parameters (as widgets), procedures and steps to the model, as the Flowchart's Add does: it only inserts lines, places a new procedure near the procedures for the same agents, and wraps a step in ask when the caller runs as other agents. A last step goes before the caller's tick. A step with \"when\" (a reporter or condition, such as a decision's reporter) runs only where it holds: {\"add\": \"call\", \"from\": \"proc:GO\", \"to\": \"proc:ABANDON-LAND\", \"when\": \"debt-too-high?\"} gives ask homesteads [ if debt-too-high? [ abandon-land ] ]. Where Build code left a line marked \"; TODO (fill in):\" for a step, fill that line with flow.fill instead, so the step is where the chart puts it. Then check the change with model.diagnostics and try it with model.try_run before saying it works.";
    type Params = FlowAddParams;

    fn model(p: &FlowAddParams) -> Option<&str> {
        p.model.as_deref()
    }

    fn edit(m: &mut Nlogox, p: &FlowAddParams) -> Result<String, CallError> {
        if p.additions.is_empty() {
            return Err(CallError::new(ErrorKind::InvalidParams, "nothing to add"));
        }
        let lines = flow::add_to_model(m, &p.additions)
            .map_err(|e| CallError::new(ErrorKind::InvalidParams, e))?;
        Ok(lines.join("; "))
    }
}

#[derive(Debug, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct FlowFillParams {
    /// A `.nlogox` path relative to the session's model folder; the session's model if left
    /// out.
    pub model: Option<String>,
    /// Code for lines marked `; TODO (fill in):`. Each is `{"todo": "<the line's text after
    /// TODO (fill in):>", "code": "<statements that replace the line>"}`, with `"procedure"`
    /// when several marked lines say the same.
    pub fills: Vec<Fill>,
}

pub struct FlowFill;

impl EditSpec for FlowFill {
    const NAME: &'static str = "flow.fill";
    const DESCRIPTION: &'static str = "Fills in lines of the model's code marked \"; TODO (fill in):\", which building code from a concept chart leaves where the chart doesn't say enough: each fill replaces one marked line with statements (a comment with the line's text is kept above them). Nothing else in the code can change, so what the chart determined stays as it is. Then check the fills with model.diagnostics and try them with model.try_run before saying they work.";
    type Params = FlowFillParams;

    fn model(p: &FlowFillParams) -> Option<&str> {
        p.model.as_deref()
    }

    fn edit(m: &mut Nlogox, p: &FlowFillParams) -> Result<String, CallError> {
        let code = m.code().map_err(|e| CallError::failed(e.to_string()))?;
        let (filled, summary) = flow::fill::fill(&code, &p.fills)
            .map_err(|e| CallError::new(ErrorKind::InvalidParams, e))?;
        m.set_code(&filled)
            .map_err(|e| CallError::failed(e.to_string()))?;
        Ok(summary.join("; "))
    }
}

#[derive(Debug, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
pub struct FlowConceptParams {
    /// A `.nlogox` path relative to the session's model folder; the session's model if left
    /// out.
    pub model: Option<String>,
    /// Which of the model's charts to change, by name (`flow.read` lists them); the main
    /// chart if left out.
    #[serde(default)]
    pub chart: Option<String>,
    /// The edits, made in order, all or none, as the Flowchart's canvas sends them: `{"op":
    /// "add", "block": {"id": "concept:<n>", "kind": "state", "name": "Fish price", "owner":
    /// "agent:OBSERVER", "x": 0, "y": 0, "description": "..."}}` (a new id, `concept:` and a
    /// number no block uses; a process is `"kind": "process"` with `"role": "natural"` or
    /// `"social"`; the kinds are `process`, `state`, `decision`, `agent` and `note`), `{"op":
    /// "change", "id", "name", "kind", "owner", "description", "detail", "slider",
    /// "conventions", "style"}` (only the fields that change; a note's `style` is the whole of
    /// how its text looks, replacing the one it had, and an added note can have one too:
    /// `{"plain": true, "size": 28, "font": "serif", "bold": true, "italic": false,
    /// "underline": true, "color": "#1565c0", "align": "left", "vertical": "up", "width":
    /// 240}`, each optional: `plain` is text with no box, `size` 4 to 400 pixels, `font` one of
    /// `sans`, `system`, `serif`, `mono`, `hand`, `align` `left`, `center` or `right`,
    /// `vertical` `up` (reads bottom to top) or `down`, `width` where its lines wrap, and `runs`
    /// to style some words: the note's text in pieces, `[{"text": "Plow "}, {"text": "more",
    /// "bold": true, "color": "#c62828"}]`, joined exactly its text, each with the `bold`,
    /// `italic`, `underline`, `color` and `size` that differ; flow.read gives a note's style),
    /// `{"op": "remove", "ids"}`, `{"op":
    /// "connect", "from", "to", "kind", "sign", "label"}` (`leadsTo`, `yes`, `no`, `outcome` or
    /// `influences`; left out, the blocks' kinds pick it; joining an agent type, of the chart or
    /// `agent:<NAME>`, makes it the other block's owner),
    /// `{"op": "changeEdge", "from", "to", "kind", "sign", "clearSign", "slider",
    /// "clearSlider", "label"}`, `{"op": "disconnect", "from", "to"}`, `{"op": "attach",
    /// "from", "to", "fromSide", "toSide"}` (the side, `top`, `right`, `bottom` or `left`, of
    /// each block the line joins; one left out goes back to the layout's), `{"op": "addOutcome",
    /// "from", "to", "label"}` (a decision with more than two answers, such as a homestead's
    /// choice to expand, hold, retire or conserve, has an outcome for each, labeled with the
    /// answer and leading to its own step; the first outcome turns the decision's yes and no
    /// into outcomes "yes" and "no"; a label is unique to its decision and has no quotes),
    /// `{"op": "relabelOutcome", "from", "label", "newLabel"}`, `{"op": "removeOutcome",
    /// "from", "label"}`, `{"op": "chart", "settings"}` or `{"op": "layout"}`. Later edits may
    /// use the blocks earlier ones add.
    pub edits: Vec<ConceptEdit>,
    /// Keep the `x` and `y` given for added blocks. Otherwise Logos places each added block
    /// next to a block it is joined to in the same edits.
    #[serde(default)]
    pub keep_places: bool,
    /// Make the chart named `chart` first when the model doesn't have it: blank, or a copy of
    /// the chart `copyOf` (its blocks, links, notes, settings and layout). `edits` can then be
    /// empty. The chart's file is `<model>.<chart>.flow.json`.
    #[serde(default)]
    pub create: bool,
    /// With `create`: the chart to copy, by name.
    #[serde(default)]
    pub copy_of: Option<String>,
}

#[derive(Debug, Clone, Serialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct FlowConceptOutput {
    /// What happened, in a few words.
    pub summary: String,
    /// The edits made at once, as one step the user can undo.
    pub applied: Vec<String>,
    /// The edits waiting on the Flowchart for the user to approve or dismiss. The chart
    /// doesn't have them until the user approves.
    pub waiting: Vec<Proposal>,
    /// What the user decided on this session's earlier proposals since the last call.
    pub decided: Vec<Decided>,
    /// The chart changed.
    pub chart: Chart,
}

pub struct FlowConcept;

impl Capability for FlowConcept {
    const NAME: &'static str = "flow.concept";
    const DESCRIPTION: &'static str = "Changes one of the model's concept charts (the Flowchart; \"chart\" names it, the main chart if left out; with \"create\": true a chart the model doesn't have yet is made first, blank or a copy of \"copyOf\", such as an annual chart beside a monthly one) with the edits its canvas makes: adds, changes and removes blocks and edges, marks sliders and random variation, sets the chart's settings or lays it out again, all or none. In the app the edits wait on the canvas for the user to approve or dismiss, unless the user's settings make them at once; the result says which wait, and later calls say what the user decided. It never changes the model's code: flow.build does, and flow.add runs a step from go, setup or another procedure of the code (a call, which a chart edit can't make). Use what the model has: every chart has the patches (agent:PATCHES) and globals (agent:OBSERVER), and the breeds in the code or planned with Add are agent:<NAME>; give a block to one of them as its owner instead of adding an agent type for it, and name a state after a variable its owner already has to use that variable (flow.read lists them).";
    const CATEGORIES: &'static [Category] = &[Category::Edit];
    type Params = FlowConceptParams;
    type Output = FlowConceptOutput;

    fn summary(p: &FlowConceptParams) -> String {
        match p.edits.len() {
            1 => "Edit the concept chart (1 edit)".into(),
            n => format!("Edit the concept chart ({n} edits)"),
        }
    }

    fn preview(_cx: &Context, p: &FlowConceptParams) -> Result<Preview, CallError> {
        Ok(Preview {
            summary: Self::summary(p),
            change: None,
        })
    }

    fn call(cx: &Context, p: FlowConceptParams) -> Result<FlowConceptOutput, CallError> {
        let path = cx.model(p.model.as_deref())?;
        // A chart asked for that isn't there yet is made first, and taken away again if the
        // edits don't fit it.
        let made = match (&p.chart, p.create) {
            (Some(name), true) if charts::find(&path, Some(name)).is_err() => {
                let copy = p
                    .copy_of
                    .as_deref()
                    .map(|c| chart_of(&path, Some(c)))
                    .transpose()?;
                Some(charts::create(&path, name, copy.as_ref()).map_err(invalid)?)
            }
            (None, true) => {
                return Err(invalid(
                    "\"create\" needs the new chart's name in \"chart\"",
                ));
            }
            _ => None,
        };
        if p.edits.is_empty() {
            if let Some(c) = made {
                return Ok(FlowConceptOutput {
                    summary: format!("Made the chart \"{}\" ({})", c.name, c.file),
                    applied: Vec::new(),
                    waiting: Vec::new(),
                    decided: Vec::new(),
                    chart: c,
                });
            }
            return Err(invalid("no edits to make"));
        }
        let r = concept_call(cx, &path, p);
        match (&r, &made) {
            (Err(_), Some(c)) => {
                let _ = charts::delete(&path, c);
            }
            (Ok(out), Some(c)) => {
                let mut out = out.clone();
                out.summary = format!(
                    "Made the chart \"{}\" ({}); {}",
                    c.name, c.file, out.summary
                );
                return Ok(out);
            }
            _ => {}
        }
        r
    }
}

/// `flow.concept` on a chart the model has.
fn concept_call(
    cx: &Context,
    path: &Path,
    p: FlowConceptParams,
) -> Result<FlowConceptOutput, CallError> {
    let path = path.to_path_buf();
    if p.edits
        .iter()
        .any(|e| matches!(e, ConceptEdit::Add { block } if block.code.is_some()))
    {
        return Err(invalid(
            "a new block has no \"code\": Build code binds blocks to the code it makes",
        ));
    }
    let chart = chart_of(&path, p.chart.as_deref())?;
    let file = chart.path(&path);
    let before = chart_text(&file)?;
    let f = read_chart(&file)?;
    let by = Proposer {
        session: cx.session.id,
        conversation: cx.session.conversation.as_ref().map(|c| c.0.clone()),
    };
    let store = cx.host.proposals();
    let waiting = match store.and_then(|s| s.waiting(&path, &chart.file)) {
        Some((other, label, _)) if other != by => {
            return Err(CallError::new(
                ErrorKind::Refused,
                format!(
                    "proposed chart edits from {label} are waiting for the user; they \
                         approve or dismiss those first"
                ),
            ));
        }
        Some((_, _, w)) => w,
        None => Vec::new(),
    };
    let (ahead, _) = proposal::apply(&f, &waiting, true);
    let mut edits = p.edits;
    if !p.keep_places {
        proposal::place_added(&ahead, &mut edits);
    }
    // All or none, against the chart as it would be with what already waits.
    ahead.clone().edit_concepts(&edits).map_err(invalid)?;
    // The user's own edits, and a session whose token allows edits, are made at once.
    let direct = (cx.session.actor == Actor::User && cx.session.channel == Channel::App)
        || cx.session.permissions.granted.is_some()
        || store.is_none();
    let approval = cx.host.chart_approval();
    let (mut now, mut wait) = if direct {
        (edits.clone(), Vec::new())
    } else {
        proposal::split(&ahead, &waiting, &edits, |k| {
            approval.of(k) == Approve::Manual
        })
        .map_err(invalid)?
    };
    let mut g = f.clone();
    if !now.is_empty() && g.edit_concepts(&now).is_err() {
        // An edit that applies only after the waiting ones waits too.
        if direct {
            return Err(invalid("the edits don't fit the chart"));
        }
        g = f.clone();
        wait = edits.clone();
        now.clear();
    }
    let mut applied = Vec::new();
    if !now.is_empty() {
        // A chart's first edit gives it the user's defaults.
        let mut first: Vec<ConceptEdit> = Vec::new();
        if f.chart.is_none()
            && !now.iter().any(|e| matches!(e, ConceptEdit::Chart { .. }))
            && let Some(settings) = cx.host.chart_defaults()
        {
            first.push(ConceptEdit::Chart { settings });
        }
        let mut h = f.clone();
        let (mut blocks, mut edges) = (Vec::new(), Vec::new());
        for (i, e) in first.iter().chain(&now).enumerate() {
            // The defaults go without saying.
            if i >= first.len() {
                applied.push(proposal::summary(&h, e));
            }
            if proposal::kind_of(&h, e) != ChangeKind::Remove {
                let (b, x) = proposal::targets(&h, e);
                blocks.extend(b);
                edges.extend(x);
            }
            h.edit_concepts(std::slice::from_ref(e)).map_err(invalid)?;
        }
        write_chart(&file, &h)?;
        g = h;
        cx.host.chart_edited(
            &path,
            &ChartEdited {
                chart: chart.name.clone(),
                actor: cx.session.actor.label(),
                before,
                summary: applied.clone(),
                blocks,
                edges,
            },
        );
    }
    let mut proposed = Vec::new();
    if let Some(store) = store
        && !wait.is_empty()
    {
        let label = match (&cx.session.actor, &cx.session.conversation) {
            (Actor::Assistant, Some((_, title))) if !title.is_empty() => {
                format!("the assistant (\"{title}\")")
            }
            (Actor::Assistant, _) => "the assistant".to_owned(),
            (a, _) => a.label(),
        };
        proposed = store
            .propose(&path, &chart.file, &by, &label, &g, &wait)
            .map_err(invalid)?;
        cx.host.proposals_changed(&path, &chart.name);
    }
    let decided = store
        .map(|s| s.take_decided(&path, &by))
        .unwrap_or_default();
    let summary = match (applied.len(), proposed.len()) {
        (0, 1) => "Proposed 1 chart edit; it waits for the user on the Flowchart".to_owned(),
        (0, n) => format!("Proposed {n} chart edits; they wait for the user on the Flowchart"),
        (a, 0) => format!("Made {a} chart edit{}", if a == 1 { "" } else { "s" }),
        (a, n) => format!(
            "Made {a} chart edit{}; {n} wait for the user on the Flowchart",
            if a == 1 { "" } else { "s" }
        ),
    };
    Ok(FlowConceptOutput {
        summary,
        applied,
        waiting: proposed,
        decided,
        chart,
    })
}

/// What Build code makes, or made.
#[derive(Debug, Clone, Serialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct BuildView {
    /// The model change, by element, as the approval cards show it.
    pub change: Change,
    pub summary: Vec<String>,
    /// How many lines marked "TODO (fill in)" the code has.
    pub todos: usize,
    /// The sliders and switches to place from the Interface's drawer before NetLogo can
    /// compile the model.
    pub to_place: Vec<String>,
}

/// What Build code would change in a model whose text is `model_text`, without changing
/// anything. It builds from the model's main chart.
pub fn build_preview(model_path: &Path, model_text: &str) -> Result<BuildView, CallError> {
    let f = read_chart(&charts::main_file(model_path))?;
    let model =
        Nlogox::parse(model_text.to_owned()).map_err(|e| CallError::failed(e.to_string()))?;
    let b = flow::build::build(&model, &f, &logos_lsp::unbound::is_builtin).map_err(invalid)?;
    let mut n = model.clone();
    flow::build::apply(&mut n, &b).map_err(invalid)?;
    Ok(BuildView {
        change: Change::between(model_path, b.summary.join("; "), model.text(), n.text()),
        to_place: b.to_place(),
        summary: b.summary,
        todos: b.todos,
    })
}

/// Makes a model edit as one step and returns the model's text before and after, as
/// [`crate::Host::edit_model`] does.
pub type EditModel<'a> = &'a mut dyn FnMut(ModelEdit) -> Result<(String, String), CallError>;

/// Build code, for the Flowchart's button and `flow.build`: the code as one model edit made
/// with `edit_model` (so one Undo takes all of it back), then each concept block bound to the
/// code it was built into and the widgets for the Interface's drawer kept in the diagram file.
/// Undo leaves the bindings: a block whose code is gone is planned again, and its widgets
/// leave the drawer.
pub fn build_into(model_path: &Path, edit_model: EditModel) -> Result<BuildView, CallError> {
    let file = charts::main_file(model_path);
    let mut f = read_chart(&file)?;
    let mut made: Option<flow::build::Built> = None;
    let (before, after) = edit_model(&mut |n| {
        let b = flow::build::build(n, &f, &logos_lsp::unbound::is_builtin).map_err(invalid)?;
        flow::build::apply(n, &b).map_err(invalid)?;
        let summary = b.summary.join("; ");
        made = Some(b);
        Ok(summary)
    })?;
    let b = made.ok_or_else(|| CallError::failed("Build code made nothing"))?;
    f.keep_built(&b);
    write_chart(&file, &f)?;
    Ok(BuildView {
        change: Change::between(model_path, b.summary.join("; "), &before, &after),
        to_place: b.to_place(),
        summary: b.summary,
        todos: b.todos,
    })
}

#[derive(Debug, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct FlowBuildParams {
    /// A `.nlogox` path relative to the session's model folder; the session's model if left
    /// out.
    pub model: Option<String>,
    /// The chart to build from, which must be the model's main chart; the main chart if left
    /// out.
    #[serde(default)]
    pub chart: Option<String>,
}

pub struct FlowBuild;

impl Capability for FlowBuild {
    const NAME: &'static str = "flow.build";
    const DESCRIPTION: &'static str = "Builds as much working code as the model's main concept chart determines (only the main chart builds; another chart, such as an annual summary beside a monthly chart, is refused), as the Flowchart's Build code does: breeds, variables, globals, procedures, decisions, setup and go, inserting lines only, as one model edit the user can undo. Concept blocks are bound to the code built from them; the sliders, monitors and plots it makes wait in the Interface's drawer; what the chart doesn't determine is marked \"; TODO (fill in):\" for flow.fill. Then check the change with model.diagnostics and try it with model.try_run before saying it works.";
    const CATEGORIES: &'static [Category] = &[Category::Edit];
    type Params = FlowBuildParams;
    type Output = BuildView;

    fn summary(_p: &FlowBuildParams) -> String {
        "Build code from the concept chart".into()
    }

    fn preview(cx: &Context, p: &FlowBuildParams) -> Result<Preview, CallError> {
        let path = cx.model(p.model.as_deref())?;
        main_only(&path, p.chart.as_deref(), "Build code")?;
        let text = cx
            .host
            .text(&path)
            .ok_or_else(|| CallError::not_found(format!("cannot read {}", path.display())))?;
        let v = build_preview(&path, &text)?;
        Ok(Preview {
            summary: format!(
                "Build code from the concept chart: {}",
                v.summary.join("; ")
            ),
            change: Some(v.change),
        })
    }

    fn call(cx: &Context, p: FlowBuildParams) -> Result<BuildView, CallError> {
        let path = cx.model(p.model.as_deref())?;
        main_only(&path, p.chart.as_deref(), "Build code")?;
        let actor = cx.session.actor.label();
        build_into(&path, &mut |e| cx.host.edit_model(&path, &actor, e))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn fill_changes_only_marked_lines() {
        let text = "<?xml version=\"1.0\" encoding=\"utf-8\"?>\n<model version=\"NetLogo 7.0.4\" snapToGrid=\"true\">\n  <code><![CDATA[globals [ price ]\nto setup\n  set price 0  ; TODO (fill in): what \"Price\" starts at\nend\n]]></code>\n  <widgets>\n  </widgets>\n  <info></info>\n</model>\n";
        let mut m = Nlogox::parse(text).unwrap();
        let p = FlowFillParams {
            model: None,
            fills: vec![Fill {
                todo: "what \"Price\" starts at".into(),
                procedure: None,
                code: "set price 5".into(),
            }],
        };
        let summary = FlowFill::edit(&mut m, &p).unwrap();
        assert_eq!(summary, "Filled in what \"Price\" starts at (setup)");
        assert_eq!(
            m.code().unwrap(),
            "globals [ price ]\nto setup\n  ; what \"Price\" starts at\n  set price 5\nend\n"
        );
        let p = FlowFillParams {
            model: None,
            fills: vec![Fill {
                todo: "globals".into(),
                procedure: None,
                code: "set price 1".into(),
            }],
        };
        let e = FlowFill::edit(&mut m, &p).unwrap_err();
        assert_eq!(e.kind, ErrorKind::InvalidParams);
    }

    #[test]
    fn the_drawer_lists_the_charts_widgets_with_its_values() {
        let f = FlowFile::parse(include_str!(
            "../../../app/dev/examples/fishery/Fishery.flow.json"
        ))
        .unwrap();
        let blank = Nlogox::parse(include_str!(
            "../../../app/dev/examples/fishery/Fishery.nlogox"
        ))
        .unwrap();
        let b = flow::build::build(&blank, &f, &logos_lsp::unbound::is_builtin).unwrap();
        let mut m = blank.clone();
        flow::build::apply(&mut m, &b).unwrap();
        let mut f = f;
        f.keep_built(&b);
        // Without a primitive table nothing is guessed, but the chart's sliders are known.
        let mut report = logos_lsp::unbound::infer_unbound(&m, &[], None);
        // A guess from how the code uses a name gives way to the chart's values.
        let mut guess = report.commands[0].clone();
        guess.name = "fish-rate".into();
        guess.role = "parameter".into();
        guess.max = Some("100".into());
        report.parameters.push(guess);
        with_chart_widgets(&mut report, &m, &f);
        let names: Vec<&str> = report.parameters.iter().map(|p| p.name.as_str()).collect();
        assert_eq!(
            names,
            ["fish-rate", "initial-number-fishers", "initial-fish-stock"]
        );
        let rate = &report.parameters[0];
        assert_eq!(
            (
                rate.widget_kind.as_str(),
                rate.min.as_deref(),
                rate.max.as_deref(),
                rate.step.as_deref(),
                rate.default_value
            ),
            ("slider", Some("0"), Some("1"), Some("0.01"), Some(0.1))
        );
        assert_eq!(
            rate.reason,
            "From the flowchart: how much \"Fish\" lowers \"Fish stock\""
        );
        let fishers = &report.parameters[1];
        assert!(fishers.line > 1 && fishers.start > 0);
        assert_eq!(
            &m.code().unwrap()[fishers.start..fishers.end],
            "initial-number-fishers"
        );
        // Monitors and plots come as a list of their own; setup and go as procedures nothing runs.
        let chart: Vec<(&str, &str)> = report
            .chart
            .iter()
            .map(|c| (c.widget_kind.as_str(), c.name.as_str()))
            .collect();
        assert_eq!(chart[0], ("monitor", "Fishers"));
        assert_eq!(chart.len(), 7);
        let plot = report
            .chart
            .iter()
            .find(|c| c.name == "Fish stock")
            .unwrap();
        assert_eq!(
            (plot.source.as_deref(), plot.x_axis.as_deref()),
            (Some("plot fish-stock"), Some("years"))
        );
        let commands: Vec<&str> = report.commands.iter().map(|c| c.name.as_str()).collect();
        assert_eq!(commands, ["setup", "go"]);
    }
}

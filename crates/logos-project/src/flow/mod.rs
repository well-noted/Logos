//! Model flowcharts.
//!
//! A flowchart is a diagram of a model that is bound to its code. [`diagram`] reads it from the
//! model: the agent types and their variables, the parameters the widgets define, the
//! procedures, what each procedure calls, reads and writes, the order of steps in the entry
//! procedures (`setup`, `go`), the data files the code opens, and the monitors, plots and
//! BehaviorSpace metrics. The code stays the truth for everything bound to it; the diagram
//! file `<model>.flow.json` ([`FlowFile`]) only holds what the code can't: where the user put
//! each block, hidden blocks, notes, and planned blocks and edges that have no code yet.
//!
//! The reading is lexical. NetLogo doesn't let a local name shadow a global, a procedure or an
//! agent variable, so a name in a procedure body that matches one of those is that thing, and
//! no primitive table is needed. What runs in which agent's context comes from `ask`,
//! `create-<breeds>`, `hatch`, `sprout`, `[ ] of`, the callers of a procedure, and the
//! "; household procedure" comments the Models Library uses.

use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::ops::Range;
use std::path::{Path, PathBuf};

use logos_nlogox::{Nlogox, WidgetData};
use logos_syntax::{SyntaxKind, lex, parse};
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

use crate::split;

pub mod behavior;
pub mod build;
pub mod charts;
pub mod concept;
pub mod draft;
pub mod ends;
pub mod fill;
pub mod generate;
pub mod proposal;
pub mod remove;
pub mod setup;
pub mod text;
pub mod watch;

pub use concept::{
    ChartSettings, ConceptEdit, ConceptKind, Convention, Direction, Role, Shape, Side, Sign,
};
pub use generate::{Addition, Generated, generate};

/// The `format` value of a diagram file.
pub const FORMAT: &str = "logos-flow";
/// The newest diagram file version this module reads. Version 2 adds concept charts; a file
/// without one is written as version 1, so older readers still read it.
pub const VERSION: u32 = 2;

/// The diagram file of a model: `Wolf Sheep.nlogox` has `Wolf Sheep.flow.json`.
pub fn file_for(model: &Path) -> PathBuf {
    let stem = model
        .file_stem()
        .map(|s| s.to_string_lossy().into_owned())
        .unwrap_or_default();
    model.with_file_name(format!("{stem}.flow.json"))
}

#[derive(
    Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, JsonSchema,
)]
#[serde(rename_all = "camelCase")]
pub enum BlockKind {
    /// An agent type: a breed, turtles, patches, links, or the observer (which owns globals).
    Agent,
    /// A state variable: a global or an agent variable.
    Variable,
    /// A global an interface widget defines (slider, switch, chooser, input box).
    Parameter,
    /// A command procedure (`to`).
    Process,
    /// A reporter procedure (`to-report`).
    Reporter,
    /// A behavior-library decision rule.
    Decision,
    /// What the model reports: a monitor, a plot, or a BehaviorSpace metric.
    Metric,
    /// A file the code reads or writes.
    Data,
    /// An analysis.
    Analysis,
    /// Text the user added.
    Note,
    /// A quantity in a concept chart (a fish stock, a price), owned by an agent type, the
    /// patches or the world; it has no code yet.
    State,
}

#[derive(
    Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, JsonSchema,
)]
#[serde(rename_all = "camelCase")]
pub enum EdgeKind {
    /// A procedure, metric or button runs a procedure.
    Calls,
    /// Uses a variable's or parameter's value, or reads a data file.
    Reads,
    /// Sets a variable, or writes a data file.
    Writes,
    /// The next step of an entry procedure's schedule.
    RunsAfter,
    /// Creates agents of a type (`create-<breeds>`, `hatch`, `sprout`).
    Creates,
    /// Removes agents of a type (`die`).
    Removes,
    /// In a concept chart: the next process or decision within one time step.
    LeadsTo,
    /// In a concept chart: what follows when a decision's answer is yes.
    Yes,
    /// In a concept chart: what follows when a decision's answer is no.
    No,
    /// In a concept chart: what follows when a decision with more than two answers picks the
    /// one the edge's label names ("expand"); a decision's answers are either yes and no or
    /// such outcomes.
    Outcome,
    /// In a concept chart: a state acts on a process, a decision or another state, or a
    /// process changes a state.
    Influences,
}

/// Whether a block is in the code.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub enum BlockState {
    /// Bound to a name in the code.
    Bound,
    /// Drawn by the user; its code hasn't been written yet.
    Planned,
}

/// Where a block is defined: a source and a byte range in its text.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct DefinedAt {
    /// `None` for the model's code; otherwise the `__includes` file as written.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub file: Option<String>,
    pub start: usize,
    pub end: usize,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct Block {
    /// Stable while the name stays the same: `proc:GO`, `var:WOLVES:ENERGY`, `param:DENSITY`.
    pub id: String,
    pub kind: BlockKind,
    /// The name as written in the code, or the label of a metric.
    pub name: String,
    /// For a variable, the agent block that owns it. For a procedure, the agent block it runs
    /// as, when that is known.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub owner: Option<String>,
    /// A short description: "slider 0 to 100", "monitor", "reads data/map.txt".
    #[serde(skip_serializing_if = "Option::is_none")]
    pub detail: Option<String>,
    /// The code section the definition is in, when the code is split.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub group: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub location: Option<DefinedAt>,
    /// For a procedure that a button or an experiment runs: "button", "forever button",
    /// "experiment".
    #[serde(skip_serializing_if = "Option::is_none")]
    pub entry: Option<String>,
    pub state: BlockState,
    pub x: f64,
    pub y: f64,
    pub width: f64,
    pub height: f64,
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub hidden: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub note: Option<String>,
    /// For a process in a concept chart: natural or social.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub role: Option<Role>,
    /// For a block in a concept chart: what it stands for, in the user's words.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub description: Option<String>,
    /// For a block in a concept chart whose code was built: the block of the code
    /// it was built into, which it stands for (the block is then bound).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub code: Option<String>,
    /// For a state or agent type in a concept chart: its starting value or count
    /// is a slider.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub slider: bool,
    /// For a process in a concept chart: the conventions the chart says it follows.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub conventions: Vec<Convention>,
    /// For a variable or a concept chart's state: the agent block it is a row of (its owner's
    /// container), which places it ([`contain`]).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub container: Option<String>,
    /// Why the code behind the block is likely a mistake, with how to fix it: a breed standing
    /// in for NetLogo's own patches or observer ([`logos_syntax::stand_in`]).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub warning: Option<String>,
    /// For an agent type's `behavior` row: the paradigm folded into it ([`behavior`]).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub behavior: Option<behavior::Behavior>,
    /// For a concept chart's note: its style ([`text::NoteStyle`]), which sizes it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub style: Option<text::NoteStyle>,
    /// For a concept block standing for several blocks of the code: those in the code, in
    /// order ([`FlowFile::parts`]). Such a block is bound, as one with `code` is.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub parts: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct Edge {
    pub from: String,
    pub to: String,
    pub kind: EdgeKind,
    /// How many places in the code this edge stands for.
    pub count: u32,
    /// The agent block the code runs as, when it is not the caller's own (inside `ask`).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub context: Option<String>,
    /// Every use is inside `if`, `ifelse` or `while`.
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub conditional: bool,
    /// Drawn by the user; no code yet.
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub planned: bool,
    /// For a planned call: the caller's step it comes after.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub after: Option<usize>,
    /// For an influence in a concept chart: its direction, when the user gave one.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub sign: Option<Sign>,
    /// For an influence in a concept chart: whether its rate or threshold is a
    /// slider; none when the chart's default decides.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub slider: Option<bool>,
    /// For a decision's outcome in a concept chart: the answer it stands for.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub label: Option<String>,
    /// For a line of a concept chart: the side of the block it leaves and of the block it comes
    /// into, when the user chose them (Ctrl and a drag of the line's end); none leaves the side
    /// to the layout.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub from_side: Option<Side>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub to_side: Option<Side>,
}

/// One step of an entry procedure: a procedure it runs, in code order.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct Step {
    pub block: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub context: Option<String>,
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub conditional: bool,
}

/// The steps of a command procedure in code order. For the entry procedures (which come first
/// in [`Diagram::schedules`]) this is the "process overview and scheduling" part of ODD.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct Schedule {
    pub entry: String,
    pub steps: Vec<Step>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct Diagram {
    pub blocks: Vec<Block>,
    pub edges: Vec<Edge>,
    pub schedules: Vec<Schedule>,
    /// Blocks the diagram file places that are no longer in the code (renamed or deleted).
    pub missing: Vec<String>,
    /// The concept chart's settings, when the diagram file has them.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub chart: Option<ChartSettings>,
    /// How a run ends: `go` stopping itself, and the experiments' limits ([`ends`]).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub ends: Vec<ends::End>,
    /// What `setup` starts the model with, for the concept chart's Setup box ([`setup`]).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub setup: Option<setup::Setup>,
}

/// What the diagram file keeps about a block that is in the code.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct SavedBlock {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub x: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub y: Option<f64>,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub hidden: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub note: Option<String>,
}

/// A block the user drew that has no code yet.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct PlannedBlock {
    pub id: String,
    pub kind: BlockKind,
    pub name: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub owner: Option<String>,
    /// For an agent type, its singular name; for a parameter, its widget (`slider`, ...).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub detail: Option<String>,
    pub x: f64,
    pub y: f64,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub note: Option<String>,
    /// For a process in a concept chart: natural or social.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub role: Option<Role>,
    /// For a block in a concept chart: what it stands for, in the user's words (written as a
    /// comment in the code).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub description: Option<String>,
    /// For a block in a concept chart: the id of the block of the code that Build code made
    /// from it (`proc:FISH`, `var:OBSERVER:FISH-STOCK`). While that block is in the code, the
    /// concept block is bound to it and isn't built again.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub code: Option<String>,
    /// For a state or an agent type in a concept chart: its starting value, or how
    /// many there are at the start, is a slider rather than a value set in `setup`.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub slider: bool,
    /// For a process in a concept chart: the modeling conventions the chart says it
    /// follows, which Build code writes the code for.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub conventions: Vec<Convention>,
    /// For a note in a concept chart: how its text looks, boxed or plain; left out, the note
    /// is drawn in the default style.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub style: Option<text::NoteStyle>,
}

/// An edge the user drew that has no code yet.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct PlannedEdge {
    pub from: String,
    pub to: String,
    pub kind: EdgeKind,
    /// For a call: the caller's step it comes after; none for the last step.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub after: Option<usize>,
    /// For an influence: its direction, when the user gave one.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub sign: Option<Sign>,
    /// For an influence in a concept chart: whether its rate, or the threshold a
    /// decision compares the state with, is a slider; none when the chart's default
    /// ([`ChartSettings::rate_sliders`]) decides.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub slider: Option<bool>,
    /// For a decision's outcome in a concept chart: the answer it stands for.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub label: Option<String>,
    /// For a line of a concept chart: the side of the block it leaves and of the block it comes
    /// into, when the user chose them (Ctrl and a drag of the line's end); none leaves the side
    /// to the layout.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub from_side: Option<Side>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub to_side: Option<Side>,
}

/// `<model>.flow.json`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct FlowFile {
    pub format: String,
    pub version: u32,
    #[serde(default)]
    pub blocks: BTreeMap<String, SavedBlock>,
    #[serde(default)]
    pub planned: Vec<PlannedBlock>,
    #[serde(default)]
    pub planned_edges: Vec<PlannedEdge>,
    /// The concept chart's settings, once the file has a concept chart.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub chart: Option<ChartSettings>,
    /// The widgets Build code made from the concept chart. Build code places no
    /// widgets: these wait in the Interface's drawer until the model has them
    /// ([`build::waiting`]).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub widgets: Vec<build::ChartWidget>,
    /// For a concept block that stands for several blocks of the code (steps merged into one
    /// concept): their ids, in order, by the concept block's id. A block with
    /// one stands for it through its `code` instead.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub parts: BTreeMap<String, Vec<String>>,
    /// The first chart's name, when the researcher gave it one ([`charts`]); another chart is
    /// named by its file.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub title: Option<String>,
    /// This chart is the model's main chart, the one Build code builds from, in place of the
    /// first ([`charts::main`]).
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub main: bool,
}

impl Default for FlowFile {
    fn default() -> FlowFile {
        FlowFile {
            format: FORMAT.to_owned(),
            version: 1,
            blocks: BTreeMap::new(),
            planned: Vec::new(),
            planned_edges: Vec::new(),
            chart: None,
            widgets: Vec::new(),
            parts: BTreeMap::new(),
            title: None,
            main: false,
        }
    }
}

impl FlowFile {
    pub fn parse(text: &str) -> Result<FlowFile, String> {
        let f: FlowFile = serde_json::from_str(text).map_err(|e| e.to_string())?;
        if f.format != FORMAT {
            return Err(format!("format is \"{}\", not \"{FORMAT}\"", f.format));
        }
        if f.version > VERSION {
            return Err(format!(
                "version {} is newer than this version of Logos reads ({VERSION})",
                f.version
            ));
        }
        Ok(f)
    }

    /// Lay out again: forgets every saved place, so the diagram is laid out from scratch (in
    /// lanes, [`swimlanes`]), and a concept chart's sequence is placed again
    /// ([`concept::layout`]). Hidden blocks, notes and planned blocks stay.
    pub fn lay_out_again(&mut self) {
        for b in self.blocks.values_mut() {
            b.x = None;
            b.y = None;
        }
        self.blocks.retain(|_, b| *b != SavedBlock::default());
        if self.planned.iter().any(|p| concept::is_concept(&p.id)) {
            concept::layout(self);
        }
    }

    /// Pretty JSON with a final line ending, so the file diffs well in Git. The version is 2
    /// when the file has a concept chart and 1 otherwise.
    pub fn to_json(&self) -> String {
        let mut f = self.clone();
        f.version = if self.uses_concepts() { 2 } else { 1 };
        let mut s = serde_json::to_string_pretty(&f).expect("diagram file serializes");
        s.push('\n');
        s
    }
}

// ---- sizes and layout ----------------------------------------------------------------------

/// Width of every block.
pub const BLOCK_WIDTH: f64 = 180.0;
/// Height of a block that is one line.
pub const BLOCK_HEIGHT: f64 = 36.0;
/// Height of an agent block's title.
pub const AGENT_HEADER: f64 = 32.0;
/// Height of each variable row in an agent block.
pub const ROW_HEIGHT: f64 = 22.0;
const COLUMN_GAP: f64 = 90.0;
/// The height at which the input, state and output columns wrap, at the least.
const MIN_COLUMN_HEIGHT: f64 = 600.0;
const ROW_GAP: f64 = 16.0;

// ---- reading the model ---------------------------------------------------------------------

/// The diagram of a model: what its code, widgets and experiments say, laid out, with the
/// diagram file's positions, notes and planned blocks applied.
///
/// `includes` holds the `__includes` files that could be read: the name as written in the
/// code, and the text.
pub fn diagram(model: &Nlogox, includes: &[(String, String)], saved: Option<&FlowFile>) -> Diagram {
    diagram_with(model, includes, saved, &[])
}

/// A block from outside the model's file: a decision rule (`logos-behavior.toml`) or an
/// analysis (`<model>.experiments.toml`). The caller reads those files; this module
/// doesn't depend on their formats.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct Extra {
    /// `decision:HOUSEHOLDS`, `analysis:<experiment>:<n>`.
    pub id: String,
    pub kind: BlockKind,
    pub name: String,
    #[serde(default)]
    pub detail: Option<String>,
    /// For a decision, the agent block it is for.
    #[serde(default)]
    pub owner: Option<String>,
    /// Edges from this block; ones to blocks the diagram doesn't have are left out.
    #[serde(default)]
    pub edges: Vec<(String, EdgeKind)>,
}

/// [`diagram`] with decision and analysis blocks.
pub fn diagram_with(
    model: &Nlogox,
    includes: &[(String, String)],
    saved: Option<&FlowFile>,
    extras: &[Extra],
) -> Diagram {
    let code = model.code().unwrap_or_default();
    let mut sources: Vec<(Option<String>, String)> = vec![(None, code)];
    sources.extend(includes.iter().map(|(n, t)| (Some(n.clone()), t.clone())));
    let mut r = Reader::new(&sources, model);
    r.read_widgets(model);
    r.read_experiments(model);
    r.infer_contexts();
    let mut d = r.finish();
    d.ends = ends::ends(model, &sources[0].1);
    let started = setup::setup(&d, &sources[0].1);
    d.setup = (!started.starts.is_empty() || !started.counts.is_empty()).then_some(started);
    // A breed standing in for the patches or the observer. One named `observer` has the
    // globals' block (`agent:OBSERVER`), so the breeds are taken from the code, not the blocks.
    use logos_syntax::stand_in::{stand_in, stand_in_warning};
    for breed in &logos_syntax::structure_of(sources.iter().map(|(_, s)| s.as_str())).breeds {
        let names = std::iter::once(&breed.name).chain(&breed.singular);
        let (Some(s), false) = (names.filter_map(|n| stand_in(n)).next(), breed.is_link) else {
            continue;
        };
        let id = format!("agent:{}", breed.name);
        if let Some(b) = d.blocks.iter_mut().find(|b| b.id == id) {
            b.warning = Some(stand_in_warning(&breed.name.to_ascii_lowercase(), s));
        }
    }
    for x in extras {
        if d.blocks.iter().any(|b| b.id == x.id) {
            continue;
        }
        d.blocks.push(Block {
            id: x.id.clone(),
            kind: x.kind,
            name: x.name.clone(),
            owner: x.owner.clone(),
            detail: x.detail.clone(),
            group: None,
            location: None,
            entry: None,
            state: BlockState::Bound,
            x: 0.0,
            y: 0.0,
            width: BLOCK_WIDTH,
            height: BLOCK_HEIGHT,
            hidden: false,
            note: None,
            role: None,
            description: None,
            code: None,
            slider: false,
            conventions: Vec::new(),
            container: None,
            warning: None,
            behavior: None,
            style: None,
            parts: Vec::new(),
        });
    }
    for x in extras {
        for (to, kind) in &x.edges {
            if d.blocks.iter().any(|b| b.id == *to)
                && !d
                    .edges
                    .iter()
                    .any(|e| e.from == x.id && e.to == *to && e.kind == *kind)
            {
                d.edges.push(Edge {
                    from: x.id.clone(),
                    to: to.clone(),
                    kind: *kind,
                    count: 1,
                    context: None,
                    conditional: false,
                    planned: false,
                    after: None,
                    sign: None,
                    slider: None,
                    label: None,
                    from_side: None,
                    to_side: None,
                });
            }
        }
    }
    layout(&mut d);
    if let Some(f) = saved {
        apply_saved(&mut d, f);
    }
    let library = sources.iter().find_map(|(n, t)| {
        let n = n.as_deref()?;
        behavior::LIBRARY_FILES
            .iter()
            .any(|f| n.eq_ignore_ascii_case(f))
            .then_some((n, t.as_str()))
    });
    behavior::fold(&mut d, library);
    // A concept block stands for the code it was built into, and is the one the chart draws.
    let warned: BTreeMap<String, String> = d
        .blocks
        .iter()
        .filter_map(|b| Some((b.id.clone(), b.warning.clone()?)))
        .collect();
    for b in &mut d.blocks {
        if let Some(w) = b.code.as_ref().and_then(|c| warned.get(c)) {
            b.warning = Some(w.clone());
        }
    }
    contain(&mut d);
    swimlanes(&mut d, saved);
    contain(&mut d);
    d
}

/// Space between the steps and the state blocks, kept for the lines between them.
const CHANNEL: f64 = 2.0 * COLUMN_GAP;

/// Lays the diagram out in lanes beside the sequence of steps, so most lines are short hops across a narrow gap:
/// before the steps, the inputs (parameters, files read); after them, past a channel for the lines, the
/// blocks that hold the state (agent types, patches, globals, with their rows); after those,
/// the outputs (monitors, plots, metrics, files written, analyses). Along the sequence each
/// is level with what it is joined to: a state block with the steps joined to it or its rows
/// and the steps it runs, an input with the steps that read it, an output with the rows it
/// shows; then they are moved apart so none overlap. Steps of the code that the chart doesn't
/// have go before the chart's own: right before them what a button runs (`setup`, `go`), before
/// those the rest. Blocks the user moved stay where they are.
/// A chart that runs left to right gets the same lanes, one above another.
fn swimlanes(d: &mut Diagram, f: Option<&FlowFile>) {
    let across = d
        .chart
        .as_ref()
        .is_some_and(|c| c.direction == Direction::Right);
    let pinned: BTreeSet<String> = f
        .map(|f| {
            f.blocks
                .iter()
                .filter(|(_, s)| s.x.is_some() && s.y.is_some())
                .map(|(id, _)| id.clone())
                .collect()
        })
        .unwrap_or_default();
    // A block of the code that a concept block stands for is drawn as that block.
    let stands: HashMap<String, String> = d
        .blocks
        .iter()
        .filter(|b| concept::is_concept(&b.id))
        .flat_map(|b| {
            b.code
                .iter()
                .chain(&b.parts)
                .map(|c| (c.clone(), b.id.clone()))
        })
        .collect();
    let index: HashMap<String, usize> = d
        .blocks
        .iter()
        .enumerate()
        .map(|(i, b)| (b.id.clone(), i))
        .collect();
    // What a line to `id` is drawn to: its row, or the concept block that stands for it.
    let shown = |id: &str| -> Option<usize> {
        let id = stands.get(id).map(String::as_str).unwrap_or(id);
        index.get(id).copied()
    };
    // Along the sequence, and across it.
    let main = |b: &Block| if across { b.x } else { b.y };
    let main_len = |b: &Block| if across { b.width } else { b.height };
    let cross = |b: &Block| if across { b.y } else { b.x };
    let cross_len = |b: &Block| if across { b.height } else { b.width };
    // A reporter no procedure calls (one only monitors and metrics use) goes with the outputs.
    let called: BTreeSet<&str> = d
        .edges
        .iter()
        .filter(|e| e.kind == EdgeKind::Calls && e.from.starts_with("proc:"))
        .map(|e| e.to.as_str())
        .collect();
    let feeds_outputs = |b: &Block| {
        b.kind == BlockKind::Reporter
            && !concept::is_concept(&b.id)
            && !called.contains(b.id.as_str())
    };
    let is_step = |b: &Block| {
        matches!(
            b.kind,
            BlockKind::Process | BlockKind::Reporter | BlockKind::Decision
        ) && b.container.is_none()
            && !stands.contains_key(&b.id)
            && !feeds_outputs(b)
    };
    let steps: Vec<usize> = (0..d.blocks.len())
        .filter(|&i| is_step(&d.blocks[i]))
        .collect();
    if steps.is_empty() {
        return;
    }
    let shift = |b: &mut Block, dm: f64, dc: f64| {
        if across {
            b.x += dm;
            b.y += dc;
        } else {
            b.y += dm;
            b.x += dc;
        }
    };
    // The code's own steps before the chart's.
    let chart_steps: Vec<usize> = steps
        .iter()
        .copied()
        .filter(|&i| concept::is_concept(&d.blocks[i].id))
        .collect();
    let code_steps: Vec<usize> = steps
        .iter()
        .copied()
        .filter(|&i| !concept::is_concept(&d.blocks[i].id) && !pinned.contains(&d.blocks[i].id))
        .collect();
    if !chart_steps.is_empty() && !code_steps.is_empty() {
        let fold = |d: &Diagram, ix: &[usize], f: &dyn Fn(&Block) -> f64, min: bool| {
            ix.iter().map(|&i| f(&d.blocks[i])).fold(
                if min {
                    f64::INFINITY
                } else {
                    f64::NEG_INFINITY
                },
                |a, b| if min { a.min(b) } else { a.max(b) },
            )
        };
        // What a button or an experiment runs (`setup`, `go`) sits right before the chart's
        // steps, so the time step's loop (`app/src/flowloop.ts`) is short; the code's other
        // steps, which the chart doesn't have, go before those.
        let (entries, helpers): (Vec<usize>, Vec<usize>) = code_steps
            .iter()
            .copied()
            .partition(|&i| d.blocks[i].entry.is_some());
        let mut edge = fold(d, &chart_steps, &cross, true);
        let top = fold(d, &chart_steps, &main, true);
        for group in [entries, helpers] {
            if group.is_empty() {
                continue;
            }
            let dc = edge - COLUMN_GAP - fold(d, &group, &|b| cross(b) + cross_len(b), false);
            let dm = top - fold(d, &group, &main, true);
            for &i in &group {
                shift(&mut d.blocks[i], dm, dc);
            }
            edge = fold(d, &group, &cross, true);
        }
    }
    let lo = steps
        .iter()
        .map(|&i| cross(&d.blocks[i]))
        .fold(f64::INFINITY, f64::min);
    let hi = steps
        .iter()
        .map(|&i| cross(&d.blocks[i]) + cross_len(&d.blocks[i]))
        .fold(f64::NEG_INFINITY, f64::max);
    let start = steps
        .iter()
        .map(|&i| main(&d.blocks[i]))
        .fold(f64::INFINITY, f64::min);

    // What each block is joined to, as drawn.
    let mut joined: HashMap<usize, Vec<usize>> = HashMap::new();
    let container_of = |i: usize, d: &Diagram| -> usize {
        d.blocks[i]
            .container
            .as_deref()
            .and_then(|c| index.get(c).copied())
            .unwrap_or(i)
    };
    for e in &d.edges {
        let (Some(a), Some(b)) = (shown(&e.from), shown(&e.to)) else {
            continue;
        };
        for (x, y) in [(a, b), (b, a)] {
            joined.entry(x).or_default().push(y);
            let c = container_of(x, d);
            if c != x {
                joined.entry(c).or_default().push(y);
            }
        }
    }
    // The steps an agent type runs belong with it too.
    for &s in &steps {
        if let Some(o) = d.blocks[s].owner.as_deref().and_then(shown) {
            joined.entry(o).or_default().push(s);
        }
    }
    let read_files: BTreeSet<&str> = d
        .edges
        .iter()
        .filter(|e| e.kind == EdgeKind::Reads && e.to.starts_with("data:"))
        .map(|e| e.to.as_str())
        .collect();
    let free = |b: &Block| !pinned.contains(&b.id) && !stands.contains_key(&b.id);
    let lane_of = |b: &Block| -> Option<u8> {
        if !free(b) || b.container.is_some() {
            return None;
        }
        match b.kind {
            BlockKind::Parameter => Some(0),
            BlockKind::Data if read_files.contains(b.id.as_str()) => Some(0),
            BlockKind::Agent => Some(1),
            BlockKind::Metric | BlockKind::Data => Some(2),
            _ if feeds_outputs(b) => Some(2),
            // Analyses read the outputs, so they come after them.
            BlockKind::Analysis => Some(3),
            _ => None,
        }
    };
    let lanes: [Vec<usize>; 4] = [0u8, 1, 2, 3].map(|l| {
        (0..d.blocks.len())
            .filter(|&i| lane_of(&d.blocks[i]) == Some(l))
            .collect()
    });
    let far = |lane: &[usize]| {
        lane.iter()
            .map(|&i| cross_len(&d.blocks[i]))
            .fold(BLOCK_WIDTH, f64::max)
    };
    let (state_far, output_far) = (far(&lanes[1]), far(&lanes[2]));
    for (l, members) in lanes.iter().enumerate() {
        // Where along the sequence each wants to be: level with the middle of what it is
        // joined to, among the blocks already placed (steps, then state blocks and their rows).
        let mut want: Vec<(Option<f64>, usize)> = members
            .iter()
            .map(|&i| {
                let at: Vec<f64> = joined
                    .get(&i)
                    .into_iter()
                    .flatten()
                    .filter(|&&j| j != i)
                    .filter(|&&j| match l {
                        0 | 1 => is_step(&d.blocks[j]),
                        // Outputs by the rows, blocks and steps they show; analyses by the
                        // outputs they read.
                        2 => {
                            !matches!(d.blocks[j].kind, BlockKind::Parameter | BlockKind::Analysis)
                                && lane_of(&d.blocks[j]) != Some(2)
                        }
                        _ => lane_of(&d.blocks[j]) == Some(2),
                    })
                    .map(|&j| main(&d.blocks[j]) + main_len(&d.blocks[j]) / 2.0)
                    .collect();
                let mid = (!at.is_empty()).then(|| at.iter().sum::<f64>() / at.len() as f64);
                (mid.map(|m| m - main_len(&d.blocks[i]) / 2.0), i)
            })
            .collect();
        want.sort_by(|(a, i), (b, j)| match (a, b) {
            (Some(a), Some(b)) => a.total_cmp(b).then(i.cmp(j)),
            (Some(_), None) => std::cmp::Ordering::Less,
            (None, Some(_)) => std::cmp::Ordering::Greater,
            (None, None) => i.cmp(j),
        });
        let gap = if l == 1 { 2.0 * ROW_GAP } else { ROW_GAP };
        let mut end = f64::NEG_INFINITY;
        for (at, i) in want {
            let b = &d.blocks[i];
            // Where it wants to be, or after the one before it; one joined to nothing follows.
            let after = if end.is_finite() {
                end + gap
            } else {
                f64::NEG_INFINITY
            };
            let m = at.unwrap_or(after.max(start)).max(after);
            let c = match l {
                0 => lo - COLUMN_GAP - cross_len(b),
                1 => hi + CHANNEL,
                2 => hi + CHANNEL + state_far + COLUMN_GAP,
                _ => hi + CHANNEL + state_far + output_far + 2.0 * COLUMN_GAP,
            };
            let (dm, dc) = (m - main(b), c - cross(b));
            end = m + main_len(b);
            let id = b.id.clone();
            shift(&mut d.blocks[i], dm, dc);
            // Rows go with their block.
            for r in d.blocks.iter_mut() {
                if r.container.as_deref() == Some(id.as_str()) {
                    shift(r, dm, dc);
                }
            }
        }
    }
}

/// Makes every variable and every concept chart state a row of its owner's block, its
/// container: a variable of its agent block; a state of the agent type that owns it (or of the concept block that stands for that
/// agent type's code), of the patches, or of globals when it names no owner, as Build code
/// treats it. A variable that a built state stands for is that state's row. The rows of a
/// container are ordered by the mean position, along the sequence, of the steps they are joined
/// to, so lines to them cross less; rows joined to no step keep their order, after the others.
pub fn contain(d: &mut Diagram) {
    let stands: HashMap<String, String> = d
        .blocks
        .iter()
        .filter(|b| concept::is_concept(&b.id))
        .flat_map(|b| {
            b.code
                .iter()
                .chain(&b.parts)
                .map(|c| (c.clone(), b.id.clone()))
        })
        .collect();
    let containers: BTreeSet<String> = d
        .blocks
        .iter()
        .filter(|b| b.kind == BlockKind::Agent)
        .map(|b| b.id.clone())
        .collect();
    let mut rows: Vec<(usize, String)> = Vec::new();
    for (i, b) in d.blocks.iter().enumerate() {
        let state = b.kind == BlockKind::State && concept::is_concept(&b.id);
        if !(b.kind == BlockKind::Variable || state)
            || (b.kind == BlockKind::Variable && stands.contains_key(&b.id))
        {
            continue;
        }
        let owner = b.owner.as_deref().unwrap_or("agent:OBSERVER");
        let c = stands
            .get(owner)
            .cloned()
            .unwrap_or_else(|| owner.to_owned());
        if containers.contains(&c) {
            rows.push((i, c));
        }
    }
    // Where each row's steps are, along the sequence: down a chart that runs top to bottom (and
    // the diagram read from the code), across one that runs left to right.
    let across = d
        .chart
        .as_ref()
        .is_some_and(|c| c.direction == Direction::Right);
    let step: HashMap<&str, f64> = d
        .blocks
        .iter()
        .filter(|b| {
            matches!(
                b.kind,
                BlockKind::Process | BlockKind::Reporter | BlockKind::Decision
            )
        })
        .map(|b| {
            let at = if across {
                b.x + b.width / 2.0
            } else {
                b.y + b.height / 2.0
            };
            (b.id.as_str(), at)
        })
        .collect();
    let mut joined: HashMap<&str, Vec<f64>> = HashMap::new();
    for e in &d.edges {
        for (row, other) in [(&e.from, &e.to), (&e.to, &e.from)] {
            if let Some(at) = step.get(other.as_str()) {
                joined.entry(row.as_str()).or_default().push(*at);
            }
        }
    }
    let mean = |id: &str| {
        joined
            .get(id)
            .filter(|v| !v.is_empty())
            .map(|v| v.iter().sum::<f64>() / v.len() as f64)
    };
    let mut by_container: BTreeMap<String, Vec<(Option<f64>, usize)>> = BTreeMap::new();
    for (i, c) in &rows {
        by_container
            .entry(c.clone())
            .or_default()
            .push((mean(&d.blocks[*i].id), *i));
    }
    for (c, mut members) in by_container {
        members.sort_by(|(a, i), (b, j)| match (a, b) {
            (Some(a), Some(b)) => a.total_cmp(b).then(i.cmp(j)),
            (Some(_), None) => std::cmp::Ordering::Less,
            (None, Some(_)) => std::cmp::Ordering::Greater,
            (None, None) => i.cmp(j),
        });
        let Some(ci) = d.blocks.iter().position(|b| b.id == c) else {
            continue;
        };
        let (x, y, w) = (d.blocks[ci].x, d.blocks[ci].y, d.blocks[ci].width);
        d.blocks[ci].height = AGENT_HEADER + ROW_HEIGHT * members.len() as f64;
        for (k, (_, i)) in members.iter().enumerate() {
            let r = &mut d.blocks[*i];
            r.x = x;
            r.y = y + AGENT_HEADER + ROW_HEIGHT * k as f64;
            r.width = w;
            r.height = ROW_HEIGHT;
            r.container = Some(c.clone());
        }
    }
}

/// A use of a name, or another fact, inside a procedure body, before contexts are known.
#[derive(Debug, Clone)]
struct Use {
    /// Upper case.
    name: String,
    write: bool,
    /// The agent the code runs as, from the code around the use; `None` means the procedure's
    /// own.
    context: Option<String>,
    conditional: bool,
}

#[derive(Debug, Clone)]
enum Fact {
    Name(Use),
    /// `create-<breeds>`, `hatch`, `sprout`: the agent block created; `None` for `hatch`,
    /// which makes agents like the one running it.
    Creates(Option<String>),
    /// `die`, in this context (`None`: the procedure's own).
    Dies(Option<String>),
    /// A data file and whether it is written.
    File {
        name: String,
        write: bool,
    },
}

struct Proc {
    name: String,
    upper: String,
    reporter: bool,
    location: DefinedAt,
    /// From a "; household procedure" comment.
    declared: Option<String>,
    facts: Vec<Fact>,
    group: Option<String>,
    /// The agent blocks this procedure runs as, once inferred; [`UNKNOWN`] when a caller asks
    /// agents the reading can't name.
    contexts: BTreeSet<String>,
}

impl Proc {
    /// The one agent block the procedure runs as, when there is one.
    fn context(&self) -> Option<String> {
        match self.contexts.iter().next() {
            Some(c) if self.contexts.len() == 1 && c != UNKNOWN => Some(c.clone()),
            _ => None,
        }
    }

    /// The agent blocks it runs as that the reading could name, other than the observer.
    fn agent_contexts(&self) -> Vec<String> {
        self.contexts
            .iter()
            .filter(|c| *c != UNKNOWN && *c != "agent:OBSERVER")
            .cloned()
            .collect()
    }
}

/// The context of code inside `ask` of agents the reading can't name (`ask prey [ ... ]`).
const UNKNOWN: &str = "?";

/// What an `ask` or `create-<breeds>` waiting for its command block gives the block.
#[derive(Debug, Clone)]
enum Pending {
    /// `ask`: the agents named so far, if any.
    Ask(Option<String>),
    /// `create-<breeds>`, `sprout-<breeds>`: the new agents.
    New(String),
    /// `hatch`: agents like the one running the code.
    Same,
}

struct Agent {
    id: String,
    name: String,
    detail: String,
    location: Option<DefinedAt>,
    group: Option<String>,
    /// (name as written, location).
    vars: Vec<(String, Option<DefinedAt>)>,
}

struct Reader {
    agents: Vec<Agent>,
    /// Breed names (plural and singular, upper case) to agent block ids.
    agent_names: HashMap<String, String>,
    /// Agent variable names (upper case) to the agent blocks that own them.
    var_owners: HashMap<String, Vec<String>>,
    /// Globals (upper case) to their names as written.
    globals: HashMap<String, String>,
    /// Widget globals: upper case to (name as written, detail).
    params: Vec<(String, String, String)>,
    procs: Vec<Proc>,
    proc_index: HashMap<String, usize>,
    /// Every procedure name (upper case), known before any body is read.
    proc_names: BTreeSet<String>,
    /// Procedures (upper case) to entry descriptions.
    entries: BTreeMap<String, String>,
    /// Entry procedures in the order the buttons and experiments name them.
    entry_order: Vec<String>,
    metrics: Vec<Metric>,
}

struct Metric {
    id: String,
    name: String,
    detail: String,
    /// The names the metric's code uses, upper case.
    uses: Vec<String>,
    /// The agent blocks it counts or reads (`count sheep`).
    agents: Vec<String>,
}

fn upper(s: &str) -> String {
    s.to_ascii_uppercase()
}

fn token_location(file: &Option<String>, span: &Range<usize>) -> DefinedAt {
    DefinedAt {
        file: file.clone(),
        start: span.start,
        end: span.end,
    }
}

/// The agent kind a "; household procedure" comment names, as written.
fn declared_kind(comment: &str) -> Option<String> {
    let words: Vec<String> = comment
        .trim_start_matches(';')
        .split(|c: char| c.is_whitespace() || c == ',' || c == '.' || c == '(' || c == ')')
        .filter(|w| !w.is_empty())
        .map(|w| w.to_ascii_lowercase())
        .collect();
    let pos = words
        .iter()
        .position(|w| w == "procedure" || w == "reporter" || w == "context")?;
    if pos == 0 {
        return None;
    }
    let kind = &words[pos - 1];
    let kind = kind.trim_end_matches("-only");
    Some(kind.to_owned())
}

impl Reader {
    fn new(sources: &[(Option<String>, String)], model: &Nlogox) -> Reader {
        let mut r = Reader {
            agents: Vec::new(),
            agent_names: HashMap::new(),
            var_owners: HashMap::new(),
            globals: HashMap::new(),
            params: Vec::new(),
            procs: Vec::new(),
            proc_index: HashMap::new(),
            proc_names: BTreeSet::new(),
            entries: BTreeMap::new(),
            entry_order: Vec::new(),
            metrics: Vec::new(),
        };
        for (word, id) in [
            ("TURTLES", "TURTLES"),
            ("TURTLE", "TURTLES"),
            ("PATCHES", "PATCHES"),
            ("PATCH", "PATCHES"),
            ("LINKS", "LINKS"),
            ("LINK", "LINKS"),
            ("OBSERVER", "OBSERVER"),
        ] {
            r.agent_names.insert(word.into(), format!("agent:{id}"));
        }
        for (file, text) in sources {
            r.read_declarations(file, text);
        }
        // Widget globals before procedure bodies, so the bodies' uses of them are found.
        r.read_parameters(model);
        for (_, text) in sources {
            for p in parse(text).source_file().procedures() {
                if let Some(n) = p.name() {
                    r.proc_names.insert(upper(n.text()));
                }
            }
        }
        for (file, text) in sources {
            r.read_procedures(file, text);
        }
        r
    }

    fn agent_mut(&mut self, id: &str, name: &str, detail: &str) -> &mut Agent {
        if let Some(i) = self.agents.iter().position(|a| a.id == id) {
            return &mut self.agents[i];
        }
        self.agents.push(Agent {
            id: id.to_owned(),
            name: name.to_owned(),
            detail: detail.to_owned(),
            location: None,
            group: None,
            vars: Vec::new(),
        });
        self.agents.last_mut().expect("just pushed")
    }

    fn read_declarations(&mut self, file: &Option<String>, text: &str) {
        let parsed = parse(text);
        let groups = section_ranges(text);
        let group_at = |offset: usize| -> Option<String> {
            groups
                .iter()
                .find(|(r, _)| r.contains(&offset))
                .map(|(_, n)| n.clone())
                .filter(|n| !n.is_empty())
        };
        // Breeds first, so `-own` declarations before their breed still find it.
        let decls: Vec<_> = parsed.source_file().declarations().collect();
        for d in &decls {
            let kw = d.keyword_lower();
            if !matches!(
                kw.as_str(),
                "breed" | "directed-link-breed" | "undirected-link-breed"
            ) {
                continue;
            }
            let names = d.names();
            let Some(plural) = names.first() else {
                continue;
            };
            let id = format!("agent:{}", upper(plural.text()));
            let detail = match kw.as_str() {
                "breed" => "breed of turtles",
                "directed-link-breed" => "breed of directed links",
                _ => "breed of undirected links",
            };
            let span: Range<usize> =
                plural.text_range().start().into()..plural.text_range().end().into();
            let group = group_at(span.start);
            let a = self.agent_mut(&id, plural.text(), detail);
            a.location = Some(token_location(file, &span));
            a.group = group;
            self.agent_names.insert(upper(plural.text()), id.clone());
            if let Some(single) = names.get(1) {
                self.agent_names.insert(upper(single.text()), id.clone());
            }
        }
        for d in &decls {
            let kw = d.keyword_lower();
            let owner = match kw.as_str() {
                "globals" => {
                    for t in d.names() {
                        let span: Range<usize> =
                            t.text_range().start().into()..t.text_range().end().into();
                        self.globals.insert(upper(t.text()), t.text().to_owned());
                        let a = self.agent_mut("agent:OBSERVER", "globals", "globals");
                        a.vars
                            .push((t.text().to_owned(), Some(token_location(file, &span))));
                    }
                    continue;
                }
                "turtles-own" => "TURTLES".to_owned(),
                "patches-own" => "PATCHES".to_owned(),
                "links-own" => "LINKS".to_owned(),
                k if k.ends_with("-own") => upper(k.trim_end_matches("-own")),
                _ => continue,
            };
            let id = format!("agent:{owner}");
            let (name, detail) = match owner.as_str() {
                "TURTLES" => ("turtles", "all turtles"),
                "PATCHES" => ("patches", "all patches"),
                "LINKS" => ("links", "all links"),
                _ => ("", "breed"),
            };
            let name = if name.is_empty() {
                owner.to_ascii_lowercase()
            } else {
                name.to_owned()
            };
            for t in d.names() {
                let span: Range<usize> = t.text_range().start().into()..t.text_range().end().into();
                let a = self.agent_mut(&id, &name, detail);
                a.vars
                    .push((t.text().to_owned(), Some(token_location(file, &span))));
                let owners = self.var_owners.entry(upper(t.text())).or_default();
                if !owners.contains(&id) {
                    owners.push(id.clone());
                }
            }
        }
    }

    fn read_procedures(&mut self, file: &Option<String>, text: &str) {
        let parsed = parse(text);
        let groups = section_ranges(text);
        let (tokens, _) = lex(text);
        let sig: Vec<&logos_syntax::Token> =
            tokens.iter().filter(|t| !t.kind.is_trivia()).collect();
        for p in parsed.source_file().procedures() {
            let Some(name) = p.name() else { continue };
            let span = p.span();
            let name_span = p.name_span().unwrap_or(span.clone());
            // "; household procedure" names the breed in the singular, which `agent_names`
            // has too.
            let declared = header_comment(text, span.start, name_span.end)
                .and_then(|c| declared_kind(&c))
                .and_then(|k| self.agent_names.get(&upper(&k)).cloned());
            let params: BTreeSet<String> = p.params().iter().map(|t| upper(t.text())).collect();
            let body_range: Range<usize> = match p.body() {
                Some(b) => b.text_range().start().into()..b.text_range().end().into(),
                None => name_span.end..name_span.end,
            };
            let body: Vec<&logos_syntax::Token> = sig
                .iter()
                .copied()
                .filter(|t| t.span.start >= body_range.start && t.span.end <= body_range.end)
                .collect();
            let facts = self.scan(text, &body, &params);
            let group = groups
                .iter()
                .find(|(r, _)| r.contains(&span.start))
                .map(|(_, n)| n.clone())
                .filter(|n| !n.is_empty());
            let up = upper(name.text());
            self.proc_index.insert(up.clone(), self.procs.len());
            self.procs.push(Proc {
                name: name.text().to_owned(),
                upper: up,
                reporter: p.is_reporter(),
                location: token_location(file, &name_span),
                declared,
                facts,
                group,
                contexts: BTreeSet::new(),
            });
        }
    }

    /// The agent block a name stands for as an agentset or agent, if it names one.
    fn agent_of_word(&self, word: &str) -> Option<String> {
        let w = upper(word);
        if let Some(id) = self.agent_names.get(&w) {
            return Some(id.clone());
        }
        match w.as_str() {
            "NEIGHBORS"
            | "NEIGHBORS4"
            | "PATCH-HERE"
            | "PATCH-AT"
            | "PATCH-AHEAD"
            | "PATCH-LEFT-AND-AHEAD"
            | "PATCH-RIGHT-AND-AHEAD"
            | "PATCH-AT-HEADING-AND-DISTANCE"
            | "PATCHES-ON" => return Some("agent:PATCHES".into()),
            "TURTLES-HERE" | "TURTLES-ON" | "TURTLES-AT" | "TURTLE-SET" => {
                return Some("agent:TURTLES".into());
            }
            "MY-LINKS" | "MY-IN-LINKS" | "MY-OUT-LINKS" | "LINK-SET" => {
                return Some("agent:LINKS".into());
            }
            _ => {}
        }
        // `<breeds>-here`, `<breeds>-on`, `<breeds>-at`, `my-<links>`, `my-in-<links>`.
        for suffix in ["-HERE", "-ON", "-AT", "-WITH"] {
            if let Some(b) = w.strip_suffix(suffix)
                && let Some(id) = self.agent_names.get(b)
            {
                return Some(id.clone());
            }
        }
        for prefix in ["MY-IN-", "MY-OUT-", "MY-"] {
            if let Some(b) = w.strip_prefix(prefix)
                && let Some(id) = self.agent_names.get(b)
            {
                return Some(id.clone());
            }
        }
        None
    }

    /// What `create-<breeds>`, `hatch-<breeds>` or `sprout-<breeds>` makes.
    fn created_by(&self, word: &str) -> Option<Pending> {
        let w = upper(word);
        match w.as_str() {
            "CREATE-TURTLES" | "CRT" | "CREATE-ORDERED-TURTLES" | "CRO" | "SPROUT" => {
                return Some(Pending::New("agent:TURTLES".into()));
            }
            "HATCH" => return Some(Pending::Same),
            _ => {}
        }
        for prefix in ["CREATE-ORDERED-", "CREATE-", "HATCH-", "SPROUT-"] {
            if let Some(b) = w.strip_prefix(prefix) {
                // `create-link-with`, `create-<links>-to`.
                let b = ["-WITH", "-TO", "-FROM"]
                    .iter()
                    .find_map(|s| b.strip_suffix(s))
                    .unwrap_or(b);
                if let Some(id) = self.agent_names.get(b) {
                    return Some(Pending::New(id.clone()));
                }
            }
        }
        None
    }

    /// The facts of one procedure body, in code order.
    fn scan(
        &self,
        text: &str,
        body: &[&logos_syntax::Token],
        params: &BTreeSet<String>,
    ) -> Vec<Fact> {
        struct Frame {
            context: Option<String>,
            conditional: bool,
        }
        // The partner of each bracket, for looking past a `[ ... ]` to an `of`.
        let mut partner: HashMap<usize, usize> = HashMap::new();
        let mut open: Vec<usize> = Vec::new();
        for (i, t) in body.iter().enumerate() {
            match t.kind {
                SyntaxKind::L_BRACKET => open.push(i),
                SyntaxKind::R_BRACKET => {
                    if let Some(o) = open.pop() {
                        partner.insert(o, i);
                    }
                }
                _ => {}
            }
        }
        let word = |i: usize| -> String {
            body.get(i)
                .filter(|t| t.kind == SyntaxKind::IDENT)
                .map(|t| text[t.span.clone()].to_ascii_lowercase())
                .unwrap_or_default()
        };
        let reads_file = body.iter().any(|t| {
            t.kind == SyntaxKind::IDENT
                && matches!(
                    text[t.span.clone()].to_ascii_lowercase().as_str(),
                    "file-read" | "file-read-line" | "file-read-characters" | "file-at-end?"
                )
        });
        let writes_file = body.iter().any(|t| {
            t.kind == SyntaxKind::IDENT
                && matches!(
                    text[t.span.clone()].to_ascii_lowercase().as_str(),
                    "file-print" | "file-write" | "file-type" | "file-show"
                )
        });

        let mut facts = Vec::new();
        let mut stack: Vec<Frame> = Vec::new();
        // An `ask` or `create-<breeds>` waiting for its command block at a depth, and how many
        // reporter blocks (`with [ ]`) come first.
        let mut pending_ctx: Option<(usize, Pending, u32)> = None;
        // An `if`, `ifelse` or `while` waiting for its blocks at a depth.
        let mut pending_cond: Option<usize> = None;
        let mut closed_at: Option<usize> = None;
        let mut locals: BTreeSet<String> = params.clone();

        for (i, t) in body.iter().enumerate() {
            let depth = stack.len();
            let here_ctx = stack.last().and_then(|f| f.context.clone());
            let here_cond = stack.last().is_some_and(|f| f.conditional);
            if t.kind != SyntaxKind::L_BRACKET
                && closed_at == Some(depth)
                && pending_cond == Some(depth)
            {
                pending_cond = None;
            }
            closed_at = None;
            match t.kind {
                SyntaxKind::L_BRACKET => {
                    let mut context = here_ctx.clone();
                    // `[ energy ] of wolves`: the block runs as the agents after `of`.
                    if let Some(&close) = partner.get(&i)
                        && word(close + 1) == "of"
                        && let Some(t) = body.get(close + 2)
                        && t.kind == SyntaxKind::IDENT
                        && let Some(a) = self.agent_of_word(&text[t.span.clone()])
                    {
                        context = Some(a);
                    }
                    if let Some((d, ctx, skip)) = pending_ctx.take() {
                        if d == depth {
                            match &ctx {
                                Pending::Ask(Some(c)) | Pending::New(c) => {
                                    context = Some(c.clone())
                                }
                                Pending::Ask(None) => context = Some(UNKNOWN.into()),
                                Pending::Same => {}
                            }
                            if skip > 0 {
                                pending_ctx = Some((d, ctx, skip - 1));
                            }
                        } else {
                            pending_ctx = Some((d, ctx, skip));
                        }
                    }
                    let conditional = here_cond || pending_cond == Some(depth);
                    stack.push(Frame {
                        context,
                        conditional,
                    });
                }
                SyntaxKind::R_BRACKET => {
                    stack.pop();
                    closed_at = Some(stack.len());
                }
                SyntaxKind::STRING => {
                    let prev = if i > 0 { word(i - 1) } else { String::new() };
                    let name = text[t.span.clone()].trim_matches('"').to_owned();
                    let file_kind = match prev.as_str() {
                        "file-open" => Some(writes_file && !reads_file),
                        "csv:from-file" | "import-pcolors" | "import-pcolors-rgb"
                        | "import-world" | "import-drawing" | "gis:load-dataset" => Some(false),
                        "csv:to-file" | "export-world" | "export-view" | "export-interface"
                        | "export-output" | "export-all-plots" => Some(true),
                        _ => None,
                    };
                    // `export-plot "name" "file"`: the second string is the file.
                    let file_kind = file_kind.or_else(|| {
                        (i > 1
                            && word(i - 2) == "export-plot"
                            && body[i - 1].kind == SyntaxKind::STRING)
                            .then_some(true)
                    });
                    if let Some(write) = file_kind {
                        facts.push(Fact::File { name, write });
                    }
                }
                SyntaxKind::IDENT => {
                    let raw = &text[t.span.clone()];
                    let w = upper(raw);
                    let prev = if i > 0 { word(i - 1) } else { String::new() };
                    if prev == "let" {
                        locals.insert(w.clone());
                        continue;
                    }
                    // Anonymous procedure arguments: `[ x -> ... ]`, `[ [a b] -> ... ]`.
                    if word(i + 1) == "->" {
                        locals.insert(w.clone());
                        continue;
                    }
                    match w.as_str() {
                        "ASK" | "ASK-CONCURRENT" | "WITHOUT-INTERRUPTION" => {
                            if w != "WITHOUT-INTERRUPTION" {
                                pending_ctx = Some((depth, Pending::Ask(None), 0));
                            }
                            continue;
                        }
                        "IF" | "IFELSE" | "WHILE" | "IFELSE-VALUE" => {
                            pending_cond = Some(depth);
                            continue;
                        }
                        "DIE" => {
                            facts.push(Fact::Dies(here_ctx.clone()));
                            continue;
                        }
                        _ => {}
                    }
                    if let Some(created) = self.created_by(raw) {
                        facts.push(Fact::Creates(match &created {
                            Pending::New(a) => Some(a.clone()),
                            _ => here_ctx.clone().filter(|c| c != UNKNOWN),
                        }));
                        pending_ctx = Some((depth, created, 0));
                        continue;
                    }
                    if let Some((d, ctx, skip)) = &mut pending_ctx
                        && *d == depth
                    {
                        if let Pending::Ask(None) = ctx
                            && let Some(a) = self.agent_of_word(raw)
                        {
                            *ctx = Pending::Ask(Some(a));
                        }
                        if matches!(
                            w.as_str(),
                            "WITH"
                                | "WITH-MAX"
                                | "WITH-MIN"
                                | "MAX-ONE-OF"
                                | "MIN-ONE-OF"
                                | "MAX-N-OF"
                                | "MIN-N-OF"
                        ) {
                            *skip += 1;
                        }
                    }
                    if locals.contains(&w) {
                        continue;
                    }
                    let known = self.proc_names.contains(&w)
                        || self.globals.contains_key(&w)
                        || self.params.iter().any(|(u, _, _)| *u == w)
                        || self.var_owners.contains_key(&w);
                    if known {
                        facts.push(Fact::Name(Use {
                            name: w,
                            write: prev == "set",
                            context: here_ctx.clone(),
                            conditional: here_cond,
                        }));
                    }
                }
                _ => {}
            }
        }
        facts
    }

    fn read_parameters(&mut self, model: &Nlogox) {
        for w in model.typed_widgets() {
            match &w.data {
                WidgetData::Slider {
                    variable, min, max, ..
                } => self.add_param(variable, format!("slider {min} to {max}")),
                WidgetData::Switch { variable, .. } => self.add_param(variable, "switch".into()),
                WidgetData::Chooser {
                    variable, choices, ..
                } => self.add_param(variable, format!("chooser, {} choices", choices.len())),
                WidgetData::Input {
                    variable,
                    input_type,
                    ..
                } => self.add_param(variable, format!("input ({input_type})")),
                _ => {}
            }
        }
    }

    fn read_widgets(&mut self, model: &Nlogox) {
        for w in model.typed_widgets() {
            match &w.data {
                WidgetData::Button {
                    source, forever, ..
                } => {
                    let kind = if *forever { "forever button" } else { "button" };
                    for name in self.procedures_in(source) {
                        self.add_entry(&name, kind);
                    }
                }
                WidgetData::Monitor { source, .. } => {
                    let name = w
                        .display
                        .clone()
                        .filter(|d| !d.is_empty())
                        .unwrap_or(source.clone());
                    let (uses, agents) = (self.names_in(source), self.agents_in(source));
                    self.metrics.push(Metric {
                        id: format!("metric:monitor:{}", source.trim().to_ascii_lowercase()),
                        name,
                        detail: "monitor".into(),
                        uses,
                        agents,
                    });
                }
                WidgetData::Plot {
                    setup,
                    update,
                    pens,
                    ..
                } => {
                    let mut code = format!("{setup}\n{update}\n");
                    for p in pens {
                        code.push_str(&format!("{}\n{}\n", p.setup, p.update));
                    }
                    let name = w.display.clone().unwrap_or_else(|| "plot".into());
                    let (uses, agents) = (self.names_in(&code), self.agents_in(&code));
                    self.metrics.push(Metric {
                        id: format!("metric:plot:{}", name.to_ascii_lowercase()),
                        name,
                        detail: format!("plot, {} pens", pens.len()),
                        uses,
                        agents,
                    });
                }
                _ => {}
            }
        }
    }

    fn read_experiments(&mut self, model: &Nlogox) {
        let mut by_text: BTreeMap<String, (String, Vec<String>)> = BTreeMap::new();
        let mut order: Vec<String> = Vec::new();
        for e in model.experiment_elements() {
            let exp = model.attribute_value(e, "name").unwrap_or_default();
            for part in e.elements() {
                match part.name.as_str() {
                    "setup" | "go" => {
                        let code = model.element_text(part).unwrap_or_default();
                        for name in self.procedures_in(&code) {
                            self.add_entry(&name, "experiment");
                        }
                    }
                    "metrics" => {
                        for m in part.elements().filter(|m| m.name == "metric") {
                            let text = model.element_text(m).unwrap_or_default();
                            let text = text.trim().to_owned();
                            if text.is_empty() {
                                continue;
                            }
                            let key = text.to_ascii_lowercase();
                            if !by_text.contains_key(&key) {
                                order.push(key.clone());
                            }
                            let entry = by_text.entry(key).or_insert((text, Vec::new()));
                            if !entry.1.contains(&exp) {
                                entry.1.push(exp.clone());
                            }
                        }
                    }
                    _ => {}
                }
            }
        }
        for key in order {
            let (text, exps) = &by_text[&key];
            let (uses, agents) = (self.names_in(text), self.agents_in(text));
            self.metrics.push(Metric {
                id: format!("metric:experiment:{key}"),
                name: text.clone(),
                detail: format!("BehaviorSpace metric: {}", exps.join(", ")),
                uses,
                agents,
            });
        }
    }

    fn add_param(&mut self, variable: &str, detail: String) {
        if variable.is_empty() {
            return;
        }
        let u = upper(variable);
        if !self.params.iter().any(|(p, _, _)| *p == u) {
            self.params.push((u, variable.to_owned(), detail));
        }
    }

    fn add_entry(&mut self, upper_name: &str, kind: &str) {
        if !self.entries.contains_key(upper_name) {
            self.entry_order.push(upper_name.to_owned());
        }
        let e = self.entries.entry(upper_name.to_owned()).or_default();
        if !e.split(", ").any(|k| k == kind) {
            if !e.is_empty() {
                e.push_str(", ");
            }
            e.push_str(kind);
        }
    }

    /// The model's names (upper case) used in a snippet of code, in order, without repeats.
    fn names_in(&self, code: &str) -> Vec<String> {
        let (tokens, _) = lex(code);
        let mut out: Vec<String> = Vec::new();
        for t in tokens.iter().filter(|t| t.kind == SyntaxKind::IDENT) {
            let w = upper(&code[t.span.clone()]);
            let known = self.proc_index.contains_key(&w)
                || self.globals.contains_key(&w)
                || self.params.iter().any(|(u, _, _)| *u == w)
                || self.var_owners.contains_key(&w);
            if known && !out.contains(&w) {
                out.push(w);
            }
        }
        out
    }

    /// The agent blocks a snippet of code names as agentsets (`count sheep`), in order.
    fn agents_in(&self, code: &str) -> Vec<String> {
        let (tokens, _) = lex(code);
        let mut out: Vec<String> = Vec::new();
        for t in tokens.iter().filter(|t| t.kind == SyntaxKind::IDENT) {
            if let Some(a) = self.agent_of_word(&code[t.span.clone()])
                && a != "agent:OBSERVER"
                && !out.contains(&a)
            {
                out.push(a);
            }
        }
        out
    }

    fn procedures_in(&self, code: &str) -> Vec<String> {
        self.names_in(code)
            .into_iter()
            .filter(|n| self.proc_index.contains_key(n))
            .collect()
    }

    /// The agents each procedure runs as: the one its "; household procedure" comment names,
    /// the observer for entry procedures, or else every context its callers run it in.
    fn infer_contexts(&mut self) {
        let mut fixed = vec![false; self.procs.len()];
        for (i, p) in self.procs.iter_mut().enumerate() {
            let own = p.declared.clone().or_else(|| {
                self.entries
                    .contains_key(&p.upper)
                    .then(|| "agent:OBSERVER".to_owned())
            });
            if let Some(c) = own {
                p.contexts.insert(c);
                fixed[i] = true;
            }
        }
        // Contexts only grow, so this ends.
        loop {
            let mut adds: Vec<(usize, BTreeSet<String>)> = Vec::new();
            for p in &self.procs {
                for f in &p.facts {
                    let Fact::Name(u) = f else { continue };
                    let Some(&q) = self.proc_index.get(&u.name) else {
                        continue;
                    };
                    if fixed[q] {
                        continue;
                    }
                    let from: BTreeSet<String> = match &u.context {
                        Some(c) => [c.clone()].into(),
                        None => p.contexts.clone(),
                    };
                    adds.push((q, from));
                }
            }
            let mut changed = false;
            for (q, from) in adds {
                for c in from {
                    changed |= self.procs[q].contexts.insert(c);
                }
            }
            if !changed {
                break;
            }
        }
    }

    /// The block a name stands for, in a context.
    fn resolve(&self, name: &str, context: &Option<String>) -> Vec<String> {
        if self.proc_index.contains_key(name) {
            return vec![format!("proc:{name}")];
        }
        if self.params.iter().any(|(u, _, _)| u == name) {
            return vec![format!("param:{name}")];
        }
        if self.globals.contains_key(name) {
            return vec![format!("var:OBSERVER:{name}")];
        }
        let Some(owners) = self.var_owners.get(name) else {
            return Vec::new();
        };
        let var = |owner: &str| format!("var:{}:{name}", owner.trim_start_matches("agent:"));
        if owners.len() == 1 {
            return vec![var(&owners[0])];
        }
        if let Some(c) = context.as_ref().filter(|c| *c != UNKNOWN) {
            if owners.contains(c) {
                return vec![var(c)];
            }
            // A breed's turtles also have the variables of `turtles-own`.
            let is_turtle_breed = self
                .agents
                .iter()
                .any(|a| a.id == *c && a.detail == "breed of turtles")
                || c == "agent:TURTLES";
            if is_turtle_breed && owners.iter().any(|o| o == "agent:TURTLES") {
                return vec![var("agent:TURTLES")];
            }
        }
        owners.iter().map(|o| var(o)).collect()
    }

    fn finish(self) -> Diagram {
        let mut blocks: Vec<Block> = Vec::new();
        self.agent_blocks(&mut blocks);
        self.code_blocks(&mut blocks);

        // Edges, merged by (from, to, kind, context).
        let mut edges = EdgeSet::default();
        let mut schedules = self.proc_edges(&mut edges);
        self.metric_edges(&mut edges);
        self.run_order(&mut schedules, &mut edges);
        let EdgeSet { edges, files } = edges;
        for (name, read, write) in files {
            let mut b = bound_block(format!("data:{name}"), BlockKind::Data, name.clone());
            b.detail = Some(
                match (read, write) {
                    (true, true) => "read and written",
                    (false, true) => "written",
                    _ => "read",
                }
                .into(),
            );
            blocks.push(b);
        }
        Diagram {
            blocks,
            edges,
            schedules,
            missing: Vec::new(),
            chart: None,
            ends: Vec::new(),
            setup: None,
        }
    }

    /// The agent blocks, each followed by its variables' blocks.
    fn agent_blocks(&self, blocks: &mut Vec<Block>) {
        // Agents that own nothing but are created, asked or named as a context still get a
        // block.
        let mut used_agents: BTreeSet<String> = BTreeSet::new();
        for p in &self.procs {
            used_agents.extend(p.agent_contexts());
            for f in &p.facts {
                match f {
                    Fact::Creates(Some(a)) | Fact::Dies(Some(a)) => {
                        used_agents.insert(a.clone());
                    }
                    Fact::Name(u) => {
                        if let Some(c) = &u.context {
                            used_agents.insert(c.clone());
                        }
                    }
                    _ => {}
                }
            }
        }
        used_agents.remove(UNKNOWN);
        let mut agents: Vec<&Agent> = self.agents.iter().collect();
        let extra: Vec<Agent> = used_agents
            .iter()
            .filter(|id| !self.agents.iter().any(|a| a.id == **id))
            .filter(|id| *id != "agent:OBSERVER")
            .map(|id| {
                let name = id.trim_start_matches("agent:").to_ascii_lowercase();
                Agent {
                    id: id.clone(),
                    name,
                    detail: match id.as_str() {
                        "agent:TURTLES" => "all turtles",
                        "agent:PATCHES" => "all patches",
                        "agent:LINKS" => "all links",
                        _ => "breed",
                    }
                    .into(),
                    location: None,
                    group: None,
                    vars: Vec::new(),
                }
            })
            .collect();
        agents.extend(extra.iter());
        // Patches and globals are always drawn, so a chart can give them variables before the
        // code has any.
        let fixed: Vec<Agent> = [
            ("agent:OBSERVER", "globals", "globals"),
            ("agent:PATCHES", "patches", "all patches"),
        ]
        .into_iter()
        .filter(|(id, ..)| !agents.iter().any(|a| a.id == *id))
        .map(|(id, name, detail)| Agent {
            id: id.into(),
            name: name.into(),
            detail: detail.into(),
            location: None,
            group: None,
            vars: Vec::new(),
        })
        .collect();
        agents.extend(fixed.iter());
        // Observer first, then the built-in kinds, then breeds in declaration order.
        let rank = |a: &Agent| match a.id.as_str() {
            "agent:OBSERVER" => 0,
            "agent:TURTLES" => 1,
            "agent:PATCHES" => 2,
            "agent:LINKS" => 3,
            _ => 4,
        };
        agents.sort_by_key(|a| rank(a));
        for a in agents {
            let mut b = bound_block(a.id.clone(), BlockKind::Agent, a.name.clone());
            b.detail = Some(a.detail.clone());
            b.location = a.location.clone();
            b.group = a.group.clone();
            b.height = AGENT_HEADER + ROW_HEIGHT * a.vars.len() as f64;
            blocks.push(b);
            for (v, loc) in &a.vars {
                let owner = a.id.trim_start_matches("agent:");
                let mut vb = bound_block(
                    format!("var:{owner}:{}", upper(v)),
                    BlockKind::Variable,
                    v.clone(),
                );
                vb.owner = Some(a.id.clone());
                vb.location = loc.clone();
                vb.group = a.group.clone();
                vb.height = ROW_HEIGHT;
                blocks.push(vb);
            }
        }
    }

    /// The blocks of the parameters, the procedures and the metrics.
    fn code_blocks(&self, blocks: &mut Vec<Block>) {
        for (u, name, detail) in &self.params {
            let mut b = bound_block(format!("param:{u}"), BlockKind::Parameter, name.clone());
            b.detail = Some(detail.clone());
            blocks.push(b);
        }
        for p in &self.procs {
            let kind = if p.reporter {
                BlockKind::Reporter
            } else {
                BlockKind::Process
            };
            let mut b = bound_block(format!("proc:{}", p.upper), kind, p.name.clone());
            b.owner = p.context();
            b.location = Some(p.location.clone());
            b.group = p.group.clone();
            b.entry = self.entries.get(&p.upper).cloned();
            blocks.push(b);
        }
        for m in &self.metrics {
            let mut b = bound_block(m.id.clone(), BlockKind::Metric, m.name.clone());
            b.detail = Some(m.detail.clone());
            blocks.push(b);
        }
    }

    /// The edges of what each procedure names, creates, removes, reads and writes, and the
    /// schedules of the entry procedures and of the procedures with steps.
    fn proc_edges(&self, edges: &mut EdgeSet) -> Vec<Schedule> {
        let mut schedules: Vec<Schedule> = Vec::new();
        for p in &self.procs {
            let from = format!("proc:{}", p.upper);
            let own = p.context();
            let mut steps: Vec<Step> = Vec::new();
            for f in &p.facts {
                match f {
                    Fact::Name(u) => {
                        let ctx = u.context.clone().or_else(|| own.clone());
                        // The context an edge shows is the one `ask` gives, when it differs
                        // from the procedure's own and the reading could name it.
                        let shown = u
                            .context
                            .clone()
                            .filter(|c| Some(c) != own.as_ref() && c != UNKNOWN);
                        let is_proc = self.proc_index.contains_key(&u.name);
                        // A schedule's steps are the commands it runs, not the reporters it
                        // uses for values.
                        let is_step = self
                            .proc_index
                            .get(&u.name)
                            .is_some_and(|&q| !self.procs[q].reporter);
                        for to in self.resolve(&u.name, &ctx) {
                            let kind = if is_proc {
                                EdgeKind::Calls
                            } else if u.write {
                                EdgeKind::Writes
                            } else {
                                EdgeKind::Reads
                            };
                            edges.add(&from, &to, kind, shown.clone(), u.conditional);
                            if is_step {
                                steps.push(Step {
                                    block: to,
                                    context: shown.clone(),
                                    conditional: u.conditional,
                                });
                            }
                        }
                    }
                    Fact::Creates(Some(a)) => edges.add(&from, a, EdgeKind::Creates, None, false),
                    // `hatch` makes agents like each one that runs it.
                    Fact::Creates(None) => {
                        let kinds = p.agent_contexts();
                        if kinds.is_empty() {
                            edges.add(&from, "agent:TURTLES", EdgeKind::Creates, None, false);
                        }
                        for a in kinds {
                            edges.add(&from, &a, EdgeKind::Creates, None, false);
                        }
                    }
                    Fact::Dies(Some(a)) => {
                        if a != UNKNOWN {
                            edges.add(&from, a, EdgeKind::Removes, None, false);
                        }
                    }
                    Fact::Dies(None) => {
                        for a in p.agent_contexts() {
                            edges.add(&from, &a, EdgeKind::Removes, None, false);
                        }
                    }
                    Fact::File { name, write } => {
                        let to = format!("data:{name}");
                        edges.file_note(name, *write);
                        let kind = if *write {
                            EdgeKind::Writes
                        } else {
                            EdgeKind::Reads
                        };
                        edges.add(&from, &to, kind, None, false);
                    }
                }
            }
            if self.entries.contains_key(&p.upper) || !steps.is_empty() {
                schedules.push(Schedule {
                    entry: from.clone(),
                    steps,
                });
            }
        }
        schedules
    }

    /// The edges of what each metric reads and calls.
    fn metric_edges(&self, edges: &mut EdgeSet) {
        for m in &self.metrics {
            for a in &m.agents {
                edges.add(&m.id, a, EdgeKind::Reads, None, false);
            }
            for u in &m.uses {
                for to in self.resolve(u, &Some("agent:OBSERVER".into())) {
                    let kind = if self.proc_index.contains_key(u) {
                        EdgeKind::Calls
                    } else {
                        EdgeKind::Reads
                    };
                    edges.add(&m.id, &to, kind, None, false);
                }
            }
        }
    }

    /// Orders the schedules and draws the run order of the entry procedures' steps.
    fn run_order(&self, schedules: &mut [Schedule], edges: &mut EdgeSet) {
        // Entry procedures first, in the order the buttons and experiments name them; then
        // the other procedures with steps, in code order (the sort is stable).
        schedules.sort_by_key(|s| {
            self.entry_order
                .iter()
                .position(|e| format!("proc:{e}") == s.entry)
                .unwrap_or(usize::MAX)
        });
        // Run order is drawn for the entry procedures only.
        for s in schedules.iter().filter(|s| {
            self.entries
                .contains_key(s.entry.trim_start_matches("proc:"))
        }) {
            for pair in s.steps.windows(2) {
                if pair[0].block != pair[1].block {
                    edges.add(
                        &pair[0].block,
                        &pair[1].block,
                        EdgeKind::RunsAfter,
                        None,
                        false,
                    );
                }
            }
        }
    }
}

/// The edges `Reader::finish` collects, merged by (from, to, kind, context), and the data
/// files the procedures read and write, each as (name, read, written).
#[derive(Default)]
struct EdgeSet {
    edges: Vec<Edge>,
    files: Vec<(String, bool, bool)>,
}

impl EdgeSet {
    fn add(&mut self, from: &str, to: &str, kind: EdgeKind, context: Option<String>, cond: bool) {
        if let Some(e) = self
            .edges
            .iter_mut()
            .find(|e| e.from == from && e.to == to && e.kind == kind && e.context == context)
        {
            e.count += 1;
            e.conditional &= cond;
        } else {
            self.edges.push(Edge {
                from: from.to_owned(),
                to: to.to_owned(),
                kind,
                count: 1,
                context,
                conditional: cond,
                planned: false,
                after: None,
                sign: None,
                slider: None,
                label: None,
                from_side: None,
                to_side: None,
            });
        }
    }

    fn file_note(&mut self, name: &str, write: bool) {
        if let Some(f) = self.files.iter_mut().find(|f| f.0 == name) {
            if write {
                f.2 = true;
            } else {
                f.1 = true;
            }
        } else {
            self.files.push((name.to_owned(), !write, write));
        }
    }
}

/// A block as the code gives it: bound, at the origin, of the standard size, with nothing
/// else set.
fn bound_block(id: String, kind: BlockKind, name: String) -> Block {
    Block {
        id,
        kind,
        name,
        owner: None,
        detail: None,
        group: None,
        location: None,
        entry: None,
        state: BlockState::Bound,
        x: 0.0,
        y: 0.0,
        width: BLOCK_WIDTH,
        height: BLOCK_HEIGHT,
        hidden: false,
        note: None,
        role: None,
        description: None,
        code: None,
        slider: false,
        conventions: Vec::new(),
        container: None,
        warning: None,
        behavior: None,
        style: None,
        parts: Vec::new(),
    }
}

/// The text of the comment on a procedure's `to` line, or on the line above it.
fn header_comment(text: &str, start: usize, name_end: usize) -> Option<String> {
    let line_end = text[name_end..]
        .find('\n')
        .map_or(text.len(), |i| name_end + i);
    if let Some(i) = text[name_end..line_end].find(';') {
        return Some(text[name_end + i..line_end].to_owned());
    }
    let line_start = text[..start].rfind('\n')?;
    let prev_start = text[..line_start].rfind('\n').map_or(0, |i| i + 1);
    let prev = text[prev_start..line_start].trim();
    prev.starts_with(';').then(|| prev.to_owned())
}

/// The byte range and name of each code section, for code with section markers.
fn section_ranges(text: &str) -> Vec<(Range<usize>, String)> {
    if !split::is_split(text) {
        return Vec::new();
    }
    let mut out = Vec::new();
    let mut at = 0;
    for s in split::sections(text) {
        let len = s.marker.as_ref().map_or(0, |m| m.len()) + s.text.len();
        out.push((at..at + len, s.name));
        at += len;
    }
    out
}

// ---- ODD ------------------------------------------------------------------------------------

/// The "process overview and scheduling" part of ODD (Grimm et al. 2020), from the schedules
/// of the procedures that buttons and experiments run: each one's steps in code order, with
/// the agents that run them and whether they run only when a condition holds. Markdown.
pub fn odd_schedule(d: &Diagram) -> Option<String> {
    let name = |id: &str| -> String {
        d.blocks
            .iter()
            .find(|b| b.id == id)
            .map(|b| b.name.clone())
            .unwrap_or_else(|| id.trim_start_matches("proc:").to_ascii_lowercase())
    };
    let mut out = String::new();
    for s in &d.schedules {
        let Some(entry) = d
            .blocks
            .iter()
            .find(|b| b.id == s.entry)
            .and_then(|b| b.entry.as_ref())
        else {
            continue;
        };
        let head = if entry.contains("forever") {
            format!(
                "Each run of `{}` (a forever button repeats it), in order:",
                name(&s.entry)
            )
        } else {
            format!("`{}` runs, in order:", name(&s.entry))
        };
        if !out.is_empty() {
            out.push('\n');
        }
        out.push_str(&head);
        out.push('\n');
        if s.steps.is_empty() {
            out.push_str("(no procedures of the model; only primitives)\n");
        }
        for (i, st) in s.steps.iter().enumerate() {
            let mut line = format!("{}. `{}`", i + 1, name(&st.block));
            if let Some(c) = &st.context {
                line.push_str(&format!(", by each of the {}", name(c)));
            }
            if st.conditional {
                line.push_str(", only when a condition holds");
            }
            out.push_str(&line);
            out.push('\n');
        }
    }
    (!out.is_empty()).then_some(out)
}

/// Adds to a model what [`generate`] makes from `additions`: the code, and a widget for each
/// new parameter, placed under the lowest widget. Returns one line per addition.
pub fn add_to_model(model: &mut Nlogox, additions: &[Addition]) -> Result<Vec<String>, String> {
    let code = model.code().map_err(|e| e.to_string())?;
    let d = diagram(model, &[], None);
    add_with(model, &code, &d, additions)
}

/// [`add_to_model`] with a diagram the caller has (with its included files and plan).
pub fn add_with(
    model: &mut Nlogox,
    code: &str,
    d: &Diagram,
    additions: &[Addition],
) -> Result<Vec<String>, String> {
    let g = generate(code, d, additions)?;
    model.set_code(&g.code).map_err(|e| e.to_string())?;
    let widgets = model.typed_widgets();
    let x = widgets.iter().map(|w| w.x).min().unwrap_or(10).max(0);
    let mut y = widgets.iter().map(|w| w.y + w.height).max().unwrap_or(0) + 10;
    for w in &g.widgets {
        let xml = logos_nlogox::widgets::new_widget_xml(&w.kind, x, y, &w.name)
            .ok_or_else(|| format!("{} isn't a widget Logos can add.", w.kind))?;
        model.add_widget(&xml).map_err(|e| e.to_string())?;
        y += if w.kind == "switch" { 50 } else { 70 };
    }
    Ok(g.summary)
}

// ---- layout ---------------------------------------------------------------------------------

/// Places every block, in columns from left to right: inputs (parameters, files the model
/// reads), processes by how deep in the call tree from the entry procedures they are, state
/// (agent types with their variables), and outputs (metrics, files the model only writes).
pub fn layout(d: &mut Diagram) {
    let ids: HashMap<String, usize> = d
        .blocks
        .iter()
        .enumerate()
        .map(|(i, b)| (b.id.clone(), i))
        .collect();
    let procs: Vec<usize> = (0..d.blocks.len())
        .filter(|&i| matches!(d.blocks[i].kind, BlockKind::Process | BlockKind::Reporter))
        .collect();
    let mut callees: HashMap<String, Vec<String>> = HashMap::new();
    for e in d.edges.iter().filter(|e| e.kind == EdgeKind::Calls) {
        if e.from.starts_with("proc:") {
            let v = callees.entry(e.from.clone()).or_default();
            if !v.contains(&e.to) {
                v.push(e.to.clone());
            }
        }
    }
    // Depth: the longest call path from a root, without following a call back up the tree.
    fn visit(
        id: &str,
        level: usize,
        path: &mut Vec<String>,
        callees: &HashMap<String, Vec<String>>,
        skip: &HashMap<String, usize>,
        depth: &mut HashMap<String, usize>,
        order: &mut Vec<String>,
    ) {
        if path.iter().any(|p| p == id) || skip.contains_key(id) {
            return;
        }
        match depth.get(id) {
            Some(&d) if d >= level => return,
            _ => {}
        }
        if !depth.contains_key(id) {
            order.push(id.to_owned());
        }
        depth.insert(id.to_owned(), level);
        path.push(id.to_owned());
        if let Some(cs) = callees.get(id) {
            for c in cs {
                visit(c, level + 1, path, callees, skip, depth, order);
            }
        }
        path.pop();
    }
    let trees = |roots: &[String], skip: &HashMap<String, usize>| {
        let mut depth: HashMap<String, usize> = HashMap::new();
        let mut order: Vec<String> = Vec::new();
        for r in roots {
            if !depth.contains_key(r) {
                visit(
                    r,
                    0,
                    &mut Vec::new(),
                    &callees,
                    skip,
                    &mut depth,
                    &mut order,
                );
            }
        }
        (depth, order)
    };
    // What the buttons and experiments run: the schedules' entries first.
    let entry_roots: Vec<String> = d
        .schedules
        .iter()
        .filter(|s| {
            ids.get(&s.entry)
                .is_some_and(|&i| d.blocks[i].entry.is_some())
        })
        .map(|s| s.entry.clone())
        .chain(
            procs
                .iter()
                .filter(|&&i| d.blocks[i].entry.is_some())
                .map(|&i| d.blocks[i].id.clone()),
        )
        .collect();
    let (main_depth, main_order) = trees(&entry_roots, &HashMap::new());
    // The rest: mostly reporters that only monitors and metrics use. They read the state and
    // feed the outputs, so they go between those two; procedures nothing calls lead.
    let called: BTreeSet<&String> = callees.values().flatten().collect();
    let mut rest_roots: Vec<String> = procs
        .iter()
        .map(|&i| d.blocks[i].id.clone())
        .filter(|id| !called.contains(id))
        .collect();
    rest_roots.extend(procs.iter().map(|&i| d.blocks[i].id.clone()));
    let (rest_depth, rest_order) = trees(&rest_roots, &main_depth);
    let columns_of = |depth: &HashMap<String, usize>, order: &[String]| -> Vec<Vec<usize>> {
        let mut cols: Vec<Vec<usize>> =
            vec![Vec::new(); depth.values().copied().max().map_or(0, |m| m + 1)];
        for id in order {
            if let Some(&i) = ids.get(id) {
                cols[depth[id]].push(i);
            }
        }
        cols
    };
    let mut main_cols = columns_of(&main_depth, &main_order);
    let mut rest_cols = columns_of(&rest_depth, &rest_order);
    // A model without buttons or experiments has no entries: its procedures are the main ones.
    if main_cols.is_empty() {
        std::mem::swap(&mut main_cols, &mut rest_cols);
    }

    let read_files: BTreeSet<String> = d
        .edges
        .iter()
        .filter(|e| e.kind == EdgeKind::Reads && e.to.starts_with("data:"))
        .map(|e| e.to.clone())
        .collect();
    let of_kind = |pred: &dyn Fn(&Block) -> bool| -> Vec<usize> {
        (0..d.blocks.len())
            .filter(|&i| pred(&d.blocks[i]))
            .collect()
    };
    let inputs = of_kind(&|b| {
        b.kind == BlockKind::Parameter || (b.kind == BlockKind::Data && read_files.contains(&b.id))
    });
    let state = of_kind(&|b| b.kind == BlockKind::Agent);
    let decisions = of_kind(&|b| b.kind == BlockKind::Decision);
    let analyses = of_kind(&|b| b.kind == BlockKind::Analysis);
    let outputs = of_kind(&|b| {
        b.kind == BlockKind::Metric || (b.kind == BlockKind::Data && !read_files.contains(&b.id))
    });
    let height = |col: &[usize]| -> f64 {
        col.iter()
            .map(|&i| d.blocks[i].height + ROW_GAP)
            .sum::<f64>()
    };
    // Inputs, state and outputs wrap into more columns at the height of the tallest process
    // column, so one long list (42 globals) doesn't make the diagram tall and thin.
    let limit = main_cols
        .iter()
        .chain(rest_cols.iter())
        .map(|c| height(c))
        .fold(MIN_COLUMN_HEIGHT, f64::max);
    let wrap = |list: &[usize]| -> Vec<Vec<usize>> {
        let mut cols: Vec<Vec<usize>> = Vec::new();
        let mut h = 0.0;
        for &i in list {
            let bh = d.blocks[i].height + ROW_GAP;
            match cols.last_mut() {
                Some(c) if h + bh <= limit || c.is_empty() => {
                    c.push(i);
                    h += bh;
                }
                _ => {
                    cols.push(vec![i]);
                    h = bh;
                }
            }
        }
        cols
    };
    let mut columns: Vec<Vec<usize>> = Vec::new();
    columns.extend(wrap(&inputs));
    // Processes, in visiting order so a tree reads top to bottom.
    columns.extend(main_cols.into_iter().filter(|c| !c.is_empty()));
    // Decision rules sit next to the agents they are for; analyses read the outputs.
    columns.extend(wrap(&decisions));
    columns.extend(wrap(&state));
    columns.extend(rest_cols.into_iter().filter(|c| !c.is_empty()));
    columns.extend(wrap(&outputs));
    columns.extend(wrap(&analyses));
    for (c, col) in columns.iter().enumerate() {
        let x = c as f64 * (BLOCK_WIDTH + COLUMN_GAP);
        let mut y = 0.0;
        for &i in col {
            d.blocks[i].x = x;
            d.blocks[i].y = y;
            y += d.blocks[i].height + ROW_GAP;
        }
    }
    // Variables as rows inside their agent.
    let mut owner_pos: HashMap<String, (f64, f64, usize)> = state
        .iter()
        .map(|&i| (d.blocks[i].id.clone(), (d.blocks[i].x, d.blocks[i].y, 0)))
        .collect();
    for b in d.blocks.iter_mut() {
        if b.kind == BlockKind::Variable
            && let Some(o) = &b.owner
            && let Some((x, y, n)) = owner_pos.get_mut(o)
        {
            b.x = *x;
            b.y = *y + AGENT_HEADER + ROW_HEIGHT * *n as f64;
            *n += 1;
        }
    }
}

/// Applies the diagram file: saved positions (a moved agent takes its variables along),
/// hidden blocks, notes, planned blocks and edges, and the list of saved blocks that are gone.
pub fn apply_saved(d: &mut Diagram, f: &FlowFile) {
    let mut moved: HashMap<String, (f64, f64)> = HashMap::new();
    // Where a block was planned is where it stays once its code is written, unless it was moved.
    let planned_at: HashMap<&str, (f64, f64)> = f
        .planned
        .iter()
        .map(|p| (p.id.as_str(), (p.x, p.y)))
        .collect();
    for b in d.blocks.iter_mut() {
        let place = f
            .blocks
            .get(&b.id)
            .and_then(|s| s.x.zip(s.y))
            .or_else(|| planned_at.get(b.id.as_str()).copied());
        if b.kind != BlockKind::Variable
            && let Some((x, y)) = place
        {
            moved.insert(b.id.clone(), (x - b.x, y - b.y));
            b.x = x;
            b.y = y;
        }
        let Some(s) = f.blocks.get(&b.id) else {
            continue;
        };
        b.hidden = s.hidden;
        b.note = s.note.clone();
    }
    for b in d.blocks.iter_mut() {
        if b.kind == BlockKind::Variable
            && let Some(o) = &b.owner
            && let Some((dx, dy)) = moved.get(o)
        {
            b.x += dx;
            b.y += dy;
        }
    }
    // With a concept chart, the blocks read from the code that the user hasn't placed go to the
    // right of the chart, so the two don't overlap.
    let chart_right = f
        .planned
        .iter()
        .filter(|p| concept::is_concept(&p.id))
        .map(|p| f.blocks.get(&p.id).and_then(|s| s.x).unwrap_or(p.x) + BLOCK_WIDTH)
        .fold(f64::NEG_INFINITY, f64::max);
    let laid_out = |b: &Block| {
        let id = if b.kind == BlockKind::Variable {
            b.owner.as_deref().unwrap_or(&b.id)
        } else {
            &b.id
        };
        !moved.contains_key(id)
    };
    let code_left = d
        .blocks
        .iter()
        .filter(|b| laid_out(b))
        .map(|b| b.x)
        .fold(f64::INFINITY, f64::min);
    if chart_right.is_finite() && code_left.is_finite() {
        let dx = (chart_right + 2.0 * COLUMN_GAP - code_left).max(0.0);
        for b in d.blocks.iter_mut() {
            if laid_out(b) {
                b.x += dx;
            }
        }
    }
    let present: BTreeSet<String> = d.blocks.iter().map(|b| b.id.clone()).collect();
    let location_of: HashMap<String, DefinedAt> = d
        .blocks
        .iter()
        .filter_map(|b| Some((b.id.clone(), b.location.clone()?)))
        .collect();
    let chart = f.chart.clone().unwrap_or_default();
    for p in &f.planned {
        if present.contains(&p.id) {
            continue;
        }
        // A concept block whose code is in the model is bound to it.
        let code = p
            .code
            .clone()
            .filter(|c| concept::is_concept(&p.id) && present.contains(c));
        // A note with a style is the size of its text.
        let styled = p
            .style
            .as_ref()
            .filter(|_| p.kind == BlockKind::Note && concept::is_concept(&p.id))
            .map(|s| s.size(&p.name));
        let parts: Vec<String> = f
            .parts
            .get(&p.id)
            .map(|ps| {
                ps.iter()
                    .filter(|c| present.contains(*c))
                    .cloned()
                    .collect()
            })
            .unwrap_or_default();
        let first = code.as_ref().or(parts.first());
        d.blocks.push(Block {
            id: p.id.clone(),
            kind: p.kind,
            name: p.name.clone(),
            owner: p.owner.clone(),
            detail: p.detail.clone(),
            group: None,
            location: first.and_then(|c| location_of.get(c).cloned()),
            entry: None,
            state: if first.is_some() {
                BlockState::Bound
            } else {
                BlockState::Planned
            },
            // A planned block that was dragged has its new place in `blocks`.
            x: f.blocks.get(&p.id).and_then(|s| s.x).unwrap_or(p.x),
            y: f.blocks.get(&p.id).and_then(|s| s.y).unwrap_or(p.y),
            width: styled.map_or(BLOCK_WIDTH, |s| s.0),
            height: match ConceptKind::of(p.kind, p.role) {
                _ if styled.is_some() => styled.map_or(BLOCK_HEIGHT, |s| s.1),
                Some(k) if concept::is_concept(&p.id) => chart.shape(k).height(),
                _ if p.kind == BlockKind::Agent => AGENT_HEADER,
                _ => BLOCK_HEIGHT,
            },
            hidden: false,
            note: p.note.clone(),
            role: p.role,
            description: p.description.clone(),
            code,
            slider: p.slider,
            conventions: p.conventions.clone(),
            container: None,
            warning: None,
            behavior: None,
            style: p.style.clone(),
            parts,
        });
    }
    // Planned variables are rows of their agent block, after its other rows.
    let planned_vars: Vec<(usize, String)> = d
        .blocks
        .iter()
        .enumerate()
        .filter(|(_, b)| b.state == BlockState::Planned && b.kind == BlockKind::Variable)
        .filter_map(|(i, b)| Some((i, b.owner.clone()?)))
        .collect();
    for (i, owner) in planned_vars {
        if let Some(o) = d.blocks.iter().position(|b| b.id == owner) {
            let (x, y, h) = (d.blocks[o].x, d.blocks[o].y, d.blocks[o].height);
            d.blocks[o].height = h + ROW_HEIGHT;
            let v = &mut d.blocks[i];
            v.x = x;
            v.y = y + h;
            v.height = ROW_HEIGHT;
        }
    }
    let all: BTreeSet<String> = d.blocks.iter().map(|b| b.id.clone()).collect();
    for e in &f.planned_edges {
        let exists = d
            .edges
            .iter()
            .any(|x| x.from == e.from && x.to == e.to && x.kind == e.kind);
        if !exists && all.contains(&e.from) && all.contains(&e.to) {
            d.edges.push(Edge {
                from: e.from.clone(),
                to: e.to.clone(),
                kind: e.kind,
                count: 0,
                context: None,
                conditional: false,
                planned: true,
                after: e.after,
                sign: e.sign,
                slider: e.slider,
                label: e.label.clone(),
                from_side: e.from_side,
                to_side: e.to_side,
            });
        }
    }
    d.missing = f
        .blocks
        .keys()
        .filter(|k| !all.contains(*k))
        .cloned()
        .collect();
    d.chart = f.chart.clone();
}

#[cfg(test)]
mod tests;

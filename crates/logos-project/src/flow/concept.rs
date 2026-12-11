//! Concept charts: a flowchart of a system drawn before any code
//! exists. Its blocks are natural and social processes, states (quantities such as a fish
//! stock or a price, each owned by an agent type, the patches or the world), yes/no
//! decisions, agent types and notes; its edges give the order of the processes within one
//! time step (`leadsTo`), the branches of a decision (`yes`, `no`), and which states and
//! processes act on which (`influences`, with an optional sign).
//!
//! Concept blocks are planned blocks in the diagram file with ids `concept:<n>`, so they never
//! bind to a name in the code by accident: their names are free text ("Fish stock"). The code builder
//! derives code from them. The chart's own settings (time unit, direction, a shape and color
//! for each kind of block) are kept in the diagram file too; users set their defaults for new
//! charts in the app's settings.

use std::collections::{BTreeMap, BTreeSet, HashMap};

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

use super::text::NoteStyle;
use super::{BlockKind, EdgeKind, FlowFile, PlannedBlock, PlannedEdge};

/// The prefix of a concept block's id.
pub const PREFIX: &str = "concept:";

/// Whether an id is a concept block's.
pub fn is_concept(id: &str) -> bool {
    id.starts_with(PREFIX)
}

/// What a process in a concept chart stands for.
#[derive(
    Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, JsonSchema,
)]
#[serde(rename_all = "camelCase")]
pub enum Role {
    /// Weather, growth, erosion: what happens without anyone deciding it.
    Natural,
    /// Planting, trading, policy: what people or institutions do.
    Social,
}

/// The direction of an influence: more of the source means more (`+`) or less (`-`) of the
/// target.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, JsonSchema)]
pub enum Sign {
    #[serde(rename = "+")]
    Plus,
    #[serde(rename = "-")]
    Minus,
}

/// A side of a block, where a line of the concept chart joins it.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "lowercase")]
pub enum Side {
    Top,
    Right,
    Bottom,
    Left,
}

/// A modeling convention the chart says a block follows. Build code adds no
/// convention on its own; it writes the code for the ones the chart states.
#[derive(
    Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, JsonSchema,
)]
#[serde(rename_all = "camelCase")]
pub enum Convention {
    /// A process that varies at random ("Weather: calm and stormy years"): a state it changes
    /// takes a random value in its range each time step, or changes by a random amount
    /// instead of a fixed rate.
    Random,
}

impl Convention {
    /// Whether a block of this kind can follow the convention.
    pub fn fits(self, kind: ConceptKind) -> bool {
        match self {
            Convention::Random => matches!(kind, ConceptKind::Natural | ConceptKind::Social),
        }
    }
}

/// Whether a block of this kind can be marked as a slider: a state's starting value, or how
/// many agents of a type there are at the start.
pub fn can_be_slider(kind: ConceptKind) -> bool {
    matches!(kind, ConceptKind::State | ConceptKind::Agent)
}

/// The meaning of a concept block, which picks its shape and color.
#[derive(
    Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, JsonSchema,
)]
#[serde(rename_all = "camelCase")]
pub enum ConceptKind {
    Natural,
    Social,
    State,
    Decision,
    Agent,
    Note,
}

impl ConceptKind {
    pub const ALL: [ConceptKind; 6] = [
        ConceptKind::Natural,
        ConceptKind::Social,
        ConceptKind::State,
        ConceptKind::Decision,
        ConceptKind::Agent,
        ConceptKind::Note,
    ];

    /// The concept kind of a block kind and role; `None` for kinds a concept chart doesn't
    /// draw.
    pub fn of(kind: BlockKind, role: Option<Role>) -> Option<ConceptKind> {
        Some(match kind {
            BlockKind::Process => match role {
                Some(Role::Natural) => ConceptKind::Natural,
                _ => ConceptKind::Social,
            },
            BlockKind::State => ConceptKind::State,
            BlockKind::Decision => ConceptKind::Decision,
            BlockKind::Agent => ConceptKind::Agent,
            BlockKind::Note => ConceptKind::Note,
            _ => return None,
        })
    }

    /// The block kind and role a concept kind is stored as.
    pub fn block_kind(self) -> (BlockKind, Option<Role>) {
        match self {
            ConceptKind::Natural => (BlockKind::Process, Some(Role::Natural)),
            ConceptKind::Social => (BlockKind::Process, Some(Role::Social)),
            ConceptKind::State => (BlockKind::State, None),
            ConceptKind::Decision => (BlockKind::Decision, None),
            ConceptKind::Agent => (BlockKind::Agent, None),
            ConceptKind::Note => (BlockKind::Note, None),
        }
    }
}

/// The outline of a concept block.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub enum Shape {
    Rectangle,
    /// A rectangle with rounded corners.
    Rounded,
    Ellipse,
    Diamond,
    Hexagon,
    Parallelogram,
    /// A box with a title bar, as agent types are drawn in a diagram read from code.
    Titled,
    /// A sheet with a folded corner.
    Note,
}

impl Shape {
    /// The suggested shape for each kind.
    pub fn default_for(kind: ConceptKind) -> Shape {
        match kind {
            ConceptKind::Natural => Shape::Ellipse,
            ConceptKind::Social => Shape::Rectangle,
            ConceptKind::State => Shape::Rounded,
            ConceptKind::Decision => Shape::Diamond,
            ConceptKind::Agent => Shape::Titled,
            ConceptKind::Note => Shape::Note,
        }
    }

    /// The height of a block of this shape; every concept block is [`super::BLOCK_WIDTH`]
    /// wide.
    pub fn height(self) -> f64 {
        match self {
            Shape::Diamond => DIAMOND_HEIGHT,
            _ => CONCEPT_HEIGHT,
        }
    }
}

/// Height of a concept block, with room for two lines of name and one of kind.
pub const CONCEPT_HEIGHT: f64 = 56.0;
/// Height of a diamond, which has less room inside for the same text.
pub const DIAMOND_HEIGHT: f64 = 84.0;

/// Which way the sequence of a time step runs.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub enum Direction {
    /// Top to bottom; a decision's branches side by side.
    #[default]
    Down,
    /// Left to right; a decision's branches one above the other.
    Right,
}

/// The settings of one concept chart, kept in its diagram file.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct ChartSettings {
    /// What one step of the sequence stands for: "year", "day", "season".
    #[serde(default = "default_time_unit")]
    pub time_unit: String,
    #[serde(default)]
    pub direction: Direction,
    /// A shape for each kind; a kind left out has its default.
    #[serde(default)]
    pub shapes: BTreeMap<ConceptKind, Shape>,
    /// A CSS color for each kind (`#2e7d32`); a kind left out has the theme's color.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub colors: BTreeMap<ConceptKind, String>,
    /// Whether an influence's rate and a decision's threshold are sliders when their edge
    /// doesn't say; otherwise they are values set in `setup`.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub rate_sliders: bool,
}

fn default_time_unit() -> String {
    "year".to_owned()
}

impl Default for ChartSettings {
    fn default() -> ChartSettings {
        ChartSettings {
            time_unit: default_time_unit(),
            direction: Direction::Down,
            shapes: ConceptKind::ALL
                .iter()
                .map(|&k| (k, Shape::default_for(k)))
                .collect(),
            colors: BTreeMap::new(),
            rate_sliders: false,
        }
    }
}

impl ChartSettings {
    pub fn shape(&self, kind: ConceptKind) -> Shape {
        self.shapes
            .get(&kind)
            .copied()
            .unwrap_or_else(|| Shape::default_for(kind))
    }
}

/// One change to a concept chart. The app sends these as the user draws; each is checked
/// against the file, and a batch that fails changes nothing.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(tag = "op", rename_all = "camelCase")]
pub enum ConceptEdit {
    /// Adds a block. Its id is `concept:<n>` and not yet used ([`next_id`]).
    Add { block: PlannedBlock },
    /// Changes a block; fields left out stay as they are. An empty owner, description or
    /// detail removes it.
    Change {
        id: String,
        #[serde(default)]
        name: Option<String>,
        #[serde(default)]
        kind: Option<ConceptKind>,
        #[serde(default)]
        owner: Option<String>,
        #[serde(default)]
        description: Option<String>,
        /// For an agent type: the name of one of them (`fisher`), which Build code uses for
        /// the breed's singular.
        #[serde(default)]
        detail: Option<String>,
        /// For a state or an agent type: whether its starting value (or count) is a slider.
        #[serde(default)]
        slider: Option<bool>,
        /// For a process: the conventions it follows ([`Convention`]), all of them.
        #[serde(default)]
        conventions: Option<Vec<Convention>>,
        /// The block of the code it stands for (`proc:WEATHER`, `var:PATCHES:SOIL`), as Link
        /// to the code finds it; empty unlinks it. No code changes.
        #[serde(default)]
        code: Option<String>,
        /// For a note: its whole style ([`NoteStyle`]: boxed or plain text, size, font, bold,
        /// italic, underline, color, alignment, vertical, width), replacing the one it had;
        /// `{}` draws it as a note with no style set.
        #[serde(default)]
        style: Option<NoteStyle>,
    },
    /// Removes blocks, with their edges and saved places.
    Remove { ids: Vec<String> },
    /// Sets the blocks of the code a concept block stands for when it stands for several (steps
    /// merged into one concept), in order; empty leaves it standing for its `code` alone.
    Parts { id: String, parts: Vec<String> },
    /// Joins two blocks. Without a kind, the kinds of the blocks pick it ([`edge_kind`]).
    /// From or to an agent type, it makes the agent type the other block's owner instead.
    /// Two blocks have at most one edge from the first to the second; a new one replaces it.
    /// An outcome's `label` is the answer it stands for; left out, it is "outcome <n>".
    Connect {
        from: String,
        to: String,
        #[serde(default)]
        kind: Option<EdgeKind>,
        #[serde(default)]
        sign: Option<Sign>,
        #[serde(default)]
        label: Option<String>,
    },
    /// Changes an edge's kind or sign; `clearSign: true` removes the sign. For an influence,
    /// `slider` says whether its rate (or a decision's threshold) is a slider, and
    /// `clearSlider: true` leaves that to the chart's default ([`ChartSettings::rate_sliders`]).
    /// For an outcome, `label` renames the answer it stands for.
    ChangeEdge {
        from: String,
        to: String,
        #[serde(default)]
        kind: Option<EdgeKind>,
        #[serde(default)]
        sign: Option<Sign>,
        #[serde(default, rename = "clearSign")]
        clear_sign: bool,
        #[serde(default)]
        slider: Option<bool>,
        #[serde(default, rename = "clearSlider")]
        clear_slider: bool,
        #[serde(default)]
        label: Option<String>,
    },
    /// Removes the edge from one block to another.
    Disconnect { from: String, to: String },
    /// Joins the edge from one block to another at the sides given: `fromSide` of the block it
    /// leaves, `toSide` of the block it comes into. A side left out is left to the layout.
    Attach {
        from: String,
        to: String,
        #[serde(default, rename = "fromSide")]
        from_side: Option<Side>,
        #[serde(default, rename = "toSide")]
        to_side: Option<Side>,
    },
    /// Gives a decision an outcome (an answer of a choice with more than two, such as
    /// "expand") that leads to `to`, replacing an edge from the decision to `to`. A decision
    /// answered yes or no until now gets outcomes "yes" and "no" in their place.
    AddOutcome {
        from: String,
        to: String,
        label: String,
    },
    /// Renames a decision's outcome.
    RelabelOutcome {
        from: String,
        label: String,
        #[serde(rename = "newLabel")]
        new_label: String,
    },
    /// Removes a decision's outcome, with its edge.
    RemoveOutcome { from: String, label: String },
    /// Sets the chart's settings.
    Chart { settings: ChartSettings },
    /// Places every block other than notes again ([`layout`]).
    Layout,
}

/// Whether an edge kind belongs to concept charts.
pub fn is_concept_edge(kind: EdgeKind) -> bool {
    matches!(
        kind,
        EdgeKind::LeadsTo | EdgeKind::Yes | EdgeKind::No | EdgeKind::Outcome | EdgeKind::Influences
    )
}

/// Whether an edge kind is a decision's branch: yes, no or an outcome.
pub fn is_branch(kind: EdgeKind) -> bool {
    matches!(kind, EdgeKind::Yes | EdgeKind::No | EdgeKind::Outcome)
}

/// Whether an edge kind is a step of the sequence: leads to, or a decision's branch.
pub fn is_sequence(kind: EdgeKind) -> bool {
    kind == EdgeKind::LeadsTo || is_branch(kind)
}

/// A decision's outcomes, in the order the chart has them: the answer each stands for and the
/// block it leads to. Empty for a decision answered yes or no.
pub fn outcomes<'a>(f: &'a FlowFile, decision: &str) -> Vec<(&'a str, &'a str)> {
    f.planned_edges
        .iter()
        .filter(|e| e.from == decision && e.kind == EdgeKind::Outcome)
        .map(|e| (e.label.as_deref().unwrap_or(""), e.to.as_str()))
        .collect()
}

/// An outcome's label, checked: it is a NetLogo string in the code Build writes.
fn outcome_label(label: &str) -> Result<String, String> {
    let l = label.trim();
    if l.is_empty() {
        return Err("an outcome needs a label, the answer it stands for (\"expand\")".into());
    }
    if l.contains(['"', '\\', '\n', '\r']) {
        return Err(format!(
            "an outcome's label can't have quotes, backslashes or line breaks: {l:?}"
        ));
    }
    Ok(l.to_owned())
}

/// The patches and globals blocks, which every diagram draws and a concept block can belong
/// to without the chart having them as blocks of its own.
pub fn is_fixed_owner(id: &str) -> bool {
    id == "agent:PATCHES" || id == "agent:OBSERVER"
}

/// Whether a block can own a chart's blocks: an agent type of the chart, or any agent block of
/// the diagram (`agent:<NAME>`: patches, globals, a breed in the code or one planned with Add),
/// so chart edits use what the model has instead of adding it again.
pub fn is_owner(f: &FlowFile, id: &str) -> bool {
    id.starts_with("agent:")
        || f.planned
            .iter()
            .any(|p| p.id == id && is_concept(id) && p.kind == BlockKind::Agent)
}

/// The patches or globals block an agent type's name stands for ("patches", "the world",
/// "globals", "observer"), which NetLogo has already: such an agent type is not a breed.
pub fn fixed_owner_named(name: &str) -> Option<&'static str> {
    use logos_syntax::stand_in::{StandIn, stand_in};
    match stand_in(name)? {
        StandIn::Patches => Some("agent:PATCHES"),
        StandIn::Observer => Some("agent:OBSERVER"),
    }
}

/// Refuses an agent type named for the patches or the observer, which every chart has already.
fn not_fixed_owner(name: &str) -> Result<(), String> {
    match fixed_owner_named(name) {
        Some("agent:PATCHES") => Err(
            "the patches are on every chart already: give states, processes and decisions to the patches block (agent:PATCHES) instead of adding an agent type".into(),
        ),
        Some(_) => Err(
            "globals are on every chart already: give states, processes and decisions to the globals block (agent:OBSERVER) instead of adding an agent type".into(),
        ),
        None => Ok(()),
    }
}

/// The style a block keeps: only a note has one, checked, and an empty style is none.
fn note_style(p: &PlannedBlock, s: Option<&NoteStyle>) -> Result<Option<NoteStyle>, String> {
    let Some(s) = s else { return Ok(None) };
    if concept_kind(p) != Some(ConceptKind::Note) {
        return Err("only a note has a text style".into());
    }
    s.check()?;
    if !s.runs_fit(&p.name) {
        return Err("the runs of a note's style, joined, are its text".into());
    }
    Ok((*s != NoteStyle::default()).then(|| s.clone()))
}

/// The first unused concept id in a file.
pub fn next_id(f: &FlowFile) -> String {
    let n = f
        .planned
        .iter()
        .filter_map(|p| p.id.strip_prefix(PREFIX)?.parse::<u64>().ok())
        .max()
        .map_or(1, |n| n + 1);
    format!("{PREFIX}{n}")
}

fn concept_kind(p: &PlannedBlock) -> Option<ConceptKind> {
    ConceptKind::of(p.kind, p.role)
}

/// The kind of edge a drag from one concept block to another makes: from a decision, its yes
/// branch and then its no branch (another outcome when its answers are outcomes, or when it has both); from a
/// state, or from a process to a state, an influence; otherwise the next step in the sequence.
pub fn edge_kind(f: &FlowFile, from: &str, to: &str) -> Result<EdgeKind, String> {
    let find = |id: &str| {
        f.planned
            .iter()
            .find(|p| p.id == id)
            .and_then(concept_kind)
            .ok_or_else(|| {
                if id.starts_with("proc:") {
                    // A procedure of the code is not a chart block: the message says how to run a step from it.
                    format!(
                        "{id} is a procedure of the code, not a block of the concept chart: to run a step from it, use flow.add with {{\"add\": \"call\", \"from\": \"{id}\", \"to\": \"proc:<the step>\"}} (and \"when\" for a decision's branch)"
                    )
                } else {
                    format!("{id} is not a block of the concept chart")
                }
            })
    };
    let (a, b) = (find(from)?, find(to)?);
    if from == to {
        return Err("a block can't be joined to itself".into());
    }
    if a == ConceptKind::Note || b == ConceptKind::Note {
        return Err("notes aren't joined to other blocks".into());
    }
    Ok(match (a, b) {
        (ConceptKind::Decision, _) => {
            let has = |k: EdgeKind| {
                f.planned_edges
                    .iter()
                    .any(|e| e.from == from && e.kind == k && e.to != to)
            };
            if has(EdgeKind::Outcome) {
                EdgeKind::Outcome
            } else if !has(EdgeKind::Yes) {
                EdgeKind::Yes
            } else if !has(EdgeKind::No) {
                EdgeKind::No
            } else {
                // A third branch makes the decision a choice of more than two.
                EdgeKind::Outcome
            }
        }
        (ConceptKind::State, _) | (_, ConceptKind::State) => EdgeKind::Influences,
        _ => EdgeKind::LeadsTo,
    })
}

impl FlowFile {
    /// Applies concept chart edits, all or none.
    pub fn edit_concepts(&mut self, edits: &[ConceptEdit]) -> Result<(), String> {
        let mut f = self.clone();
        for e in edits {
            f.edit_concept(e)?;
        }
        *self = f;
        Ok(())
    }

    fn concept_mut(&mut self, id: &str) -> Result<&mut PlannedBlock, String> {
        self.planned
            .iter_mut()
            .find(|p| p.id == id && is_concept(&p.id))
            .ok_or_else(|| format!("{id} is not a block of the concept chart"))
    }

    fn edit_concept(&mut self, e: &ConceptEdit) -> Result<(), String> {
        match e {
            ConceptEdit::Add { block } => self.add_concept(block)?,
            ConceptEdit::Change {
                id,
                name,
                kind,
                owner,
                description,
                detail,
                slider,
                conventions,
                code,
                style,
            } => {
                self.change_concept(id, name, kind, owner, description, detail)?;
                let renamed = name.is_some() || kind.is_some();
                self.change_concept_marks(id, renamed, slider, conventions, code, style)?;
            }
            ConceptEdit::Parts { id, parts } => {
                self.concept_mut(id)?;
                if parts.is_empty() {
                    self.parts.remove(id);
                } else {
                    self.parts.insert(id.clone(), parts.clone());
                }
            }
            ConceptEdit::Remove { ids } => self.remove_concepts(ids)?,
            ConceptEdit::Connect {
                from,
                to,
                kind,
                sign,
                label,
            } => self.connect_concepts(from, to, kind, sign, label)?,
            ConceptEdit::ChangeEdge {
                from,
                to,
                kind,
                sign,
                clear_sign,
                slider,
                clear_slider,
                label,
            } => self.change_concept_edge(
                from,
                to,
                kind,
                sign,
                *clear_sign,
                slider,
                *clear_slider,
                label,
            )?,
            ConceptEdit::Disconnect { from, to } => {
                let before = self.planned_edges.len();
                self.planned_edges
                    .retain(|e| !(e.from == *from && e.to == *to && is_concept_edge(e.kind)));
                if self.planned_edges.len() == before {
                    return Err(format!("no edge from {from} to {to}"));
                }
            }
            ConceptEdit::Attach {
                from,
                to,
                from_side,
                to_side,
            } => {
                let e = self
                    .planned_edges
                    .iter_mut()
                    .find(|e| e.from == *from && e.to == *to && is_concept_edge(e.kind))
                    .ok_or_else(|| format!("no edge from {from} to {to}"))?;
                e.from_side = *from_side;
                e.to_side = *to_side;
            }
            ConceptEdit::AddOutcome { from, to, label } => self.add_outcome(from, to, label)?,
            ConceptEdit::RelabelOutcome {
                from,
                label,
                new_label,
            } => {
                let i = self.outcome_index(from, label)?;
                let to = self.planned_edges[i].to.clone();
                let l = self.check_branch(from, &to, EdgeKind::Outcome, Some(new_label))?;
                self.planned_edges[i].label = l;
            }
            ConceptEdit::RemoveOutcome { from, label } => {
                let i = self.outcome_index(from, label)?;
                self.planned_edges.remove(i);
            }
            ConceptEdit::Chart { settings } => self.chart = Some(settings.clone()),
            ConceptEdit::Layout => layout(self),
        }
        Ok(())
    }

    /// Adds a block to the concept chart.
    fn add_concept(&mut self, block: &PlannedBlock) -> Result<(), String> {
        if !is_concept(&block.id) {
            return Err(format!("a concept block's id starts with \"{PREFIX}\""));
        }
        if self.planned.iter().any(|p| p.id == block.id) {
            return Err(format!("{} is already in the chart", block.id));
        }
        if concept_kind(block).is_none() {
            return Err(format!("a concept chart has no {:?} blocks", block.kind));
        }
        if block.name.trim().is_empty() {
            return Err("a block needs a name".into());
        }
        if concept_kind(block) == Some(ConceptKind::Agent) {
            not_fixed_owner(&block.name)?;
        }
        let mut block = block.clone();
        block.style = note_style(&block, block.style.as_ref())?;
        self.planned.push(block);
        Ok(())
    }

    /// Changes a block's name, owner, description, detail and kind; a new kind fixes the
    /// block's edges and drops the marks it can't have.
    fn change_concept(
        &mut self,
        id: &str,
        name: &Option<String>,
        kind: &Option<ConceptKind>,
        owner: &Option<String>,
        description: &Option<String>,
        detail: &Option<String>,
    ) -> Result<(), String> {
        let p = self.concept_mut(id)?;
        if let Some(n) = name {
            if n.trim().is_empty() {
                return Err("a block needs a name".into());
            }
            p.name = n.trim().to_owned();
        }
        if let Some(o) = owner {
            p.owner = (!o.is_empty()).then(|| o.clone());
        }
        if let Some(d) = description {
            p.description = (!d.trim().is_empty()).then(|| d.clone());
        }
        if let Some(d) = detail {
            p.detail = (!d.trim().is_empty()).then(|| d.trim().to_owned());
        }
        if let Some(k) = kind {
            let was = concept_kind(p);
            let (bk, role) = k.block_kind();
            p.kind = bk;
            p.role = role;
            if *k == ConceptKind::Note || *k == ConceptKind::Agent {
                p.owner = None;
            }
            // Marks the new kind can't have go.
            if !can_be_slider(*k) {
                p.slider = false;
            }
            p.conventions.retain(|c| c.fits(*k));
            self.fix_edges(id, was, *k);
        }
        Ok(())
    }

    /// Changes a block's slider mark, conventions, code and note style, after its name and
    /// kind have changed. `renamed` says whether the name or the kind changed.
    fn change_concept_marks(
        &mut self,
        id: &str,
        renamed: bool,
        slider: &Option<bool>,
        conventions: &Option<Vec<Convention>>,
        code: &Option<String>,
        style: &Option<NoteStyle>,
    ) -> Result<(), String> {
        let p = self.concept_mut(id)?;
        let k = concept_kind(p).unwrap_or(ConceptKind::Note);
        if k == ConceptKind::Agent && renamed {
            not_fixed_owner(&p.name)?;
        }
        if let Some(s) = slider {
            if *s && !can_be_slider(k) {
                return Err(
                    "only a state's starting value or an agent type's count can be a slider".into(),
                );
            }
            p.slider = *s;
        }
        if let Some(cs) = conventions {
            if let Some(c) = cs.iter().find(|c| !c.fits(k)) {
                return Err(match c {
                    Convention::Random => "only a process can vary at random".into(),
                });
            }
            let mut cs = cs.clone();
            cs.sort();
            cs.dedup();
            p.conventions = cs;
        }
        if let Some(c) = code {
            p.code = (!c.trim().is_empty()).then(|| c.trim().to_owned());
        }
        // A block that is no longer a note loses its style.
        if k != ConceptKind::Note {
            p.style = None;
        }
        if let Some(s) = style {
            p.style = note_style(p, Some(s))?;
        } else if let Some(st) = p.style.as_mut()
            && !st.runs_fit(&p.name)
        {
            // New words without a new style lose the styles of the old words.
            st.runs.clear();
            let st = st.clone();
            p.style = note_style(p, Some(&st))?;
        }
        Ok(())
    }

    /// Removes blocks with their parts and edges; the blocks they owned lose their owner.
    fn remove_concepts(&mut self, ids: &[String]) -> Result<(), String> {
        for id in ids {
            self.concept_mut(id)?;
        }
        for id in ids {
            self.parts.remove(id);
        }
        self.planned.retain(|p| !ids.contains(&p.id));
        self.planned_edges
            .retain(|e| !ids.contains(&e.from) && !ids.contains(&e.to));
        for p in self.planned.iter_mut() {
            if p.owner.as_ref().is_some_and(|o| ids.contains(o)) {
                p.owner = None;
            }
        }
        for id in ids {
            self.blocks.remove(id);
        }
        Ok(())
    }

    /// Joins two blocks: an agent type to what it owns, otherwise with an edge of `kind`
    /// (by default the kind the two ends call for).
    fn connect_concepts(
        &mut self,
        from: &str,
        to: &str,
        kind: &Option<EdgeKind>,
        sign: &Option<Sign>,
        label: &Option<String>,
    ) -> Result<(), String> {
        let agent = |f: &FlowFile, id: &str| is_owner(f, id);
        // An agent type owns the processes it runs, the states it has and the
        // decisions it makes: one of the chart's, one in the code or planned with Add,
        // and the patches and globals blocks every chart has.
        let owner_of = if agent(self, from) && !agent(self, to) {
            Some((to.to_owned(), from.to_owned()))
        } else if agent(self, to) && !agent(self, from) {
            Some((from.to_owned(), to.to_owned()))
        } else {
            None
        };
        if let Some((block, owner)) = owner_of {
            let p = self.concept_mut(&block)?;
            if p.kind == BlockKind::Note {
                return Err("notes aren't joined to other blocks".into());
            }
            p.owner = Some(owner);
            return Ok(());
        }
        let kind = match kind {
            Some(k) if is_concept_edge(*k) => *k,
            Some(k) => return Err(format!("a concept chart has no {k:?} edges")),
            None => edge_kind(self, from, to)?,
        };
        // Checks both ends.
        edge_kind(self, from, to)?;
        let label = self.check_branch(from, to, kind, label.as_deref())?;
        self.planned_edges
            .retain(|e| !(e.from == *from && e.to == *to && is_concept_edge(e.kind)));
        self.planned_edges.push(PlannedEdge {
            from: from.to_owned(),
            to: to.to_owned(),
            kind,
            after: None,
            sign: if kind == EdgeKind::Influences {
                *sign
            } else {
                None
            },
            slider: None,
            label,
            from_side: None,
            to_side: None,
        });
        Ok(())
    }

    /// Changes an edge's kind, sign, slider mark and label.
    #[allow(clippy::too_many_arguments)]
    fn change_concept_edge(
        &mut self,
        from: &str,
        to: &str,
        kind: &Option<EdgeKind>,
        sign: &Option<Sign>,
        clear_sign: bool,
        slider: &Option<bool>,
        clear_slider: bool,
        label: &Option<String>,
    ) -> Result<(), String> {
        let was = self
            .planned_edges
            .iter()
            .find(|e| e.from == *from && e.to == *to && is_concept_edge(e.kind))
            .ok_or_else(|| format!("no edge from {from} to {to}"))?
            .kind;
        if let Some(k) = kind
            && !is_concept_edge(*k)
        {
            return Err(format!("a concept chart has no {k:?} edges"));
        }
        let now = kind.unwrap_or(was);
        if label.is_some() && now != EdgeKind::Outcome {
            return Err("only a decision's outcome has a label".into());
        }
        let branch = if now != was || label.is_some() {
            Some(self.check_branch(from, to, now, label.as_deref())?)
        } else {
            None
        };
        let edge = self
            .planned_edges
            .iter_mut()
            .find(|e| e.from == *from && e.to == *to && is_concept_edge(e.kind))
            .ok_or_else(|| format!("no edge from {from} to {to}"))?;
        edge.kind = now;
        if let Some(l) = branch {
            edge.label = l;
        }
        if clear_sign {
            edge.sign = None;
        } else if sign.is_some() {
            edge.sign = *sign;
        }
        if clear_slider {
            edge.slider = None;
        } else if let Some(s) = slider {
            if edge.kind != EdgeKind::Influences {
                return Err("only an influence has a rate or threshold to be a slider".into());
            }
            edge.slider = Some(*s);
        }
        if edge.kind != EdgeKind::Influences {
            edge.sign = None;
            edge.slider = None;
        }
        Ok(())
    }

    /// Adds a decision's outcome leading to `to`.
    fn add_outcome(&mut self, from: &str, to: &str, label: &str) -> Result<(), String> {
        if is_owner(self, from) || is_owner(self, to) {
            return Err("an outcome joins a decision to the step it leads to".into());
        }
        edge_kind(self, from, to)?;
        let label = self.check_branch(from, to, EdgeKind::Outcome, Some(label))?;
        self.planned_edges
            .retain(|e| !(e.from == *from && e.to == *to && is_concept_edge(e.kind)));
        self.planned_edges.push(PlannedEdge {
            from: from.to_owned(),
            to: to.to_owned(),
            kind: EdgeKind::Outcome,
            after: None,
            sign: None,
            slider: None,
            label,
            from_side: None,
            to_side: None,
        });
        Ok(())
    }

    /// Checks a decision's branch from `from` to `to` against its other branches, and returns
    /// the label the edge gets. An outcome needs a decision and a label none of the decision's
    /// other outcomes has ("outcome <n>" when none is given), and turns the decision's yes and
    /// no into outcomes "yes" and "no"; a decision whose answers are outcomes gets no yes or
    /// no.
    fn check_branch(
        &mut self,
        from: &str,
        to: &str,
        kind: EdgeKind,
        label: Option<&str>,
    ) -> Result<Option<String>, String> {
        let other = |e: &PlannedEdge| e.from == from && e.to != to;
        match kind {
            EdgeKind::Outcome => {
                let decides = self
                    .planned
                    .iter()
                    .find(|p| p.id == from)
                    .and_then(concept_kind)
                    == Some(ConceptKind::Decision);
                if !decides {
                    return Err("only a decision has outcomes".into());
                }
                let label = label.map(outcome_label).transpose()?;
                for e in self.planned_edges.iter_mut().filter(|e| other(e)) {
                    let l = match e.kind {
                        EdgeKind::Yes => "yes",
                        EdgeKind::No => "no",
                        _ => continue,
                    };
                    e.kind = EdgeKind::Outcome;
                    e.label = Some(l.into());
                }
                let taken: BTreeSet<&str> = self
                    .planned_edges
                    .iter()
                    .filter(|e| other(e) && e.kind == EdgeKind::Outcome)
                    .filter_map(|e| e.label.as_deref())
                    .collect();
                let label = match label {
                    Some(l) if taken.contains(l.as_str()) => {
                        return Err(format!("{from} has an outcome \"{l}\" already"));
                    }
                    Some(l) => l,
                    None => (taken.len() + 1..)
                        .map(|n| format!("outcome {n}"))
                        .find(|l| !taken.contains(l.as_str()))
                        .unwrap_or_default(),
                };
                Ok(Some(label))
            }
            EdgeKind::Yes | EdgeKind::No => {
                if self
                    .planned_edges
                    .iter()
                    .any(|e| other(e) && e.kind == EdgeKind::Outcome)
                {
                    return Err(format!(
                        "{from}'s answers are outcomes, not yes and no: give it another outcome (addOutcome)"
                    ));
                }
                Ok(None)
            }
            _ => Ok(None),
        }
    }

    /// Where a decision's outcome is in the file's edges.
    fn outcome_index(&self, from: &str, label: &str) -> Result<usize, String> {
        self.planned_edges
            .iter()
            .position(|e| {
                e.from == from
                    && e.kind == EdgeKind::Outcome
                    && e.label.as_deref() == Some(label.trim())
            })
            .ok_or_else(|| format!("{from} has no outcome \"{}\"", label.trim()))
    }

    /// After a block's kind changes: a decision's branches become steps when it is no longer
    /// a decision, its first two steps become yes and no when it becomes one, and a note
    /// loses its edges.
    fn fix_edges(&mut self, id: &str, was: Option<ConceptKind>, now: ConceptKind) {
        if now == ConceptKind::Note {
            self.planned_edges.retain(|e| e.from != id && e.to != id);
            return;
        }
        let decision = |k: Option<ConceptKind>| k == Some(ConceptKind::Decision);
        if decision(was) && now != ConceptKind::Decision {
            for e in self.planned_edges.iter_mut().filter(|e| e.from == id) {
                if is_branch(e.kind) {
                    e.kind = EdgeKind::LeadsTo;
                    e.label = None;
                }
            }
        } else if !decision(was) && now == ConceptKind::Decision {
            let mut next = [EdgeKind::Yes, EdgeKind::No].into_iter();
            for e in self
                .planned_edges
                .iter_mut()
                .filter(|e| e.from == id && e.kind == EdgeKind::LeadsTo)
            {
                match next.next() {
                    Some(k) => e.kind = k,
                    None => break,
                }
            }
        }
    }

    /// Whether the file has anything only version 2 can say.
    pub(super) fn uses_concepts(&self) -> bool {
        self.chart.is_some()
            || !self.widgets.is_empty()
            || !self.parts.is_empty()
            || self.planned.iter().any(|p| {
                is_concept(&p.id)
                    || p.role.is_some()
                    || p.description.is_some()
                    || p.slider
                    || !p.conventions.is_empty()
            })
            || self
                .planned_edges
                .iter()
                .any(|e| is_concept_edge(e.kind) || e.sign.is_some() || e.slider.is_some())
    }
}

// ---- layout --------------------------------------------------------------------------------

/// Distance between the starts of two steps of the sequence.
const STEP: f64 = 120.0;
/// Distance between two blocks side by side.
const LANE: f64 = super::BLOCK_WIDTH + 60.0;

/// Places the concept blocks: the sequence of a time step from the top down (or from left to
/// right), each step in its parent's lane, a decision's yes branch in the decision's lane and
/// its no branch beside it; states in a lane of their own before the first lane (on the side
/// away from the branches), level with the steps that act on them; agent types in a row before
/// the first step. Notes stay where they are. Saved moves of the placed blocks are
/// forgotten.
pub fn layout(f: &mut FlowFile) {
    let settings = f.chart.clone().unwrap_or_default();
    let concepts: Vec<(String, ConceptKind)> = f
        .planned
        .iter()
        .filter(|p| is_concept(&p.id))
        .filter_map(|p| Some((p.id.clone(), concept_kind(p)?)))
        .collect();
    let kind_of: HashMap<&str, ConceptKind> =
        concepts.iter().map(|(id, k)| (id.as_str(), *k)).collect();
    let in_sequence = |id: &str| {
        matches!(
            kind_of.get(id),
            Some(ConceptKind::Natural | ConceptKind::Social | ConceptKind::Decision)
        )
    };
    let sequence_edges: Vec<&PlannedEdge> = f
        .planned_edges
        .iter()
        .filter(|e| is_sequence(e.kind))
        .filter(|e| in_sequence(&e.from) && in_sequence(&e.to))
        .collect();
    let mut children: HashMap<&str, Vec<(&str, EdgeKind)>> = HashMap::new();
    for e in &sequence_edges {
        children
            .entry(e.from.as_str())
            .or_default()
            .push((e.to.as_str(), e.kind));
    }
    // The yes branch first, so it keeps its decision's lane.
    for v in children.values_mut() {
        v.sort_by_key(|(_, k)| match k {
            EdgeKind::Yes => 0,
            EdgeKind::LeadsTo => 1,
            _ => 2,
        });
    }
    let has_parent: BTreeSet<&str> = sequence_edges.iter().map(|e| e.to.as_str()).collect();
    let steps: Vec<&str> = concepts
        .iter()
        .map(|(id, _)| id.as_str())
        .filter(|id| in_sequence(id))
        .collect();
    // Roots: steps nothing leads to, then (for a sequence that loops back to its start) the
    // first step not yet placed.
    let mut rank: HashMap<&str, usize> = HashMap::new();
    let mut lane: HashMap<&str, usize> = HashMap::new();
    let mut taken: BTreeSet<(usize, usize)> = BTreeSet::new();
    let mut next_lane = 0usize;
    // Ranks: the longest path from a root, not following an edge back up the path.
    fn visit<'a>(
        id: &'a str,
        level: usize,
        path: &mut Vec<&'a str>,
        children: &HashMap<&'a str, Vec<(&'a str, EdgeKind)>>,
        rank: &mut HashMap<&'a str, usize>,
    ) {
        if path.contains(&id) || rank.get(id).is_some_and(|&r| r >= level) {
            return;
        }
        rank.insert(id, level);
        path.push(id);
        for (c, _) in children.get(id).into_iter().flatten() {
            visit(c, level + 1, path, children, rank);
        }
        path.pop();
    }
    let roots: Vec<&str> = steps
        .iter()
        .copied()
        .filter(|id| !has_parent.contains(id))
        .chain(steps.iter().copied())
        .collect();
    let mut order: Vec<&str> = Vec::new();
    for r in &roots {
        if rank.contains_key(r) {
            continue;
        }
        visit(r, 0, &mut Vec::new(), &children, &mut rank);
        // Lanes, breadth first from this root.
        let mut queue = std::collections::VecDeque::from([(*r, next_lane)]);
        while let Some((id, want)) = queue.pop_front() {
            if lane.contains_key(id) {
                continue;
            }
            let k = rank[id];
            let mut l = want;
            while taken.contains(&(k, l)) {
                l += 1;
            }
            taken.insert((k, l));
            lane.insert(id, l);
            next_lane = next_lane.max(l + 1);
            order.push(id);
            for (i, (c, kind)) in children.get(id).into_iter().flatten().enumerate() {
                let w = if *kind == EdgeKind::No || (i > 0 && *kind != EdgeKind::Yes) {
                    l + 1
                } else {
                    l
                };
                queue.push_back((c, w));
            }
        }
    }
    let place = |rank: f64, lane: f64| -> (f64, f64) {
        match settings.direction {
            Direction::Down => (lane * LANE, rank * STEP),
            Direction::Right => (rank * LANE, lane * STEP),
        }
    };
    let mut at: HashMap<String, (f64, f64)> = HashMap::new();
    let height = |k: ConceptKind| settings.shape(k).height();
    for id in &order {
        let k = kind_of[id];
        let (x, y) = place(rank[id] as f64, lane[id] as f64);
        // Level with the middle of a diamond in the same step or lane.
        at.insert(
            (*id).to_owned(),
            (x, y + (DIAMOND_HEIGHT - height(k)) / 2.0),
        );
    }
    // States beside the sequence, level with the first step that acts on them or that they
    // act on.
    let mut state_taken: BTreeSet<usize> = BTreeSet::new();
    for (id, k) in &concepts {
        if *k != ConceptKind::State {
            continue;
        }
        let near = f
            .planned_edges
            .iter()
            .filter(|e| e.kind == EdgeKind::Influences)
            .filter_map(|e| {
                if e.to == *id {
                    rank.get(e.from.as_str())
                } else if e.from == *id {
                    rank.get(e.to.as_str())
                } else {
                    None
                }
            })
            .min()
            .copied()
            .unwrap_or(0);
        let mut r = near;
        while state_taken.contains(&r) {
            r += 1;
        }
        state_taken.insert(r);
        let (x, y) = place(r as f64, -1.0);
        at.insert(id.clone(), (x, y + (DIAMOND_HEIGHT - height(*k)) / 2.0));
    }
    // Agent types in a row before the first step.
    for (i, (id, _)) in concepts
        .iter()
        .filter(|(_, k)| *k == ConceptKind::Agent)
        .enumerate()
    {
        let (x, y) = place(-1.0, i as f64);
        at.insert(id.clone(), (x, y));
    }
    for p in f.planned.iter_mut() {
        if let Some(&(x, y)) = at.get(&p.id) {
            p.x = x;
            p.y = y;
        }
    }
    for id in at.keys() {
        if let Some(s) = f.blocks.get_mut(id) {
            s.x = None;
            s.y = None;
            if *s == super::SavedBlock::default() {
                f.blocks.remove(id);
            }
        }
    }
}

#[cfg(test)]
mod tests;

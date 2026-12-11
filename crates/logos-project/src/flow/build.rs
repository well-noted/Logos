//! Building code from a concept chart.
//!
//! [`build`] derives as much working NetLogo as a concept chart determines:
//! - an agent type becomes a breed (its singular as the user gave it, or derived), which
//!   `setup` creates, as many as its description says ("20 at the start"), with a monitor of
//!   how many there are;
//! - a state becomes a variable of its owner (`<breeds>-own`, `patches-own` or `globals`), set
//!   in `setup` to what its description says it starts at ("starts at 1000"), with a plot over
//!   time; a range in its description ("from 0 to 1") keeps every `set` line Build writes for
//!   it inside the range;
//! - a process becomes a procedure run as its owner (the observer for the world), with its
//!   description as a comment; each influence on a state becomes a `set` line with a named
//!   rate, the sign as the direction and the states that act on the process as factors:
//!   `set topsoil topsoil - erosion-rate * wind`;
//! - a state that no process changes, but other states act on, is worked out each time step
//!   from them: a base value and a named coefficient for each, the sign as the direction
//!   (`set price price-base - price-stock-effect * stock`), in `go` after the last step that
//!   changes one of them;
//! - a decision becomes a reporter, `to-report plow-more?`, that compares each state acting on
//!   it with a threshold, combined with `and`, and an `ifelse` whose branches are the yes and
//!   no paths, in the decider's procedure for one time step (`farmer-year`), with a monitor
//!   and a plot of how many deciders answer yes;
//! - a decision with outcomes (more than two answers, each a labeled branch) becomes a
//!   reporter of the answer as a string, `to-report august-choice`, and a chain of
//!   `if the-august-choice = "expand" [ ... ]` on it, one for each outcome's path; a decision
//!   linked to a variable of the code (Link to the code) tests the variable instead;
//! - the sequence (`leadsTo`) becomes `go`, in order, ending with `tick`; the time unit is a
//!   comment in `go` and the view's tick label.
//!
//! Marks on the chart say what is a slider: a state's starting value, an agent
//! type's count, an influence's rate and a decision's threshold (with a default for the whole
//! chart). A value that isn't a slider is a global set in `setup` with a `; from the
//! flowchart:` comment. Build code adds no modeling convention the chart doesn't state: a
//! process marked as varying at random ([`Convention::Random`]) gives a state it changes a
//! random value in the state's range each time step, or, for a state without a range, changes
//! it by a random amount up to its rate.
//!
//! Build code places no widgets. The sliders, switches, monitors and plots it makes
//! ([`ChartWidget`]) wait in the Interface's drawer ([`waiting`]) for the user to place; the
//! drawer also offers buttons for `setup` and `go` when no button runs them.
//!
//! What the chart doesn't determine gets a line marked [`TODO`], which the assistant fills in
//! through [`super::fill::fill`]. Like the generator, building only inserts text into the code. A
//! block that was built before is bound to its code ([`super::PlannedBlock::code`]) and isn't
//! built again; building again adds what is new in the chart.

use std::collections::{BTreeSet, HashMap};

use logos_nlogox::{Nlogox, Widget, WidgetData};
use logos_syntax::{Structure, SyntaxKind, lex, structure_of};
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

use super::concept::{self, ChartSettings, ConceptKind, Convention, Direction, Role, Sign};
use super::fill::TODO;
use super::generate::{self, Addition, Code, Insertion, indent_of, line_start, starts_line};
use super::{BlockKind, BlockState, Diagram, EdgeKind, FlowFile, PlannedBlock, PlannedEdge};

/// What [`build`] adds to a model.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct Built {
    /// The model's code with the additions.
    pub code: String,
    /// What was inserted where, as offsets in the original code; nothing else changed.
    pub insertions: Vec<Insertion>,
    /// The widgets the chart suggests. Build code places none: they wait in the Interface's
    /// drawer.
    pub widgets: Vec<ChartWidget>,
    /// The tick counter label the view gets: the time unit, plural.
    pub tick_label: Option<String>,
    /// Each concept block and the block of the code it was built into.
    pub bindings: Vec<Binding>,
    /// One line per addition.
    pub summary: Vec<String>,
    /// How many lines marked "TODO (fill in)" the code has after the build.
    pub todos: usize,
}

impl Built {
    /// The sliders and switches the code reads: NetLogo compiles the model once they are on
    /// the Interface.
    pub fn to_place(&self) -> Vec<String> {
        self.widgets
            .iter()
            .filter(|w| matches!(w.kind, WidgetKind::Slider | WidgetKind::Switch))
            .map(|w| w.name.clone())
            .collect()
    }
}

/// A concept block and the block of the code it stands for.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct Binding {
    pub concept: String,
    pub code: String,
}

/// The kinds of widget Build code makes.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub enum WidgetKind {
    Slider,
    Switch,
    Monitor,
    Plot,
}

/// A widget Build code made from the concept chart. It waits in the Interface's
/// drawer, with the chart's values, until the model has it.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct ChartWidget {
    pub kind: WidgetKind,
    /// A slider's or switch's variable; a monitor's or plot's label.
    pub name: String,
    /// The concept block it was made for.
    pub concept: String,
    /// What it is, from the chart: `how many "Fishers" there are at the start`.
    pub reason: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub min: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub max: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub step: Option<f64>,
    /// A slider's value at the start.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub value: Option<f64>,
    /// Whether a switch is on at the start.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub on: Option<bool>,
    /// A monitor's reporter, or the command a plot's pen runs each time step
    /// (`plot fish-stock`).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub source: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub x_axis: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub y_axis: Option<String>,
}

impl ChartWidget {
    fn new(kind: WidgetKind, name: &str, concept: &str, reason: String) -> ChartWidget {
        ChartWidget {
            kind,
            name: name.to_owned(),
            concept: concept.to_owned(),
            reason,
            min: None,
            max: None,
            step: None,
            value: None,
            on: None,
            source: None,
            x_axis: None,
            y_axis: None,
        }
    }

    fn slider(s: &Slider, concept: &str, reason: String) -> ChartWidget {
        ChartWidget {
            min: Some(s.min),
            max: Some(s.max),
            step: Some(s.step),
            value: Some(clean(s.value)),
            ..ChartWidget::new(WidgetKind::Slider, &s.name, concept, reason)
        }
    }

    fn plot(
        name: &str,
        concept: &str,
        reason: String,
        pen: String,
        x: &str,
        y: &str,
    ) -> ChartWidget {
        ChartWidget {
            source: Some(pen),
            x_axis: Some(x.to_owned()),
            y_axis: Some(y.to_owned()),
            ..ChartWidget::new(WidgetKind::Plot, name, concept, reason)
        }
    }
}

impl FlowFile {
    /// Keeps what a build made: each concept block's binding to its code, and the widgets, in
    /// place of earlier ones of the same kind and name.
    pub fn keep_built(&mut self, b: &Built) {
        for p in self.planned.iter_mut() {
            if let Some(x) = b.bindings.iter().find(|x| x.concept == p.id) {
                p.code = Some(x.code.clone());
            }
        }
        self.widgets.retain(|w| {
            !b.widgets
                .iter()
                .any(|n| n.kind == w.kind && n.name.eq_ignore_ascii_case(&w.name))
        });
        self.widgets.extend(b.widgets.iter().cloned());
    }
}

/// The widgets of the chart that wait in the Interface's drawer: sliders and switches whose
/// variable the code reads and nothing defines, and monitors and plots, of blocks whose code
/// is in the model, that the model doesn't have yet. A widget placed from the drawer leaves
/// it.
pub fn waiting(model: &Nlogox, f: &FlowFile) -> Vec<ChartWidget> {
    if f.widgets.is_empty() {
        return Vec::new();
    }
    let code = model.code().unwrap_or_default();
    let widgets = model.typed_widgets();
    let structure = structure_of([code.as_str()]);
    let up = |s: &str| s.trim().to_ascii_uppercase();
    let mut defined: BTreeSet<String> = structure
        .globals
        .iter()
        .chain(&structure.turtles_own)
        .chain(&structure.patches_own)
        .chain(&structure.links_own)
        .chain(structure.breeds.iter().flat_map(|b| b.owns.iter()))
        .map(|s| up(s))
        .collect();
    defined.extend(structure.procedures.iter().map(|p| up(&p.0)));
    defined.extend(widgets.iter().filter_map(|w| w.data.variable()).map(up));
    let used: BTreeSet<String> = lex(&code)
        .0
        .iter()
        .filter(|t| t.kind == SyntaxKind::IDENT)
        .map(|t| up(&code[t.span.clone()]))
        .collect();
    let d = super::diagram(model, &[], Some(f));
    let bound: BTreeSet<&str> = d
        .blocks
        .iter()
        .filter(|b| concept::is_concept(&b.id) && b.state == BlockState::Bound)
        .map(|b| b.id.as_str())
        .collect();
    let squash = |s: &str| {
        s.split_whitespace()
            .collect::<Vec<_>>()
            .join(" ")
            .to_lowercase()
    };
    let monitors: BTreeSet<String> = widgets
        .iter()
        .filter_map(|w| match &w.data {
            WidgetData::Monitor { source, .. } => Some(squash(source)),
            _ => None,
        })
        .collect();
    let plots: BTreeSet<String> = widgets
        .iter()
        .filter(|w| matches!(w.data, WidgetData::Plot { .. }))
        .filter_map(|w| w.display.as_deref().map(squash))
        .collect();
    f.widgets
        .iter()
        .filter(|w| match w.kind {
            WidgetKind::Slider | WidgetKind::Switch => {
                used.contains(&up(&w.name)) && !defined.contains(&up(&w.name))
            }
            WidgetKind::Monitor => {
                bound.contains(w.concept.as_str())
                    && !monitors.contains(&squash(w.source.as_deref().unwrap_or("")))
            }
            WidgetKind::Plot => {
                bound.contains(w.concept.as_str()) && !plots.contains(&squash(&w.name))
            }
        })
        .cloned()
        .collect()
}

/// The value a rate starts with, before anyone changes it.
const RATE: f64 = 0.1;
/// How many agents of a type there are when the chart doesn't say.
const AGENTS: f64 = 10.0;
/// How often a random process sets a true/false state, before anyone changes it.
const CHANCE: f64 = 0.5;

// ---- names -----------------------------------------------------------------------------------

/// A NetLogo name from a block's name in the chart: lower case, words joined by hyphens, a
/// question mark kept at the end. "Fish grow and spawn" is `fish-grow-and-spawn`, "Go out
/// fishing?" is `go-out-fishing?`.
pub fn name_from(label: &str) -> String {
    let lower = label.trim().to_lowercase();
    let mut out = String::new();
    for c in lower.chars() {
        if c.is_alphanumeric() || c == '_' {
            out.push(c);
        } else if c == '\'' || c == '\u{2019}' {
            // "farmer's" is `farmers`.
        } else if !out.is_empty() && !out.ends_with('-') {
            out.push('-');
        }
    }
    let mut out = out.trim_matches('-').to_owned();
    if out.starts_with(|c: char| c.is_ascii_digit()) {
        out = format!("n-{out}");
    }
    if lower.ends_with('?') && !out.is_empty() {
        out.push('?');
    }
    out
}

/// A concept block and the block of the code it would stand for (Link to the code).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct Link {
    /// The concept block.
    pub id: String,
    pub name: String,
    /// The block of the code, and its name there.
    pub code: String,
    pub code_name: String,
}

/// Link to the code: the code each
/// concept block not yet bound would stand for, found by the name Build code would give it and
/// changing no code. An agent type is the breed of its name; a state the variable of its name
/// that its owner has (for globals, also a slider's global); a process the procedure of its
/// name; a decision the reporter of its name. A block of the code already standing for a
/// concept block isn't taken twice, and a block with no match stays unlinked, so a chart can
/// hold ideas the code doesn't have. `d` is the model's diagram with the chart.
pub fn links(f: &FlowFile, d: &super::Diagram) -> Vec<Link> {
    let code: HashMap<&str, &super::Block> = d
        .blocks
        .iter()
        .filter(|b| b.state == BlockState::Bound && !concept::is_concept(&b.id))
        .map(|b| (b.id.as_str(), b))
        .collect();
    let concepts: Vec<&PlannedBlock> = f
        .planned
        .iter()
        .filter(|p| concept::is_concept(&p.id))
        .collect();
    let mut taken: BTreeSet<String> = concepts
        .iter()
        .filter_map(|p| p.code.clone())
        .filter(|c| code.contains_key(c.as_str()))
        .collect();
    // A block standing for several steps of the code (merged) is bound through them.
    let bound = |p: &PlannedBlock| {
        p.code.as_deref().is_some_and(|c| code.contains_key(c))
            || f.parts
                .get(&p.id)
                .is_some_and(|ps| ps.iter().any(|c| code.contains_key(c.as_str())))
    };
    let kind = |p: &PlannedBlock| ConceptKind::of(p.kind, p.role);
    let mut out = Vec::new();
    // The breed each agent type of the chart stands for, bound already or linked here.
    let mut breed: HashMap<String, String> = HashMap::new();
    let take = |p: &PlannedBlock, id: String, out: &mut Vec<Link>, taken: &mut BTreeSet<String>| {
        let Some(b) = code.get(id.as_str()) else {
            return false;
        };
        if !taken.insert(id.clone()) {
            return false;
        }
        out.push(Link {
            id: p.id.clone(),
            name: p.name.clone(),
            code: id,
            code_name: b.name.clone(),
        });
        true
    };
    for p in concepts
        .iter()
        .filter(|p| kind(p) == Some(ConceptKind::Agent))
    {
        if bound(p) {
            breed.insert(p.id.clone(), p.code.clone().unwrap_or_default());
            continue;
        }
        let id = format!("agent:{}", name_from(&p.name).to_ascii_uppercase());
        if take(p, id.clone(), &mut out, &mut taken) {
            breed.insert(p.id.clone(), id);
        }
    }
    let owner_key = |o: Option<&str>| -> Option<String> {
        let id = match o {
            None => "agent:OBSERVER",
            Some(o) if o.starts_with("agent:") => o,
            Some(o) => breed.get(o)?.as_str(),
        };
        Some(id.trim_start_matches("agent:").to_owned())
    };
    for p in concepts.iter().filter(|p| !bound(p)) {
        let name = name_from(&p.name).to_ascii_uppercase();
        let ids: Vec<String> = match kind(p) {
            Some(ConceptKind::State) => {
                let Some(key) = owner_key(p.owner.as_deref()) else {
                    continue;
                };
                let mut v = vec![format!("var:{key}:{name}")];
                if key == "OBSERVER" {
                    v.push(format!("param:{name}"));
                }
                v
            }
            Some(ConceptKind::Natural | ConceptKind::Social) => {
                vec![format!("proc:{}", name.trim_end_matches('?'))]
            }
            Some(ConceptKind::Decision) if !concept::outcomes(f, &p.id).is_empty() => {
                // A decision with outcomes: the reporter of its answer, or a variable holding
                // it (`august-choice`).
                let n = name.trim_end_matches('?');
                let mut v = vec![format!("proc:{n}")];
                if let Some(key) = owner_key(p.owner.as_deref()) {
                    v.push(format!("var:{key}:{n}"));
                }
                v
            }
            Some(ConceptKind::Decision) => {
                let n = if name.ends_with('?') {
                    name
                } else {
                    format!("{name}?")
                };
                vec![format!("proc:{n}")]
            }
            _ => continue,
        };
        for id in ids {
            if take(p, id, &mut out, &mut taken) {
                break;
            }
        }
    }
    out
}

/// The singular of a breed's plural: `fishers` is `fisher`, `wolves` is `wolf`, `families` is
/// `family`; a plural that doesn't end in s gets "a-" (`a-sheep`), as the Models Library does.
pub fn singular_of(plural: &str) -> String {
    let irregular = [
        ("people", "person"),
        ("children", "child"),
        ("men", "man"),
        ("women", "woman"),
        ("mice", "mouse"),
        ("geese", "goose"),
    ];
    for (p, s) in irregular {
        if plural == p {
            return s.into();
        }
        if let Some(stem) = plural.strip_suffix(&format!("-{p}")) {
            return format!("{stem}-{s}");
        }
    }
    let n = plural.len();
    if n > 3 && plural.ends_with("ies") {
        return format!("{}y", &plural[..n - 3]);
    }
    if n > 3 && plural.ends_with("ves") {
        return format!("{}f", &plural[..n - 3]);
    }
    for end in ["sses", "shes", "ches", "xes", "zes"] {
        if plural.ends_with(end) {
            return plural[..n - 2].to_owned();
        }
    }
    if n > 1 && plural.ends_with('s') && !plural.ends_with("ss") {
        return plural[..n - 1].to_owned();
    }
    format!("a-{plural}")
}

/// The plural of a time unit: "year" is "years", "day" is "days".
fn plural_of(unit: &str) -> String {
    let u = unit.trim();
    if u.ends_with('s') || u.ends_with('x') || u.ends_with("ch") || u.ends_with("sh") {
        format!("{u}es")
    } else if u.ends_with('y') && !u.ends_with("ay") && !u.ends_with("ey") && !u.ends_with("oy") {
        format!("{}ies", &u[..u.len() - 1])
    } else {
        format!("{u}s")
    }
}

/// Takes names that are free: not in the code, not a primitive, not taken by this build.
struct Namer<'a> {
    taken: BTreeSet<String>,
    reserved: &'a dyn Fn(&str) -> bool,
}

impl Namer<'_> {
    /// `base`, or `base-2`, `base-3`... (before a final question mark) when it is taken.
    fn take(&mut self, base: &str) -> String {
        let base = if base.is_empty() { "block" } else { base };
        let (stem, q) = match base.strip_suffix('?') {
            Some(s) => (s, "?"),
            None => (base, ""),
        };
        for n in 1.. {
            let name = if n == 1 {
                base.to_owned()
            } else {
                format!("{stem}-{n}{q}")
            };
            if generate::valid_name(&name)
                && !(self.reserved)(&name)
                && self.taken.insert(name.to_ascii_uppercase())
            {
                return name;
            }
        }
        unreachable!()
    }

    fn reserve(&mut self, name: &str) {
        self.taken.insert(name.to_ascii_uppercase());
    }

    /// The names a breed brings with it.
    fn reserve_breed(&mut self, plural: &str, singular: &str) {
        for n in [
            plural.to_owned(),
            singular.to_owned(),
            format!("create-{plural}"),
            format!("hatch-{plural}"),
            format!("sprout-{plural}"),
            format!("{plural}-here"),
            format!("{plural}-at"),
            format!("{plural}-on"),
            format!("{plural}-own"),
            format!("is-{singular}?"),
        ] {
            self.reserve(&n);
        }
    }
}

// ---- reading numbers from descriptions --------------------------------------------------------

fn words(text: &str) -> Vec<String> {
    text.to_lowercase()
        .split_whitespace()
        .map(|w| {
            w.trim_matches(|c: char| ",;:()\"!?\u{201c}\u{201d}".contains(c))
                .trim_end_matches('.')
                .to_owned()
        })
        .filter(|w| !w.is_empty())
        .collect()
}

fn number(word: &str) -> Option<f64> {
    let w: String = word
        .trim_start_matches('$')
        .trim_end_matches('%')
        .chars()
        .filter(|c| *c != ',')
        .collect();
    w.parse::<f64>().ok().filter(|v| v.is_finite())
}

/// Where a phrase that says "at the start" begins and ends in `w`, and whether the value may
/// come before it ("20 at the start").
fn start_phrases(w: &[String]) -> Vec<(usize, usize, bool)> {
    const AFTER: &[&[&str]] = &[
        &["set", "at", "the", "start", "to"],
        &["starts", "at"],
        &["start", "at"],
        &["starting", "at"],
        &["starts", "with"],
        &["begins", "at"],
        &["initial", "value"],
        &["initially"],
        &["at", "the", "start"],
        &["at", "first"],
    ];
    let mut out = Vec::new();
    for i in 0..w.len() {
        for p in AFTER {
            if w.len() >= i + p.len() && w[i..i + p.len()].iter().zip(p.iter()).all(|(a, b)| a == b)
            {
                let before = matches!(p[0], "at");
                out.push((i, i + p.len(), before));
                break;
            }
        }
    }
    out
}

/// The value a description says something starts at: "Starts at 1000 tonnes", "initially
/// 0.3", "20 at the start".
pub fn start_value(description: &str) -> Option<f64> {
    let w = words(description);
    for (s, e, before) in start_phrases(&w) {
        if let Some(v) = w[e..].iter().take(3).find_map(|x| number(x)) {
            return Some(v);
        }
        if before
            && let Some(v) = w[s.saturating_sub(3)..s]
                .iter()
                .rev()
                .find_map(|x| number(x))
        {
            return Some(v);
        }
    }
    None
}

/// Whether a description says a true/false state starts true or false.
fn start_truth(description: &str) -> Option<bool> {
    let w = words(description);
    for (_, e, _) in start_phrases(&w) {
        for x in w[e..].iter().take(3) {
            match x.as_str() {
                "true" | "yes" => return Some(true),
                "false" | "no" => return Some(false),
                _ => {}
            }
        }
    }
    None
}

/// A range a description gives: "between 0 and 5000", "from 0 to 1".
fn range_of(description: &str) -> Option<(f64, f64)> {
    let w = words(description);
    for i in 0..w.len().saturating_sub(3) {
        let pair = matches!(
            (w[i].as_str(), w[i + 2].as_str()),
            ("between", "and") | ("from", "to")
        );
        if pair
            && let (Some(a), Some(b)) = (number(&w[i + 1]), number(&w[i + 3]))
            && a < b
        {
            return Some((a, b));
        }
    }
    None
}

/// A slider's maximum for a value: the next of 1, 2 and 5 times a power of ten at or above
/// twice the value.
fn nice_max(v: f64) -> f64 {
    if v <= 0.0 {
        return 100.0;
    }
    let target = 2.0 * v;
    let m = 10f64.powf(target.log10().floor());
    for k in [1.0, 2.0, 5.0, 10.0] {
        if k * m >= target * (1.0 - 1e-12) {
            return clean(k * m);
        }
    }
    clean(10.0 * m)
}

/// A float without the noise of binary fractions: 0.30000000000000004 is 0.3.
fn clean(v: f64) -> f64 {
    format!("{v:.10}").parse().unwrap_or(v)
}

/// A number as NetLogo code: `1000`, `0.3`.
fn num(v: f64) -> String {
    let v = clean(v);
    if v.fract() == 0.0 && v.abs() < 1e15 {
        format!("{}", v as i64)
    } else {
        format!("{v}")
    }
}

/// A value inside a range, when there is one.
fn inside(v: f64, range: Option<(f64, f64)>) -> f64 {
    match range {
        Some((lo, hi)) => v.clamp(lo, hi),
        None => v,
    }
}

/// `expr` kept inside a range: `max (list 0 min (list 1 (storminess + weather-rate)))`.
fn within(expr: &str, range: Option<(f64, f64)>) -> String {
    match range {
        Some((lo, hi)) => format!("max (list {} min (list {} ({expr})))", num(lo), num(hi)),
        None => expr.to_owned(),
    }
}

/// A random number from the low end of a range up to the high end.
fn random_in((lo, hi): (f64, f64)) -> String {
    if lo == 0.0 {
        format!("random-float {}", num(hi))
    } else {
        format!("{} + random-float {}", num(lo), num(hi - lo))
    }
}

// ---- the chart as the build sees it ------------------------------------------------------------

/// Where code runs: as the observer, as each patch, or as each agent of a type.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
enum Ctx {
    Observer,
    Patches,
    Agents(usize),
}

/// A slider.
#[derive(Debug, Clone)]
struct Slider {
    name: String,
    value: f64,
    min: f64,
    max: f64,
    step: f64,
}

impl Slider {
    fn new(name: String, value: f64, range: Option<(f64, f64)>, whole: bool) -> Slider {
        let (min, max) = match range {
            Some((a, b)) if a <= value && value <= b => (a, b),
            _ => (
                0.0f64.min(value),
                nice_max(value.abs()).max(if whole { 10.0 } else { 0.0 }),
            ),
        };
        let step = if whole && value.fract() == 0.0 && max - min >= 10.0 {
            1.0
        } else {
            clean((max - min) / 100.0)
        };
        Slider {
            name,
            value,
            min,
            max,
            step,
        }
    }
}

struct AgentType {
    /// The concept block, for a type in the chart.
    concept: Option<String>,
    label: String,
    plural: String,
    singular: String,
    /// Not yet in the code.
    new: bool,
    /// How many there are at the start, and whether the chart says so.
    start: f64,
    stated: bool,
    /// The slider for how many, when the chart marks the count as one.
    count: Option<Slider>,
    marked: bool,
}

struct State {
    concept: String,
    label: String,
    name: String,
    owner: Ctx,
    /// A true/false state: its name ends in "?".
    truth: bool,
    start: Option<f64>,
    start_truth: Option<bool>,
    range: Option<(f64, f64)>,
    /// The chart marks its starting value as a slider (a switch for a true/false state).
    marked: bool,
    slider: Option<Slider>,
    switch: Option<String>,
    new: bool,
}

impl State {
    /// A placeholder value for a state: 0, or the low end of its range when 0 is outside it.
    fn rest(&self) -> f64 {
        match self.range {
            Some((lo, hi)) if !(lo <= 0.0 && 0.0 <= hi) => lo,
            _ => 0.0,
        }
    }
}

struct Step {
    concept: String,
    label: String,
    name: String,
    decision: bool,
    /// For a decision with outcomes: each outcome's label and the step it leads to, in the
    /// chart's order.
    outcomes: Vec<(String, usize)>,
    /// The block of the code it was built into or linked to, while that code is in the model.
    code: Option<String>,
    role: Option<Role>,
    owner: Ctx,
    description: Option<String>,
    /// The chart marks it as varying at random.
    random: bool,
    new: bool,
}

/// A statement of the sequence: a step, or a decision with what runs on each answer.
#[derive(Debug, Clone, PartialEq)]
enum Stmt {
    Step(usize),
    If {
        decision: usize,
        yes: Vec<Stmt>,
        no: Vec<Stmt>,
    },
    /// A decision with outcomes: what runs for each, in the chart's order.
    Choose {
        decision: usize,
        branches: Vec<(String, Vec<Stmt>)>,
    },
}

/// A number the code reads that the chart doesn't give: a rate, a threshold, a base value or
/// a chance. A global set in `setup`, or a slider when the chart marks it as one.
struct Value {
    name: String,
    value: f64,
    comment: String,
    concept: String,
    slider: Option<Slider>,
}

#[derive(Default)]
struct Values(Vec<Value>);

impl Values {
    /// A new value named after `base`; returns its name.
    #[allow(clippy::too_many_arguments)]
    fn add(
        &mut self,
        namer: &mut Namer,
        base: &str,
        value: f64,
        range: Option<(f64, f64)>,
        comment: String,
        concept: &str,
        slider: bool,
    ) -> String {
        let name = namer.take(base);
        let whole = value.fract() == 0.0 && value.abs() >= 10.0;
        self.0.push(Value {
            slider: slider.then(|| Slider::new(name.clone(), value, range, whole)),
            name: name.clone(),
            value,
            comment,
            concept: concept.to_owned(),
        });
        name
    }
}

struct Chart<'a> {
    agents: Vec<AgentType>,
    states: Vec<State>,
    steps: Vec<Step>,
    state_of: HashMap<&'a str, usize>,
    step_of: HashMap<&'a str, usize>,
    edges: Vec<&'a PlannedEdge>,
    unit: String,
    rate_sliders: bool,
}

impl<'a> Chart<'a> {
    fn plural(&self, c: Ctx) -> &str {
        match c {
            Ctx::Observer => "",
            Ctx::Patches => "patches",
            Ctx::Agents(i) => &self.agents[i].plural,
        }
    }

    /// The `; fisher procedure` comment that tells readers (and the Flowchart) what a
    /// procedure runs as.
    fn runs_as(&self, c: Ctx, what: &str) -> String {
        match c {
            Ctx::Observer => String::new(),
            Ctx::Patches => format!("  ; patch {what}"),
            Ctx::Agents(i) => format!("  ; {} {what}", self.agents[i].singular),
        }
    }

    /// A state's value as code running as `here` reads it.
    fn read(&self, s: usize, here: Ctx) -> String {
        let st = &self.states[s];
        let n = &st.name;
        let own = match (st.owner, here) {
            (Ctx::Observer, _) => true,
            // A turtle reads the variables of the patch it is on.
            (Ctx::Patches, Ctx::Patches | Ctx::Agents(_)) => true,
            (Ctx::Agents(a), Ctx::Agents(b)) => a == b,
            _ => false,
        };
        if own {
            return n.clone();
        }
        let p = self.plural(st.owner);
        match (st.truth, st.owner) {
            (true, _) => format!("any? {p} with [ {n} ]"),
            (false, Ctx::Patches) => format!("mean [ {n} ] of patches"),
            (false, _) => format!("ifelse-value any? {p} [ mean [ {n} ] of {p} ] [ 0 ]"),
        }
    }

    /// A state as a number in a product: in parentheses when it isn't one name.
    fn factor(&self, s: usize, here: Ctx) -> String {
        let r = self.read(s, here);
        if self.states[s].truth {
            format!("(ifelse-value {r} [ 1 ] [ 0 ])")
        } else if r.contains(' ') {
            format!("({r})")
        } else {
            r
        }
    }

    /// Where a state's `set` runs from code running as `here`: there, or inside an `ask`.
    fn writer(&self, owner: Ctx, here: Ctx) -> (Ctx, Option<String>) {
        match (owner, here) {
            (Ctx::Observer, _) => (here, None),
            (Ctx::Patches, Ctx::Patches | Ctx::Agents(_)) => (here, None),
            (Ctx::Agents(a), Ctx::Agents(b)) if a == b => (here, None),
            (o, _) => (o, Some(self.plural(o).to_owned())),
        }
    }

    /// The line that runs a step from code running as `here`.
    fn call(&self, step: usize, here: Ctx) -> String {
        let s = &self.steps[step];
        if s.owner == here || s.owner == Ctx::Observer {
            s.name.clone()
        } else {
            format!("ask {} [ {} ]", self.plural(s.owner), s.name)
        }
    }

    /// The states that act on a block, with their edges.
    fn incoming(&self, to: &str) -> Vec<(usize, &'a PlannedEdge)> {
        self.edges
            .iter()
            .filter(|e| e.kind == EdgeKind::Influences && e.to == to)
            .filter_map(|e| {
                let s = *self.state_of.get(e.from.as_str())?;
                Some((s, *e))
            })
            .collect()
    }

    /// Whether an influence's rate or threshold is a slider: its mark, or the chart's default.
    fn slider_of(&self, e: &PlannedEdge) -> bool {
        e.slider.unwrap_or(self.rate_sliders)
    }

    /// A yes/no answer from the states acting on `to`, running as `here`: each compared with
    /// a threshold (above it for +, below it for -), a true/false state as it is (or `not`),
    /// joined by `and`. `what` says what the answer is for: `"Go out fishing?" is yes`.
    fn conditions(
        &self,
        to: &str,
        here: Ctx,
        what: &str,
        namer: &mut Namer,
        values: &mut Values,
    ) -> Vec<String> {
        let mut conds = Vec::new();
        for (s, e) in self.incoming(to) {
            let ss = &self.states[s];
            let r = self.read(s, here);
            let r = if r.contains(' ') { format!("({r})") } else { r };
            if ss.truth {
                conds.push(if e.sign == Some(Sign::Minus) {
                    format!("not {r}")
                } else {
                    r
                });
                continue;
            }
            let below = e.sign == Some(Sign::Minus);
            let thr = values.add(
                namer,
                &format!("{}-threshold", ss.name.trim_end_matches('?')),
                inside(ss.start.unwrap_or(ss.rest()), ss.range),
                ss.range,
                format!(
                    "{what} when \"{}\" is {} this{}",
                    ss.label,
                    if below { "below" } else { "above" },
                    if e.sign.is_none() {
                        " (the flowchart gives no sign; above is assumed)"
                    } else {
                        ""
                    }
                ),
                to,
                self.slider_of(e),
            );
            conds.push(format!("{r} {} {thr}", if below { "<" } else { ">" }));
        }
        conds
    }
}

// ---- the sequence ------------------------------------------------------------------------------

/// The steps in the order they run: the sequence's edges without the ones that lead back to an
/// earlier step, sorted so each step comes after the steps that lead to it; steps that could
/// go in either order go in the order they are drawn.
fn sequence(
    steps: &[Step],
    prio: &[(f64, f64, u64)],
    edges: &[(usize, usize, EdgeKind)],
) -> (Vec<usize>, Vec<(usize, usize, EdgeKind)>) {
    let n = steps.len();
    let by_prio = |v: &mut Vec<usize>| {
        v.sort_by(|a, b| {
            prio[*a]
                .partial_cmp(&prio[*b])
                .unwrap_or(std::cmp::Ordering::Equal)
        });
    };
    let mut adj: Vec<Vec<(usize, usize)>> = vec![Vec::new(); n];
    for (k, (a, b, _)) in edges.iter().enumerate() {
        adj[*a].push((*b, k));
    }
    for a in adj.iter_mut() {
        a.sort_by(|x, y| {
            prio[x.0]
                .partial_cmp(&prio[y.0])
                .unwrap_or(std::cmp::Ordering::Equal)
        });
    }
    let has_parent: BTreeSet<usize> = edges.iter().map(|(_, b, _)| *b).collect();
    let mut roots: Vec<usize> = (0..n).filter(|i| !has_parent.contains(i)).collect();
    by_prio(&mut roots);
    let mut all: Vec<usize> = (0..n).collect();
    by_prio(&mut all);
    roots.extend(all);
    // Edges back to a step on the current path close a loop; the loop is the next time step.
    let mut state = vec![0u8; n];
    let mut back: BTreeSet<usize> = BTreeSet::new();
    fn dfs(u: usize, adj: &[Vec<(usize, usize)>], state: &mut [u8], back: &mut BTreeSet<usize>) {
        state[u] = 1;
        for &(v, k) in &adj[u] {
            match state[v] {
                1 => {
                    back.insert(k);
                }
                0 => dfs(v, adj, state, back),
                _ => {}
            }
        }
        state[u] = 2;
    }
    for r in roots {
        if state[r] == 0 {
            dfs(r, &adj, &mut state, &mut back);
        }
    }
    let dag: Vec<(usize, usize, EdgeKind)> = edges
        .iter()
        .enumerate()
        .filter(|(k, _)| !back.contains(k))
        .map(|(_, e)| *e)
        .collect();
    let mut indegree = vec![0usize; n];
    for (_, b, _) in &dag {
        indegree[*b] += 1;
    }
    let mut ready: Vec<usize> = (0..n).filter(|i| indegree[*i] == 0).collect();
    let mut order = Vec::with_capacity(n);
    while !ready.is_empty() {
        by_prio(&mut ready);
        let u = ready.remove(0);
        order.push(u);
        for (a, b, _) in &dag {
            if *a == u {
                indegree[*b] -= 1;
                if indegree[*b] == 0 {
                    ready.push(*b);
                }
            }
        }
    }
    (order, dag)
}

fn reach(starts: &[usize], dag: &[(usize, usize, EdgeKind)]) -> BTreeSet<usize> {
    let mut seen: BTreeSet<usize> = BTreeSet::new();
    let mut stack: Vec<usize> = starts.to_vec();
    while let Some(u) = stack.pop() {
        if seen.insert(u) {
            stack.extend(dag.iter().filter(|(a, _, _)| *a == u).map(|(_, b, _)| *b));
        }
    }
    seen
}

/// The statements for the steps in `set`, in `order`: a decision holds the steps only its yes
/// path reaches and the steps only its no path reaches; the steps both reach, and the ones it
/// leads to directly, come after it.
fn nest(
    set: &BTreeSet<usize>,
    order: &[usize],
    steps: &[Step],
    dag: &[(usize, usize, EdgeKind)],
) -> Vec<Stmt> {
    let mut out = Vec::new();
    let mut done: BTreeSet<usize> = BTreeSet::new();
    for &u in order {
        if !set.contains(&u) || !done.insert(u) {
            continue;
        }
        if !steps[u].decision {
            out.push(Stmt::Step(u));
            continue;
        }
        if !steps[u].outcomes.is_empty() {
            out.push(choose(u, set, order, steps, dag, &mut done));
            continue;
        }
        let kids = |k: EdgeKind| -> Vec<usize> {
            dag.iter()
                .filter(|(a, _, kind)| *a == u && *kind == k)
                .map(|(_, b, _)| *b)
                .collect()
        };
        let y = reach(&kids(EdgeKind::Yes), dag);
        let n = reach(&kids(EdgeKind::No), dag);
        let after = reach(&kids(EdgeKind::LeadsTo), dag);
        let join: BTreeSet<usize> = after
            .union(&y.intersection(&n).copied().collect())
            .copied()
            .collect();
        let only = |r: &BTreeSet<usize>| -> BTreeSet<usize> {
            r.iter()
                .filter(|i| set.contains(i) && !join.contains(i) && !done.contains(i))
                .copied()
                .collect()
        };
        let (ry, rn) = (only(&y), only(&n));
        let rn: BTreeSet<usize> = rn.difference(&ry).copied().collect();
        done.extend(ry.iter().chain(rn.iter()).copied());
        out.push(Stmt::If {
            decision: u,
            yes: nest(&ry, order, steps, dag),
            no: nest(&rn, order, steps, dag),
        });
    }
    out
}

/// A decision with outcomes, as [`nest`] makes an `if`: each outcome holds the steps only its
/// path reaches; the steps two of them reach, and the ones the decision leads to directly,
/// come after it.
fn choose(
    u: usize,
    set: &BTreeSet<usize>,
    order: &[usize],
    steps: &[Step],
    dag: &[(usize, usize, EdgeKind)],
    done: &mut BTreeSet<usize>,
) -> Stmt {
    let paths: Vec<BTreeSet<usize>> = steps[u]
        .outcomes
        .iter()
        .map(|(_, t)| {
            if dag.contains(&(u, *t, EdgeKind::Outcome)) {
                reach(&[*t], dag)
            } else {
                BTreeSet::new()
            }
        })
        .collect();
    let after: Vec<usize> = dag
        .iter()
        .filter(|(a, _, k)| *a == u && *k == EdgeKind::LeadsTo)
        .map(|(_, b, _)| *b)
        .collect();
    let mut join = reach(&after, dag);
    for (i, p) in paths.iter().enumerate() {
        for q in &paths[i + 1..] {
            join.extend(p.intersection(q).copied());
        }
    }
    let mut branches = Vec::new();
    for ((label, _), p) in steps[u].outcomes.iter().zip(&paths) {
        let only: BTreeSet<usize> = p
            .iter()
            .filter(|i| set.contains(i) && !join.contains(i) && !done.contains(i))
            .copied()
            .collect();
        done.extend(only.iter().copied());
        branches.push((label.clone(), nest(&only, order, steps, dag)));
    }
    Stmt::Choose {
        decision: u,
        branches,
    }
}

/// The steps a list of statements runs, decisions and the steps in their branches included.
fn steps_in(stmts: &[Stmt], out: &mut BTreeSet<usize>) {
    for s in stmts {
        match s {
            Stmt::Step(i) => {
                out.insert(*i);
            }
            Stmt::If { decision, yes, no } => {
                out.insert(*decision);
                steps_in(yes, out);
                steps_in(no, out);
            }
            Stmt::Choose { decision, branches } => {
                out.insert(*decision);
                for (_, b) in branches {
                    steps_in(b, out);
                }
            }
        }
    }
}

impl Chart<'_> {
    fn owner_of(&self, s: &Stmt) -> Ctx {
        match s {
            Stmt::Step(i) | Stmt::If { decision: i, .. } | Stmt::Choose { decision: i, .. } => {
                self.steps[*i].owner
            }
        }
    }

    /// The lines of `stmts`, running as `here`.
    fn emit(&self, stmts: &[Stmt], here: Ctx, indent: &str, out: &mut Vec<String>) {
        for s in stmts {
            match s {
                Stmt::Step(i) => out.push(format!("{indent}{}", self.call(*i, here))),
                Stmt::Choose { decision, branches } => {
                    let d = &self.steps[*decision];
                    let (ctx, ind) = if d.owner != here && d.owner != Ctx::Observer {
                        out.push(format!("{indent}ask {} [", self.plural(d.owner)));
                        (d.owner, format!("{indent}  "))
                    } else {
                        (here, indent.to_owned())
                    };
                    let inner = format!("{ind}  ");
                    // A variable is tested as it is; a reporter's answer once, so every
                    // outcome is tested against the same answer.
                    let value = if d.code.as_deref().is_some_and(|c| c.starts_with("var:")) {
                        d.name.clone()
                    } else {
                        let v = format!("the-{}", d.name);
                        out.push(format!("{ind}let {v} {}", d.name));
                        v
                    };
                    let mut any = false;
                    for (label, body) in branches.iter().filter(|(_, b)| !b.is_empty()) {
                        any = true;
                        out.push(format!("{ind}if {value} = \"{label}\" ["));
                        self.emit(body, ctx, &inner, out);
                        out.push(format!("{ind}]"));
                    }
                    if !any && let Some((label, _)) = branches.first() {
                        out.push(format!("{ind}if {value} = \"{label}\" ["));
                        out.push(format!(
                            "{inner}{TODO} what happens when the answer to \"{}\" is \"{label}\"",
                            d.label
                        ));
                        out.push(format!("{ind}]"));
                    }
                    if ctx != here {
                        out.push(format!("{indent}]"));
                    }
                }
                Stmt::If { decision, yes, no } => {
                    let d = &self.steps[*decision];
                    let (ctx, ind) = if d.owner != here && d.owner != Ctx::Observer {
                        out.push(format!("{indent}ask {} [", self.plural(d.owner)));
                        (d.owner, format!("{indent}  "))
                    } else {
                        (here, indent.to_owned())
                    };
                    let inner = format!("{ind}  ");
                    match (yes.is_empty(), no.is_empty()) {
                        (false, false) => {
                            out.push(format!("{ind}ifelse {} [", d.name));
                            self.emit(yes, ctx, &inner, out);
                            out.push(format!("{ind}] ["));
                            self.emit(no, ctx, &inner, out);
                            out.push(format!("{ind}]"));
                        }
                        (false, true) => {
                            out.push(format!("{ind}if {} [", d.name));
                            self.emit(yes, ctx, &inner, out);
                            out.push(format!("{ind}]"));
                        }
                        (true, false) => {
                            out.push(format!("{ind}if not {} [", d.name));
                            self.emit(no, ctx, &inner, out);
                            out.push(format!("{ind}]"));
                        }
                        (true, true) => {
                            out.push(format!("{ind}if {} [", d.name));
                            out.push(format!(
                                "{inner}{TODO} what happens when the answer to \"{}\" is yes",
                                d.label
                            ));
                            out.push(format!("{ind}]"));
                        }
                    }
                    if ctx != here {
                        out.push(format!("{indent}]"));
                    }
                }
            }
        }
    }
}

/// The verb for an influence's sign.
fn verb(sign: Option<Sign>) -> &'static str {
    match sign {
        Some(Sign::Plus) => "raises",
        Some(Sign::Minus) => "lowers",
        None => "influences",
    }
}

/// Names quoted and joined: `"Fish stock" and "Storminess"`.
fn quoted(labels: &[&str]) -> String {
    let q: Vec<String> = labels.iter().map(|l| format!("\"{l}\"")).collect();
    match q.len() {
        0 => String::new(),
        1 => q[0].clone(),
        n => format!("{} and {}", q[..n - 1].join(", "), q[n - 1]),
    }
}

// ---- the build -----------------------------------------------------------------------------------

/// What the chart in `f` adds to `model`. `reserved` says whether a name is NetLogo's
/// (a primitive or keyword), so no block gets it. Errors say why nothing can be built.
pub fn build(
    model: &Nlogox,
    f: &FlowFile,
    reserved: &dyn Fn(&str) -> bool,
) -> Result<Built, String> {
    let code = model.code().map_err(|e| e.to_string())?;
    let d = super::diagram(model, &[], None);
    let settings = f.chart.clone().unwrap_or_default();
    let structure = structure_of([code.as_str()]);
    let r = Reading::new(f, &d, &structure)?;
    let mut namer = r.namer(reserved);

    // Agent types: those in the chart, then those in the code that own something in it.
    let mut owners = r.agent_types(&mut namer);
    // States.
    let (states, state_of) = r.states(&mut owners, &mut namer);
    // Processes and decisions.
    let (steps, step_of, prio) = r.steps(&settings, &mut owners, &mut namer);
    let concept_ids: BTreeSet<&str> = r.blocks.iter().map(|p| p.id.as_str()).collect();
    let mut chart = Chart {
        unit: settings.time_unit.trim().to_owned(),
        edges: f
            .planned_edges
            .iter()
            .filter(|e| {
                concept_ids.contains(e.from.as_str()) && concept_ids.contains(e.to.as_str())
            })
            .collect(),
        agents: owners.agents,
        states,
        steps,
        state_of,
        step_of,
        rate_sliders: settings.rate_sliders,
    };

    // Sliders the chart marks: how many of each new agent type, and what states start at.
    r.mark_sliders(&mut chart, &mut namer);
    let chart = chart;

    // The sequence.
    let (order, top) = chart.run_order(&prio);
    let mut w = Writing {
        chart: &chart,
        namer,
        values: Values::default(),
        summary: Vec::new(),
        kept: BTreeSet::new(),
    };

    // Procedures of processes.
    let mut procs = w.process_procedures();

    // Reporters of decisions.
    w.decision_reporters(&mut procs);

    // States that act on states. A state that no process changes is worked out from them each
    // time step; when a process changes it too, the chart doesn't say how the two combine.
    let derived = w.derived_states();

    // `go`, and a procedure for each agent type's part of a time step.
    let c = Code::read(&code);
    let has_setup = c.proc("SETUP").is_some();
    let has_go = c.proc("GO").is_some();
    let (go_lines, year_procs) = w.go(has_go, &order, &top, derived);
    let Writing {
        values,
        mut summary,
        kept,
        ..
    } = w;

    // `setup`.
    let fixed: Vec<&Value> = values.0.iter().filter(|v| v.slider.is_none()).collect();
    let setup_lines = setup_lines_of(&chart, &fixed);

    // What there is to add.
    let new_agents: Vec<&AgentType> = chart.agents.iter().filter(|a| a.new).collect();
    let new_states: Vec<&State> = chart.states.iter().filter(|s| s.new).collect();
    let new_steps = chart.steps.iter().filter(|s| s.new).count();
    if new_agents.is_empty() && new_states.is_empty() && new_steps == 0 && has_setup && has_go {
        return Err("Everything in the concept chart already has code.".into());
    }

    // Declarations, through the generator. Sliders and switches aren't declared:
    // the widget defines the name.
    let decls = declarations(&chart, &new_agents, &new_states, &fixed);
    let g = if decls.is_empty() {
        None
    } else {
        Some(generate::generate(&code, &d, &decls)?)
    };
    let mut ins: Vec<(usize, String)> = g
        .as_ref()
        .map(|g| {
            g.insertions
                .iter()
                .map(|i| (i.at, i.text.clone()))
                .collect()
        })
        .unwrap_or_default();

    // Lines into `setup` and `go` when they are in the code; new procedures at the end.
    let place = InCode { code: &code, c: &c };
    let mut tail = place.add_lines(&chart, &setup_lines, &go_lines, &mut ins, &mut summary);
    tail.extend(year_procs);
    tail.extend(procs);
    let (out, ordered) = with_insertions(&code, ins, &tail);

    // Widgets for the drawer: sliders and switches the chart marks, a monitor of each new agent
    // type and decision, and a plot of each new state and decision.
    let widgets = model.typed_widgets();
    let (made, tick_label) = chart_widgets(&chart, &widgets, &values);

    // Bindings.
    let bindings = bindings_of(&chart);
    let mut lead = lead_lines(&chart, &new_agents, &new_states, &fixed, summary, &kept);
    note_drawer(&made, &widgets, &mut lead);
    let todos = out.matches(TODO).count();
    if todos > 0 {
        lead.push(format!(
            "{todos} line{} marked \"TODO (fill in)\" for what the flowchart doesn't say",
            if todos == 1 { "" } else { "s" }
        ));
    }
    let insertions = ordered
        .into_iter()
        .map(|(at, _, text)| Insertion { at, text })
        .collect();
    Ok(Built {
        code: out,
        insertions,
        widgets: made,
        tick_label,
        bindings,
        summary: lead,
        todos,
    })
}

/// Where a step is in the chart: along its direction, across it, and the number of its
/// block; the steps run in this order where the sequence edges don't say.
type Prio = (f64, f64, u64);

/// What the build reads: the chart, the model's diagram and the structure of its code, the
/// ids of the blocks bound to code, and the chart's concept blocks (notes aside) in the order
/// they were made.
struct Reading<'a> {
    f: &'a FlowFile,
    d: &'a Diagram,
    structure: &'a Structure,
    bound: BTreeSet<&'a str>,
    blocks: Vec<&'a PlannedBlock>,
}

impl<'a> Reading<'a> {
    /// The blocks bound to code, and the concept blocks in the order they were made. Errors
    /// when the chart has none.
    fn new(
        f: &'a FlowFile,
        d: &'a Diagram,
        structure: &'a Structure,
    ) -> Result<Reading<'a>, String> {
        let bound: BTreeSet<&str> = d
            .blocks
            .iter()
            .filter(|b| b.state == BlockState::Bound)
            .map(|b| b.id.as_str())
            .collect();
        let mut blocks: Vec<&PlannedBlock> = f
            .planned
            .iter()
            .filter(|p| concept::is_concept(&p.id))
            .filter(|p| ConceptKind::of(p.kind, p.role).is_some_and(|k| k != ConceptKind::Note))
            .collect();
        if blocks.is_empty() {
            return Err("The Flowchart has no concept chart to build code from.".into());
        }
        blocks.sort_by_key(|p| id_number(&p.id));
        Ok(Reading {
            f,
            d,
            structure,
            bound,
            blocks,
        })
    }

    /// Takes names for the build: the names of the bound blocks, the breeds in the code, and
    /// `setup` and `go` are taken.
    fn namer<'n>(&self, reserved: &'n dyn Fn(&str) -> bool) -> Namer<'n> {
        let d = self.d;
        let structure = self.structure;
        let mut namer = Namer {
            taken: d
                .blocks
                .iter()
                .filter(|b| b.state == BlockState::Bound)
                .filter(|b| {
                    !matches!(
                        b.kind,
                        BlockKind::Metric
                            | BlockKind::Data
                            | BlockKind::Decision
                            | BlockKind::Analysis
                    )
                })
                .map(|b| b.name.to_ascii_uppercase())
                .collect(),
            reserved,
        };
        for b in &structure.breeds {
            namer.reserve_breed(
                &b.name.to_lowercase(),
                &b.singular.clone().unwrap_or_default().to_lowercase(),
            );
        }
        for n in ["setup", "go"] {
            namer.reserve(n);
        }
        namer
    }

    /// The code a block was built into, while that code is in the model.
    fn built(&self, p: &PlannedBlock) -> Option<String> {
        p.code
            .clone()
            .filter(|c| self.bound.contains(c.as_str()))
            .or_else(|| {
                let parts = self.f.parts.get(&p.id)?;
                parts
                    .iter()
                    .find(|c| self.bound.contains(c.as_str()))
                    .cloned()
            })
    }

    /// The agent types: those in the chart, then those planned with Add, not yet in the code,
    /// that own chart blocks.
    fn agent_types(&self, namer: &mut Namer) -> Owners {
        let f = self.f;
        let bound = &self.bound;
        let blocks = &self.blocks;
        let structure = self.structure;
        let mut agents: Vec<AgentType> = Vec::new();
        let mut agent_of: HashMap<String, usize> = HashMap::new();
        let mut same_as: HashMap<String, &'static str> = HashMap::new();
        for p in blocks.iter().filter(|p| kind_of(p) == ConceptKind::Agent) {
            if self.built(p).is_none()
                && let Some(fixed) = concept::fixed_owner_named(&p.name)
            {
                same_as.insert(p.id.clone(), fixed);
                continue;
            }
            // An agent type with the name of a breed in the code is that breed.
            let same_name = format!("agent:{}", name_from(&p.name).to_ascii_uppercase());
            let existing = bound.contains(same_name.as_str()).then_some(same_name);
            let (plural, singular, new) = match self.built(p).or(existing) {
                Some(c) => {
                    let plural = last_part(&c);
                    let singular = structure
                        .breeds
                        .iter()
                        .find(|b| b.name.eq_ignore_ascii_case(&plural))
                        .and_then(|b| b.singular.clone())
                        .map(|s| s.to_lowercase())
                        .unwrap_or_else(|| singular_of(&plural));
                    (plural, singular, false)
                }
                None => {
                    let plural = namer.take(&name_from(&p.name));
                    let wanted = p
                        .detail
                        .as_deref()
                        .map(name_from)
                        .filter(|s| !s.is_empty())
                        .unwrap_or_else(|| singular_of(&plural));
                    let singular = namer.take(&wanted);
                    namer.reserve_breed(&plural, &singular);
                    (plural, singular, true)
                }
            };
            let stated = start_value(p.description.as_deref().unwrap_or("")).filter(|v| *v >= 0.0);
            agent_of.insert(p.id.clone(), agents.len());
            agents.push(AgentType {
                concept: Some(p.id.clone()),
                label: p.name.clone(),
                plural,
                singular,
                new,
                start: stated.unwrap_or(AGENTS).round(),
                stated: stated.is_some(),
                count: None,
                marked: p.slider,
            });
        }
        // An agent type planned with Add, not yet in the code, that owns chart blocks is built
        // with them.
        let owners: BTreeSet<&str> = blocks.iter().filter_map(|p| p.owner.as_deref()).collect();
        for p in f.planned.iter().filter(|p| {
            !concept::is_concept(&p.id)
                && p.kind == BlockKind::Agent
                && owners.contains(p.id.as_str())
                && !bound.contains(p.id.as_str())
        }) {
            let plural = namer.take(&name_from(&p.name));
            let wanted = p
                .detail
                .as_deref()
                .map(name_from)
                .filter(|s| !s.is_empty())
                .unwrap_or_else(|| singular_of(&plural));
            let singular = namer.take(&wanted);
            namer.reserve_breed(&plural, &singular);
            agent_of.insert(p.id.clone(), agents.len());
            agents.push(AgentType {
                concept: None,
                label: p.name.clone(),
                plural,
                singular,
                new: true,
                start: AGENTS,
                stated: false,
                count: None,
                marked: false,
            });
        }
        Owners {
            agents,
            agent_of,
            same_as,
        }
    }

    /// The states, each with its owner and the name it takes in the code.
    fn states(
        &self,
        owners: &mut Owners,
        namer: &mut Namer,
    ) -> (Vec<State>, HashMap<&'a str, usize>) {
        let bound = &self.bound;
        let blocks = &self.blocks;
        let mut states: Vec<State> = Vec::new();
        let mut state_of: HashMap<&str, usize> = HashMap::new();
        for p in blocks.iter().filter(|p| kind_of(p) == ConceptKind::State) {
            let owner = owners.ctx_of(p.owner.as_deref(), self);
            // A state with the name of a variable its owner has already is that variable, or for
            // the world a slider's global.
            let base = name_from(&p.name);
            let key = match owner {
                Ctx::Observer => "OBSERVER".to_owned(),
                Ctx::Patches => "PATCHES".to_owned(),
                Ctx::Agents(i) => owners.agents[i].plural.to_ascii_uppercase(),
            };
            let up = base.to_ascii_uppercase();
            let existing = bound.contains(format!("var:{key}:{up}").as_str())
                || (owner == Ctx::Observer && bound.contains(format!("param:{up}").as_str()));
            let (name, new) = match self.built(p) {
                Some(c) => (last_part(&c), false),
                None if existing => (base, false),
                None => (namer.take(&base), true),
            };
            let desc = p.description.as_deref().unwrap_or("");
            let truth = name.ends_with('?');
            let range = range_of(desc).filter(|_| !truth);
            state_of.insert(p.id.as_str(), states.len());
            states.push(State {
                concept: p.id.clone(),
                label: p.name.clone(),
                truth,
                name,
                owner,
                start: start_value(desc).map(|v| inside(v, range)),
                start_truth: start_truth(desc),
                range,
                marked: p.slider,
                slider: None,
                switch: None,
                new,
            });
        }
        (states, state_of)
    }

    /// The processes and decisions, each with its owner and the name it takes in the code, and
    /// where each is in the chart, along its direction, to order them by.
    fn steps(
        &self,
        settings: &ChartSettings,
        owners: &mut Owners,
        namer: &mut Namer,
    ) -> (Vec<Step>, HashMap<&'a str, usize>, Vec<Prio>) {
        let f = self.f;
        let blocks = &self.blocks;
        let mut steps: Vec<Step> = Vec::new();
        let mut step_of: HashMap<&str, usize> = HashMap::new();
        let mut prio: Vec<(f64, f64, u64)> = Vec::new();
        for p in blocks.iter().filter(|p| {
            matches!(
                kind_of(p),
                ConceptKind::Natural | ConceptKind::Social | ConceptKind::Decision
            )
        }) {
            let decision = kind_of(p) == ConceptKind::Decision;
            // A decision with outcomes reports its answer, a string, so its name is no question.
            let choice = decision && !concept::outcomes(f, &p.id).is_empty();
            let owner = owners.ctx_of(p.owner.as_deref(), self);
            let (name, new) = match self.built(p) {
                Some(c) => (last_part(&c), false),
                None => {
                    let mut base = name_from(&p.name);
                    if choice {
                        base = base.trim_end_matches('?').to_owned();
                    } else if decision && !base.ends_with('?') {
                        base.push('?');
                    }
                    if !decision {
                        base = base.trim_end_matches('?').to_owned();
                    }
                    (namer.take(&base), true)
                }
            };
            let (x, y) = (
                f.blocks.get(&p.id).and_then(|s| s.x).unwrap_or(p.x),
                f.blocks.get(&p.id).and_then(|s| s.y).unwrap_or(p.y),
            );
            prio.push(match settings.direction {
                Direction::Down => (y, x, id_number(&p.id)),
                Direction::Right => (x, y, id_number(&p.id)),
            });
            step_of.insert(p.id.as_str(), steps.len());
            steps.push(Step {
                concept: p.id.clone(),
                label: p.name.clone(),
                name,
                decision,
                outcomes: Vec::new(),
                code: self.built(p),
                role: p.role,
                owner,
                description: p.description.clone(),
                random: !decision && p.conventions.contains(&Convention::Random),
                new,
            });
        }
        for st in steps.iter_mut().filter(|s| s.decision) {
            st.outcomes = concept::outcomes(f, &st.concept)
                .into_iter()
                .filter_map(|(l, to)| Some((l.to_owned(), *step_of.get(to)?)))
                .collect();
        }
        (steps, step_of, prio)
    }

    /// Sliders the chart marks: how many of each new agent type, and what states start at.
    fn mark_sliders(&self, chart: &mut Chart, namer: &mut Namer) {
        let blocks = &self.blocks;
        for a in chart.agents.iter_mut().filter(|a| a.new && a.marked) {
            let desc = blocks
                .iter()
                .find(|p| Some(&p.id) == a.concept.as_ref())
                .and_then(|p| p.description.clone())
                .unwrap_or_default();
            a.count = Some(Slider::new(
                namer.take(&format!("initial-number-{}", a.plural)),
                a.start,
                range_of(&desc),
                true,
            ));
        }
        for s in chart.states.iter_mut().filter(|s| s.new && s.marked) {
            let name = namer.take(&format!("initial-{}", s.name));
            if s.truth {
                s.switch = Some(name);
            } else {
                let v = s.start.unwrap_or(s.rest());
                s.slider = Some(Slider::new(
                    name,
                    v,
                    s.range,
                    v.fract() == 0.0 && v.abs() >= 10.0,
                ));
            }
        }
    }
}

/// The agent types the chart's blocks belong to, as the build finds them.
struct Owners {
    agents: Vec<AgentType>,
    /// The agent type of each block id.
    agent_of: HashMap<String, usize>,
    /// An agent type named for the patches or the observer ("patches", "globals", "the
    /// world") stands for NetLogo's own, not a new breed, unless it was already built into one.
    same_as: HashMap<String, &'static str>,
}

impl Owners {
    /// What an owner in the chart runs as. An agent type of the code that isn't one yet is
    /// added; an owner that is neither in the chart nor in the code is the world.
    fn ctx_of(&mut self, owner: Option<&str>, r: &Reading) -> Ctx {
        let Owners {
            agents,
            agent_of,
            same_as,
        } = self;
        let d = r.d;
        let structure = r.structure;
        let owner = owner.map(|o| same_as.get(o).copied().unwrap_or(o));
        match owner {
            None | Some("agent:OBSERVER") => Ctx::Observer,
            Some("agent:PATCHES") => Ctx::Patches,
            Some(o) => {
                if let Some(&i) = agent_of.get(o) {
                    return Ctx::Agents(i);
                }
                match d.blocks.iter().find(|b| {
                    b.id == o && b.kind == BlockKind::Agent && b.state == BlockState::Bound
                }) {
                    Some(b) => {
                        let plural = b.name.to_lowercase();
                        let singular = match b.id.as_str() {
                            "agent:TURTLES" => "turtle".to_owned(),
                            "agent:LINKS" => "link".to_owned(),
                            _ => structure
                                .breeds
                                .iter()
                                .find(|x| x.name.eq_ignore_ascii_case(&plural))
                                .and_then(|x| x.singular.clone())
                                .map(|s| s.to_lowercase())
                                .unwrap_or_else(|| singular_of(&plural)),
                        };
                        agent_of.insert(o.to_owned(), agents.len());
                        agents.push(AgentType {
                            concept: None,
                            label: b.name.clone(),
                            plural,
                            singular,
                            new: false,
                            start: AGENTS,
                            stated: false,
                            count: None,
                            marked: false,
                        });
                        Ctx::Agents(agents.len() - 1)
                    }
                    // An owner that is neither in the chart nor in the code: the world.
                    None => Ctx::Observer,
                }
            }
        }
    }
}

impl Chart<'_> {
    /// The processes, not decisions, that change state `s`.
    fn changes(&self, s: usize) -> BTreeSet<usize> {
        self.edges
            .iter()
            .filter(|e| e.kind == EdgeKind::Influences && e.to == self.states[s].concept)
            .filter_map(|e| self.step_of.get(e.from.as_str()).copied())
            .filter(|j| !self.steps[*j].decision)
            .collect()
    }

    /// The id of the agent type code running as `c` belongs to.
    fn owner_id(&self, c: Ctx) -> String {
        match c {
            Ctx::Observer => "agent:OBSERVER".to_owned(),
            Ctx::Patches => "agent:PATCHES".to_owned(),
            Ctx::Agents(i) => format!("agent:{}", self.agents[i].plural.to_ascii_uppercase()),
        }
    }

    /// The order the steps run in, as `prio` and the sequence edges have it, and the steps
    /// nested in the decisions and loops of that order.
    fn run_order(&self, prio: &[Prio]) -> (Vec<usize>, Vec<Stmt>) {
        let seq_edges: Vec<(usize, usize, EdgeKind)> = self
            .edges
            .iter()
            .filter(|e| concept::is_sequence(e.kind))
            .filter_map(|e| {
                Some((
                    *self.step_of.get(e.from.as_str())?,
                    *self.step_of.get(e.to.as_str())?,
                    e.kind,
                ))
            })
            .collect();
        let (order, dag) = sequence(&self.steps, prio, &seq_edges);
        let everything: BTreeSet<usize> = (0..self.steps.len()).collect();
        let top = nest(&everything, &order, &self.steps, &dag);
        (order, top)
    }
}

/// What the build writes as it goes: the names it takes, the values the code reads, what it
/// reports, and the states a `set` line keeps inside their range.
struct Writing<'c, 'n> {
    chart: &'c Chart<'c>,
    namer: Namer<'n>,
    values: Values,
    summary: Vec<String>,
    kept: BTreeSet<usize>,
}

/// The states worked out each time step from the states acting on them, in an order where a
/// state comes after those it reads, with their lines; and the lines for what the chart doesn't
/// say of the other states acting on states.
struct Derived {
    topo: Vec<usize>,
    derived_lines: HashMap<usize, Vec<String>>,
    state_todos: Vec<String>,
}

impl Writing<'_, '_> {
    /// A procedure for each new process.
    fn process_procedures(&mut self) -> Vec<String> {
        let chart = self.chart;
        let mut procs: Vec<String> = Vec::new();
        for st in &chart.steps {
            if st.decision || !st.new {
                continue;
            }
            let mut lines = vec![format!(
                "to {}{}",
                st.name,
                chart.runs_as(st.owner, "procedure")
            )];
            let what = match st.role {
                Some(Role::Natural) => "a natural process",
                _ => "a social process",
            };
            let random = if st.random {
                " that varies at random"
            } else {
                ""
            };
            lines.push(format!(
                "  ; \"{}\" in the flowchart: {what}{random}",
                st.label
            ));
            for l in st
                .description
                .as_deref()
                .unwrap_or("")
                .lines()
                .filter(|l| !l.trim().is_empty())
            {
                lines.push(format!("  ; {}", l.trim()));
            }
            let into = chart.incoming(&st.concept);
            let factors: Vec<usize> = into
                .iter()
                .filter(|(_, e)| e.sign != Some(Sign::Minus))
                .map(|(s, _)| *s)
                .collect();
            for (s, _) in into.iter().filter(|(_, e)| e.sign == Some(Sign::Minus)) {
                lines.push(format!(
                    "  {TODO} \"{}\" lowers \"{}\": how",
                    chart.states[*s].label, st.label
                ));
            }
            let targets: Vec<(usize, &PlannedEdge)> = chart
                .edges
                .iter()
                .filter(|e| e.kind == EdgeKind::Influences && e.from == st.concept)
                .filter_map(|e| Some((*chart.state_of.get(e.to.as_str())?, *e)))
                .collect();
            let numeric = targets
                .iter()
                .filter(|(t, _)| !chart.states[*t].truth)
                .count();
            let base = st.name.trim_end_matches('?');
            for (t, e) in &targets {
                let ts = &chart.states[*t];
                let sign = e.sign;
                let (here, ask) = chart.writer(ts.owner, st.owner);
                let named = |what: &str| {
                    if numeric == 1 || ts.truth {
                        format!("{base}-{what}")
                    } else {
                        format!("{base}-{}-{what}", ts.name.trim_end_matches('?'))
                    }
                };
                // Whether the line says how the sign is used; the random value in a range doesn't.
                let mut signed = true;
                let body = if ts.truth {
                    let to = if sign == Some(Sign::Minus) {
                        "false"
                    } else {
                        "true"
                    };
                    if st.random {
                        let chance = self.values.add(
                            &mut self.namer,
                            &if numeric == 0 && targets.len() == 1 {
                                format!("{base}-chance")
                            } else {
                                format!("{base}-{}-chance", ts.name.trim_end_matches('?'))
                            },
                            CHANCE,
                            Some((0.0, 1.0)),
                            format!(
                                "how often \"{}\" makes \"{}\" {to}, from 0 to 1",
                                st.label, ts.label
                            ),
                            &st.concept,
                            chart.slider_of(e),
                        );
                        format!("if random-float 1 < {chance} [ set {} {to} ]", ts.name)
                    } else {
                        format!("set {} {to}", ts.name)
                    }
                } else if let (true, Some(range)) = (st.random, ts.range) {
                    signed = false;
                    self.kept.insert(*t);
                    self.summary.push(format!(
                        "\"{}\" varies at random: \"{}\" takes a random value from {} to {} each \
                         {}",
                        st.label,
                        ts.label,
                        num(range.0),
                        num(range.1),
                        chart.unit
                    ));
                    format!(
                        "set {} {}  ; each {} a random value from {} to {}",
                        ts.name,
                        random_in(range),
                        chart.unit,
                        num(range.0),
                        num(range.1)
                    )
                } else {
                    let rate = self.values.add(
                        &mut self.namer,
                        &named("rate"),
                        RATE,
                        Some((0.0, 1.0)),
                        if st.random {
                            format!(
                                "the most \"{}\" {} \"{}\" in one {} (the amount is random)",
                                st.label,
                                verb(sign).replace("influences", "changes"),
                                ts.label,
                                chart.unit
                            )
                        } else {
                            format!(
                                "how much \"{}\" {} \"{}\"",
                                st.label,
                                verb(sign).replace("influences", "changes"),
                                ts.label
                            )
                        },
                        &st.concept,
                        chart.slider_of(e),
                    );
                    let fs: String = factors
                        .iter()
                        .map(|s| format!(" * {}", chart.factor(*s, here)))
                        .collect();
                    let op = if sign == Some(Sign::Minus) { "-" } else { "+" };
                    let amount = if st.random {
                        self.summary.push(format!(
                            "\"{}\" varies at random: it changes \"{}\" by a random amount up to its rate each {}",
                            st.label, ts.label, chart.unit
                        ));
                        if fs.is_empty() {
                            format!("random-float {rate}")
                        } else {
                            format!("random-float ({rate}{fs})")
                        }
                    } else {
                        format!("{rate}{fs}")
                    };
                    if ts.range.is_some() {
                        self.kept.insert(*t);
                    }
                    let n = &ts.name;
                    format!(
                        "set {n} {}",
                        within(&format!("{n} {op} {amount}"), ts.range)
                    )
                };
                let line = match ask {
                    Some(p) => format!("  ask {p} [ {body} ]"),
                    None => format!("  {body}"),
                };
                lines.push(if sign.is_none() && signed {
                    format!(
                        "{line}  {TODO} the flowchart doesn't say whether \"{}\" raises or lowers \"{}\"",
                        st.label, ts.label
                    )
                } else {
                    line
                });
            }
            for e in chart.edges.iter().filter(|e| {
                e.kind == EdgeKind::Influences
                    && e.from == st.concept
                    && !chart.state_of.contains_key(e.to.as_str())
            }) {
                let to = chart
                    .step_of
                    .get(e.to.as_str())
                    .map(|j| chart.steps[*j].label.clone())
                    .unwrap_or_default();
                lines.push(format!("  {TODO} how \"{}\" influences \"{to}\"", st.label));
            }
            if targets.is_empty() && lines.iter().all(|l| !l.contains(TODO)) {
                lines.push(format!("  {TODO} what \"{}\" does", st.label));
            }
            lines.push("end".into());
            procs.push(lines.join("\n"));
            self.summary.push(format!(
                "Added the procedure {} (\"{}\")",
                st.name, st.label
            ));
        }
        procs
    }

    /// A reporter for each new decision.
    fn decision_reporters(&mut self, procs: &mut Vec<String>) {
        let chart = self.chart;
        for st in chart.steps.iter().filter(|s| s.decision && s.new) {
            let mut lines = vec![format!(
                "to-report {}{}",
                st.name,
                chart.runs_as(st.owner, "reporter")
            )];
            let labels: Vec<String> = st
                .outcomes
                .iter()
                .map(|(l, _)| format!("\"{l}\""))
                .collect();
            lines.push(if labels.is_empty() {
                format!("  ; \"{}\" in the flowchart: a yes/no decision", st.label)
            } else {
                format!(
                    "  ; \"{}\" in the flowchart: a decision with the outcomes {}",
                    st.label,
                    labels.join(", ")
                )
            });
            for l in st
                .description
                .as_deref()
                .unwrap_or("")
                .lines()
                .filter(|l| !l.trim().is_empty())
            {
                lines.push(format!("  ; {}", l.trim()));
            }
            if !labels.is_empty() {
                let from = chart
                    .incoming(&st.concept)
                    .iter()
                    .map(|(s, _)| format!("\"{}\"", chart.states[*s].label))
                    .collect::<Vec<_>>();
                let from = if from.is_empty() {
                    String::new()
                } else {
                    format!(", from {}", from.join(" and "))
                };
                lines.push(format!(
                    "  report one-of [ {} ]  {TODO} which outcome of \"{}\" it is{from}",
                    labels.join(" "),
                    st.label
                ));
                lines.push("end".into());
                procs.push(lines.join("\n"));
                self.summary
                    .push(format!("Added the reporter {} (\"{}\")", st.name, st.label));
                continue;
            }
            let conds = chart.conditions(
                &st.concept,
                st.owner,
                &format!("\"{}\" is yes", st.label),
                &mut self.namer,
                &mut self.values,
            );
            if conds.is_empty() {
                lines.push(format!(
                    "  report random-float 1 < 0.5  {TODO} when the answer to \"{}\" is yes",
                    st.label
                ));
            } else {
                lines.push(format!("  report {}", conds.join(" and ")));
            }
            lines.push("end".into());
            procs.push(lines.join("\n"));
            self.summary
                .push(format!("Added the reporter {} (\"{}\")", st.name, st.label));
        }
    }

    /// The states worked out from the states acting on them, in order, with their lines; and
    /// what the chart doesn't say of the others.
    fn derived_states(&mut self) -> Derived {
        let chart = self.chart;
        let mut derived: Vec<usize> = Vec::new();
        let mut state_todos: Vec<String> = Vec::new();
        for (b, st) in chart.states.iter().enumerate() {
            let sources = chart.incoming(&st.concept);
            if sources.is_empty() {
                continue;
            }
            if st.new && chart.changes(b).is_empty() {
                derived.push(b);
                continue;
            }
            for (a, e) in sources {
                if !chart.states[a].new && !st.new {
                    continue;
                }
                state_todos.push(format!(
                    "  {TODO} \"{}\" {} \"{}\": how",
                    chart.states[a].label,
                    verb(e.sign),
                    st.label
                ));
            }
        }
        // In an order where a state comes after the derived states it reads; a loop among them
        // keeps the chart's order.
        let is_derived: BTreeSet<usize> = derived.iter().copied().collect();
        let mut topo: Vec<usize> = Vec::new();
        {
            let mut left = derived.clone();
            while !left.is_empty() {
                let next = left
                    .iter()
                    .position(|b| {
                        chart
                            .incoming(&chart.states[*b].concept)
                            .iter()
                            .all(|(a, _)| !is_derived.contains(a) || topo.contains(a) || a == b)
                    })
                    .unwrap_or(0);
                topo.push(left.remove(next));
            }
        }
        let mut derived_lines: HashMap<usize, Vec<String>> = HashMap::new();
        for &b in &topo {
            let s = &chart.states[b];
            let sources = chart.incoming(&s.concept);
            let labels: Vec<&str> = sources
                .iter()
                .map(|(a, _)| chart.states[*a].label.as_str())
                .collect();
            let (here, ask) = chart.writer(s.owner, Ctx::Observer);
            let stem = s.name.trim_end_matches('?');
            let mut unsigned: Vec<&str> = Vec::new();
            let body = if s.truth {
                let conds = chart.conditions(
                    &s.concept,
                    here,
                    &format!("\"{}\" is true", s.label),
                    &mut self.namer,
                    &mut self.values,
                );
                format!("set {} {}", s.name, conds.join(" and "))
            } else {
                // Values to start from: the state's starting value (else 1) as the base, and
                // coefficients that move it by a tenth of the base when a source is at its own
                // starting value, so the state starts near where it should.
                let base_value = s.start.unwrap_or(inside(1.0, s.range));
                let base = self.values.add(
                    &mut self.namer,
                    &format!("{stem}-base"),
                    base_value,
                    s.range,
                    format!("what \"{}\" is when the states acting on it are 0", s.label),
                    &s.concept,
                    chart.rate_sliders,
                );
                let mut expr = base;
                for (a, e) in &sources {
                    let src = &chart.states[*a];
                    let effect = match src.start {
                        Some(x) if base_value != 0.0 && x != 0.0 && !src.truth => {
                            clean(RATE * base_value.abs() / x.abs())
                        }
                        _ => RATE,
                    };
                    let coef = self.values.add(
                        &mut self.namer,
                        &format!("{stem}-{}-effect", src.name.trim_end_matches('?')),
                        effect,
                        None,
                        format!(
                            "how much \"{}\" {} \"{}\"",
                            src.label,
                            verb(e.sign).replace("influences", "changes"),
                            s.label
                        ),
                        &s.concept,
                        chart.slider_of(e),
                    );
                    let op = if e.sign == Some(Sign::Minus) {
                        "-"
                    } else {
                        "+"
                    };
                    expr.push_str(&format!(" {op} {coef} * {}", chart.factor(*a, here)));
                    if e.sign.is_none() {
                        unsigned.push(&src.label);
                    }
                }
                if s.range.is_some() {
                    self.kept.insert(b);
                }
                format!("set {} {}", s.name, within(&expr, s.range))
            };
            let mut line = match ask {
                Some(p) => format!("  ask {p} [ {body} ]"),
                None => format!("  {body}"),
            };
            if !unsigned.is_empty() {
                line.push_str(&format!(
                    "  {TODO} the flowchart doesn't say whether {} raises or lowers \"{}\"",
                    quoted(&unsigned),
                    s.label
                ));
            }
            derived_lines.insert(
                b,
                vec![
                    format!(
                        "  ; from the flowchart: \"{}\" follows {}",
                        s.label,
                        quoted(&labels)
                    ),
                    line,
                ],
            );
            self.summary.push(format!(
                "\"{}\" is worked out each {} from {}",
                s.label,
                chart.unit,
                quoted(&labels)
            ));
        }
        Derived {
            topo,
            derived_lines,
            state_todos,
        }
    }

    /// The lines of `go`, each derived state's line after what it reads; and a procedure for
    /// each agent type's part of a time step. When `go` is in the code, the lines say where the
    /// new steps go.
    fn go(
        &mut self,
        has_go: bool,
        order: &[usize],
        top: &[Stmt],
        derived: Derived,
    ) -> (Vec<String>, Vec<String>) {
        let chart = self.chart;
        let Derived {
            topo,
            derived_lines,
            state_todos,
        } = derived;
        let unit_name = name_from(&chart.unit);
        let unit_name = if unit_name.is_empty() {
            "step".to_owned()
        } else {
            unit_name
        };
        // The lines of `go`, in groups, each with the steps it runs.
        let mut groups: Vec<(Vec<String>, BTreeSet<usize>)> = Vec::new();
        let mut year_procs: Vec<String> = Vec::new();
        if !has_go {
            let mut i = 0;
            while i < top.len() {
                let owner = chart.owner_of(&top[i]);
                let mut j = i + 1;
                while j < top.len() && chart.owner_of(&top[j]) == owner {
                    j += 1;
                }
                let group = &top[i..j];
                let mut runs = BTreeSet::new();
                steps_in(group, &mut runs);
                let single = group.len() == 1 && matches!(group[0], Stmt::Step(_));
                let mut lines = Vec::new();
                if owner == Ctx::Observer || single {
                    chart.emit(group, Ctx::Observer, "  ", &mut lines);
                } else {
                    let who = match owner {
                        Ctx::Patches => "patch".to_owned(),
                        Ctx::Agents(a) => chart.agents[a].singular.clone(),
                        Ctx::Observer => unreachable!(),
                    };
                    let name = self.namer.take(&format!("{who}-{unit_name}"));
                    let mut body = vec![
                        format!("to {name}{}", chart.runs_as(owner, "procedure")),
                        format!(
                            "  ; what each {who} does in one {}, in the order of the flowchart",
                            chart.unit
                        ),
                    ];
                    chart.emit(group, owner, "  ", &mut body);
                    body.push("end".into());
                    year_procs.push(body.join("\n"));
                    lines.push(format!("  ask {} [ {name} ]", chart.plural(owner)));
                    self.summary.push(format!(
                        "Added the procedure {name}: what each {who} does in one {}",
                        chart.unit
                    ));
                }
                groups.push((lines, runs));
                i = j;
            }
        } else {
            // `go` is in the code already: say where the new steps go.
            let label_of = |u: usize| chart.steps[u].label.clone();
            let mut lines = Vec::new();
            for (k, &u) in order.iter().enumerate() {
                let st = &chart.steps[u];
                if !st.new {
                    continue;
                }
                let after = k
                    .checked_sub(1)
                    .map(|p| format!(", after \"{}\"", label_of(order[p])))
                    .unwrap_or_default();
                lines.push(if st.decision {
                    format!(
                        "  {TODO} use {} for \"{}\" where the flowchart puts it{after}",
                        st.name, st.label
                    )
                } else {
                    format!(
                        "  {TODO} run {} where the flowchart puts it{after}",
                        st.name
                    )
                });
            }
            groups.push((lines, BTreeSet::new()));
        }
        // A derived state's line goes after the group that last changes one of its sources, after
        // the derived states it reads, or else before `tick`.
        let end = groups.len();
        let mut at: HashMap<usize, usize> = HashMap::new();
        for &b in &topo {
            let mut after: Option<usize> = None;
            for (a, _) in chart.incoming(&chart.states[b].concept) {
                let by_steps = chart.changes(a);
                let g = groups
                    .iter()
                    .rposition(|(_, runs)| runs.iter().any(|j| by_steps.contains(j)));
                let g = match at.get(&a) {
                    Some(&p) if a != b => g.max(Some(p)),
                    _ => g,
                };
                after = after.max(g);
            }
            at.insert(b, after.unwrap_or(end));
        }
        let mut go_lines: Vec<String> = Vec::new();
        for g in 0..=end {
            if let Some((lines, _)) = groups.get(g) {
                go_lines.extend(lines.iter().cloned());
            }
            for b in topo.iter().filter(|b| at[*b] == g) {
                go_lines.extend(derived_lines[b].iter().cloned());
            }
        }
        go_lines.extend(state_todos);
        (go_lines, year_procs)
    }
}

/// The model's code and its procedures, to put lines into.
struct InCode<'a> {
    code: &'a str,
    c: &'a Code<'a>,
}

impl InCode<'_> {
    /// Puts `lines` into procedure `name` of the code, before its first `before` or else
    /// before its `end`, with the procedure's indent. False when the code has no such procedure.
    fn into(
        &self,
        name: &str,
        before: Option<&str>,
        lines: &[String],
        ins: &mut Vec<(usize, String)>,
    ) -> bool {
        let code = self.code;
        let c = self.c;
        let Some(p) = c.proc(name) else {
            return false;
        };
        if lines.is_empty() {
            return true;
        }
        let at = p
            .body
            .iter()
            .find(|(k, r)| {
                *k == SyntaxKind::IDENT
                    && before.is_some_and(|b| code[r.clone()].eq_ignore_ascii_case(b))
            })
            .map(|(_, r)| r.start)
            .or(p.end.as_ref().map(|e| e.start));
        let Some(at) = at else {
            return true;
        };
        let indent = p
            .body
            .first()
            .map(|(_, r)| indent_of(code, r.start))
            .filter(|i| !i.is_empty())
            .unwrap_or_else(|| "  ".into());
        let text: String = lines
            .iter()
            .map(|l| format!("{indent}{}\n", l.strip_prefix("  ").unwrap_or(l)))
            .collect();
        if starts_line(code, at) {
            ins.push((line_start(code, at), text));
        } else {
            ins.push((at, format!("\n{text}")));
        }
        true
    }

    /// Puts the lines of `setup` and `go` into them when they are in the code, and lines for
    /// the chart's new influences into the steps that have code; returns `setup` and `go` as
    /// new procedures when they aren't.
    fn add_lines(
        &self,
        chart: &Chart,
        setup_lines: &[String],
        go_lines: &[String],
        ins: &mut Vec<(usize, String)>,
        summary: &mut Vec<String>,
    ) -> Vec<String> {
        let mut tail: Vec<String> = Vec::new();
        if !self.into("SETUP", Some("reset-ticks"), setup_lines, ins) {
            let mut l = vec!["to setup".to_owned(), "  clear-all".to_owned()];
            l.extend(setup_lines.iter().cloned());
            l.push("  reset-ticks".into());
            l.push("end".into());
            tail.push(l.join("\n"));
            summary.push("Added setup".into());
        } else if !setup_lines.is_empty() {
            summary.push("Added lines to setup".into());
        }
        if !self.into("GO", Some("tick"), go_lines, ins) {
            let mut l = vec![
                "to go".to_owned(),
                format!("  ; one tick is one {}", chart.unit),
            ];
            if go_lines.is_empty() {
                l.push(format!("  {TODO} what happens in one {}", chart.unit));
            }
            l.extend(go_lines.iter().cloned());
            l.push("  tick".into());
            l.push("end".into());
            tail.push(l.join("\n"));
            summary.push(format!("Added go: one tick is one {}", chart.unit));
        } else if !go_lines.is_empty() {
            summary.push("Added lines to go".into());
        }
        // Influences the chart adds to steps that already have code.
        for st in chart.steps.iter().filter(|s| !s.new) {
            let mut lines = Vec::new();
            for e in chart
                .edges
                .iter()
                .filter(|e| e.kind == EdgeKind::Influences)
            {
                let (s, from_step) = if e.from == st.concept {
                    (chart.state_of.get(e.to.as_str()), true)
                } else if e.to == st.concept {
                    (chart.state_of.get(e.from.as_str()), false)
                } else {
                    continue;
                };
                let Some(&s) = s.filter(|s| chart.states[**s].new) else {
                    continue;
                };
                let (a, b) = if from_step {
                    (&st.label, &chart.states[s].label)
                } else {
                    (&chart.states[s].label, &st.label)
                };
                lines.push(format!("  {TODO} \"{a}\" {} \"{b}\": how", verb(e.sign)));
            }
            // In a reporter, before `report`, so the code can report early.
            let before = st.decision.then_some("report");
            if !lines.is_empty() && self.into(&st.name.to_ascii_uppercase(), before, &lines, ins) {
                summary.push(format!(
                    "Added lines to {} for the chart's new influences",
                    st.name
                ));
            }
        }
        tail
    }
}

/// The number of a concept block, from its id, to order the blocks by.
fn id_number(id: &str) -> u64 {
    id.strip_prefix(concept::PREFIX)
        .and_then(|n| n.parse().ok())
        .unwrap_or(u64::MAX)
}

/// The kind of a concept block.
fn kind_of(p: &PlannedBlock) -> ConceptKind {
    ConceptKind::of(p.kind, p.role).unwrap_or(ConceptKind::Note)
}

/// The last part of an id, the name in the code, in lower case.
fn last_part(id: &str) -> String {
    id.rsplit(':').next().unwrap_or(id).to_lowercase()
}

/// The lines of `setup`: the values the chart doesn't give, and what each new state starts
/// at, with the new agents made.
fn setup_lines_of(chart: &Chart, fixed: &[&Value]) -> Vec<String> {
    let mut setup_lines: Vec<String> = Vec::new();
    if !fixed.is_empty() {
        setup_lines
            .push("  ; values the flowchart doesn't give: change them to fit the system".into());
        for p in fixed {
            setup_lines.push(format!(
                "  set {} {}  ; from the flowchart: {}",
                p.name,
                num(p.value),
                p.comment
            ));
        }
    }
    let init = |s: &State| -> String {
        if s.truth {
            match (&s.switch, s.start_truth) {
                (Some(sw), _) => format!(
                    "set {} {sw}  ; from the flowchart: what \"{}\" starts as (a switch)",
                    s.name, s.label
                ),
                (None, Some(v)) => format!(
                    "set {} {v}  ; from the flowchart: what \"{}\" starts as",
                    s.name, s.label
                ),
                (None, None) => format!(
                    "set {} false  {TODO} what \"{}\" starts as",
                    s.name, s.label
                ),
            }
        } else {
            match (&s.slider, s.start) {
                (Some(sl), _) => format!(
                    "set {} {}  ; from the flowchart: what \"{}\" starts at (a slider)",
                    s.name, sl.name, s.label
                ),
                (None, Some(v)) => format!(
                    "set {} {}  ; from the flowchart: \"{}\" starts at {}",
                    s.name,
                    num(v),
                    s.label,
                    num(v)
                ),
                (None, None) => format!(
                    "set {} {}  {TODO} what \"{}\" starts at",
                    s.name,
                    num(s.rest()),
                    s.label
                ),
            }
        }
    };
    for s in chart
        .states
        .iter()
        .filter(|s| s.new && s.owner == Ctx::Observer)
    {
        setup_lines.push(format!("  {}", init(s)));
    }
    let patch_states: Vec<&State> = chart
        .states
        .iter()
        .filter(|s| s.new && s.owner == Ctx::Patches)
        .collect();
    if !patch_states.is_empty() {
        setup_lines.push("  ask patches [".into());
        for s in &patch_states {
            setup_lines.push(format!("    {}", init(s)));
        }
        setup_lines.push("  ]".into());
    }
    for (a, at) in chart.agents.iter().enumerate() {
        let own: Vec<&State> = chart
            .states
            .iter()
            .filter(|s| s.new && s.owner == Ctx::Agents(a))
            .collect();
        if at.new {
            let head = match &at.count {
                Some(sl) => format!(
                    "  create-{} {} [  ; from the flowchart: how many \"{}\" there are at the start (a slider)",
                    at.plural, sl.name, at.label
                ),
                None if at.stated => format!(
                    "  create-{} {} [  ; from the flowchart: how many \"{}\" there are at the start",
                    at.plural,
                    num(at.start),
                    at.label
                ),
                None => format!(
                    "  create-{} {} [  ; how many \"{}\" there are at the start: the flowchart doesn't say, so change it to fit the system",
                    at.plural,
                    num(at.start),
                    at.label
                ),
            };
            setup_lines.push(head);
            setup_lines.push("    setxy random-xcor random-ycor".into());
            for s in &own {
                setup_lines.push(format!("    {}", init(s)));
            }
            setup_lines.push("  ]".into());
        } else if !own.is_empty() {
            setup_lines.push(format!("  ask {} [", at.plural));
            for s in &own {
                setup_lines.push(format!("    {}", init(s)));
            }
            setup_lines.push("  ]".into());
        }
    }
    setup_lines
}

/// The declarations to add: the new breeds, the new states and the values set in `setup`.
/// Sliders and switches aren't declared: the widget defines the name.
fn declarations(
    chart: &Chart,
    new_agents: &[&AgentType],
    new_states: &[&State],
    fixed: &[&Value],
) -> Vec<Addition> {
    let mut decls: Vec<Addition> = Vec::new();
    for a in new_agents {
        decls.push(Addition::Agent {
            plural: a.plural.clone(),
            singular: a.singular.clone(),
        });
    }
    for s in new_states {
        decls.push(Addition::Variable {
            owner: chart.owner_id(s.owner),
            name: s.name.clone(),
        });
    }
    for p in fixed {
        decls.push(Addition::Variable {
            owner: "agent:OBSERVER".into(),
            name: p.name.clone(),
        });
    }
    decls
}

/// The code with the insertions made and `tail` at the end; with the insertions in order.
fn with_insertions(
    code: &str,
    mut ins: Vec<(usize, String)>,
    tail: &[String],
) -> (String, Vec<(usize, usize, String)>) {
    if !tail.is_empty() {
        let mut before = code.to_owned();
        let mut sorted = ins.clone();
        sorted.sort_by_key(|(at, _)| *at);
        for (at, text) in sorted.iter().rev() {
            before.insert_str(*at, text);
        }
        let lead = if before.is_empty() || before.ends_with("\n\n") {
            ""
        } else if before.ends_with('\n') {
            "\n"
        } else {
            "\n\n"
        };
        ins.push((code.len(), format!("{lead}{}\n", tail.join("\n\n"))));
    }
    // Stable: at the same offset, the declarations come first.
    let mut ordered: Vec<(usize, usize, String)> = ins
        .into_iter()
        .enumerate()
        .map(|(k, (at, t))| (at, k, t))
        .collect();
    ordered.sort_by_key(|(at, k, _)| (*at, *k));
    let mut out = String::with_capacity(code.len() + 2048);
    let mut prev = 0;
    for (at, _, text) in &ordered {
        out.push_str(&code[prev..*at]);
        out.push_str(text);
        prev = *at;
    }
    out.push_str(&code[prev..]);
    (out, ordered)
}

/// Widgets for the drawer: sliders and switches the chart marks, a monitor of each new agent
/// type and decision, and a plot of each new state and decision; and the View's tick
/// counter label, when it isn't the chart's time unit.
fn chart_widgets(
    chart: &Chart,
    widgets: &[Widget],
    values: &Values,
) -> (Vec<ChartWidget>, Option<String>) {
    let units = plural_of(&chart.unit);
    let mut made: Vec<ChartWidget> = Vec::new();
    for a in chart.agents.iter().filter(|a| a.new) {
        if let (Some(sl), Some(cid)) = (&a.count, &a.concept) {
            made.push(ChartWidget::slider(
                sl,
                cid,
                format!("how many \"{}\" there are at the start", a.label),
            ));
        }
    }
    for s in chart.states.iter().filter(|s| s.new) {
        if let Some(sl) = &s.slider {
            made.push(ChartWidget::slider(
                sl,
                &s.concept,
                format!("what \"{}\" starts at", s.label),
            ));
        }
        if let Some(sw) = &s.switch {
            made.push(ChartWidget {
                on: Some(s.start_truth.unwrap_or(false)),
                ..ChartWidget::new(
                    WidgetKind::Switch,
                    sw,
                    &s.concept,
                    format!("what \"{}\" starts as", s.label),
                )
            });
        }
    }
    for v in &values.0 {
        if let Some(sl) = &v.slider {
            made.push(ChartWidget::slider(sl, &v.concept, v.comment.clone()));
        }
    }
    for a in chart.agents.iter().filter(|a| a.new) {
        if let Some(cid) = &a.concept {
            made.push(ChartWidget {
                source: Some(format!("count {}", a.plural)),
                ..ChartWidget::new(
                    WidgetKind::Monitor,
                    &a.label,
                    cid,
                    format!("how many \"{}\" there are", a.label),
                )
            });
        }
    }
    // A decision with outcomes: how many deciders give its first answer (the world's answer
    // itself in a monitor).
    let first = |st: &Step| {
        st.outcomes
            .first()
            .map(|(l, _)| l.clone())
            .unwrap_or_default()
    };
    let yes_of = |st: &Step| match (st.owner, st.outcomes.is_empty()) {
        (Ctx::Observer, true) => format!("ifelse-value {} [ 1 ] [ 0 ]", st.name),
        (o, true) => format!("count {} with [ {} ]", chart.plural(o), st.name),
        (Ctx::Observer, false) => {
            format!("ifelse-value {} = \"{}\" [ 1 ] [ 0 ]", st.name, first(st))
        }
        (o, false) => format!(
            "count {} with [ {} = \"{}\" ]",
            chart.plural(o),
            st.name,
            first(st)
        ),
    };
    let who_says_yes = |st: &Step| match (st.owner, st.outcomes.is_empty()) {
        (Ctx::Observer, true) => "1 for yes, 0 for no".to_owned(),
        (o, true) => format!("{} answering yes", chart.plural(o)),
        (Ctx::Observer, false) => format!("1 for \"{}\", 0 for another", first(st)),
        (o, false) => format!("{} answering \"{}\"", chart.plural(o), first(st)),
    };
    for st in chart.steps.iter().filter(|s| s.decision && s.new) {
        made.push(ChartWidget {
            source: Some(yes_of(st)),
            ..ChartWidget::new(
                WidgetKind::Monitor,
                &if st.outcomes.is_empty() {
                    format!("{} (yes)", st.label)
                } else {
                    format!("{} ({})", st.label, first(st))
                },
                &st.concept,
                format!("the answers to \"{}\": {}", st.label, who_says_yes(st)),
            )
        });
    }
    let plots: BTreeSet<String> = widgets
        .iter()
        .filter(|w| matches!(w.data, WidgetData::Plot { .. }))
        .filter_map(|w| w.display.clone())
        .collect();
    for s in chart
        .states
        .iter()
        .filter(|s| s.new && !plots.contains(&s.label))
    {
        let r = chart.read(chart.state_of[s.concept.as_str()], Ctx::Observer);
        let pen = if s.truth {
            match s.owner {
                Ctx::Observer => format!("plot ifelse-value {} [ 1 ] [ 0 ]", s.name),
                o => format!("plot count {} with [ {} ]", chart.plural(o), s.name),
            }
        } else {
            format!("plot {r}")
        };
        made.push(ChartWidget::plot(
            &s.label,
            &s.concept,
            format!("\"{}\" over time", s.label),
            pen,
            &units,
            &s.label,
        ));
    }
    for st in chart
        .steps
        .iter()
        .filter(|s| s.decision && s.new && !plots.contains(&s.label))
    {
        made.push(ChartWidget::plot(
            &st.label,
            &st.concept,
            format!("the answers to \"{}\" over time", st.label),
            format!("plot {}", yes_of(st)),
            &units,
            &who_says_yes(st),
        ));
    }
    let tick_label = widgets.iter().find_map(|w| match &w.data {
        WidgetData::View {
            tick_counter_label, ..
        } if tick_counter_label.as_deref() != Some(units.as_str()) => Some(units.clone()),
        _ => None,
    });
    (made, tick_label)
}

/// What each concept block is bound to in the code.
fn bindings_of(chart: &Chart) -> Vec<Binding> {
    let mut bindings: Vec<Binding> = Vec::new();
    for a in &chart.agents {
        if let Some(cid) = &a.concept {
            bindings.push(Binding {
                concept: cid.clone(),
                code: format!("agent:{}", a.plural.to_ascii_uppercase()),
            });
        }
    }
    for s in &chart.states {
        bindings.push(Binding {
            concept: s.concept.clone(),
            code: format!(
                "var:{}:{}",
                chart.owner_id(s.owner).trim_start_matches("agent:"),
                s.name.to_ascii_uppercase()
            ),
        });
    }
    for s in &chart.steps {
        bindings.push(Binding {
            concept: s.concept.clone(),
            code: s
                .code
                .clone()
                .filter(|c| c.starts_with("var:"))
                .unwrap_or_else(|| format!("proc:{}", s.name.to_ascii_uppercase())),
        });
    }
    bindings
}

/// What the build added, for the summary: the new breeds and states, the values set in
/// `setup`, what the stages report, and the states kept inside their range.
fn lead_lines(
    chart: &Chart,
    new_agents: &[&AgentType],
    new_states: &[&State],
    fixed: &[&Value],
    summary: Vec<String>,
    kept: &BTreeSet<usize>,
) -> Vec<String> {
    let mut lead = Vec::new();
    for a in new_agents {
        lead.push(format!(
            "Added the breed {} (\"{}\"), one of them is a {}",
            a.plural, a.label, a.singular
        ));
    }
    for s in new_states {
        let place = match s.owner {
            Ctx::Observer => "globals".to_owned(),
            o => format!("{}-own", chart.plural(o)),
        };
        lead.push(format!(
            "Added the state {} (\"{}\") to {place}",
            s.name, s.label
        ));
    }
    if !fixed.is_empty() {
        lead.push(format!(
            "Added {} value{} the flowchart doesn't give (rates, thresholds and the like), set in setup to change",
            fixed.len(),
            if fixed.len() == 1 { "" } else { "s" }
        ));
    }
    lead.extend(summary);
    for s in kept.iter().map(|k| &chart.states[*k]) {
        if let Some((lo, hi)) = s.range {
            lead.push(format!(
                "\"{}\" stays from {} to {}, as its description says",
                s.label,
                num(lo),
                num(hi)
            ));
        }
    }
    lead
}

/// Adds to `lead` the widgets waiting in the drawer, and the buttons the Interface lacks.
fn note_drawer(made: &[ChartWidget], widgets: &[Widget], lead: &mut Vec<String>) {
    let count = |k: WidgetKind| made.iter().filter(|w| w.kind == k).count();
    let mut drawer: Vec<String> = Vec::new();
    for (k, one, many) in [
        (WidgetKind::Slider, "slider", "sliders"),
        (WidgetKind::Switch, "switch", "switches"),
        (WidgetKind::Monitor, "monitor", "monitors"),
        (WidgetKind::Plot, "plot", "plots"),
    ] {
        match count(k) {
            0 => {}
            1 => drawer.push(format!("1 {one}")),
            n => drawer.push(format!("{n} {many}")),
        }
    }
    let has_button = |src: &str| {
        widgets.iter().any(|w| matches!(&w.data, WidgetData::Button { source, .. } if source.trim().eq_ignore_ascii_case(src)))
    };
    let buttons: Vec<&str> = ["setup", "go"]
        .into_iter()
        .filter(|b| !has_button(b))
        .collect();
    if !buttons.is_empty() {
        drawer.push(format!("buttons for {}", buttons.join(" and ")));
    }
    if !drawer.is_empty() {
        let n = drawer.len();
        let list = if n == 1 {
            drawer[0].clone()
        } else {
            format!("{} and {}", drawer[..n - 1].join(", "), drawer[n - 1])
        };
        lead.push(format!(
            "Widgets wait in the Interface's drawer for you to place: {list}"
        ));
    }
}

/// Adds what [`build`] made to the model: the code and the tick label. The widgets wait in
/// the Interface's drawer ([`waiting`]).
pub fn apply(model: &mut Nlogox, b: &Built) -> Result<(), String> {
    model.set_code(&b.code).map_err(|e| e.to_string())?;
    if let Some(label) = &b.tick_label
        && let Some(v) = model
            .typed_widgets()
            .iter()
            .find(|w| matches!(w.data, WidgetData::View { .. }))
    {
        model
            .set_widget_attribute(v.index, "tickCounterLabel", label)
            .map_err(|e| e.to_string())?;
    }
    Ok(())
}

#[cfg(test)]
mod tests;

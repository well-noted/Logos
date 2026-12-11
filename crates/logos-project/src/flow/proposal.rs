//! Concept chart edits that wait for the user's approval. The
//! assistant, or another client through the capabilities, proposes [`ConceptEdit`]s; each one
//! is a [`Proposal`] the canvas draws over the chart, slightly translucent, with buttons to
//! approve or dismiss it. Nothing reaches the diagram file until the user approves.
//!
//! A proposal can use the blocks and edges earlier proposals add: an influence to a proposed
//! state needs that state. Approving a proposal approves what it needs ([`with_needs`]), and
//! dismissing one dismisses what needs it ([`with_dependents`]).

use std::collections::BTreeSet;

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

use super::concept::{self, ConceptEdit, ConceptKind, Sign};
use super::{BLOCK_WIDTH, BlockKind, EdgeKind, FlowFile};

/// The kinds of change the approval setting chooses Manual or Auto for. The first four are
/// chart edits; Build code and Fill in change the model's code.
#[derive(
    Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, JsonSchema,
)]
#[serde(rename_all = "camelCase")]
pub enum ChangeKind {
    /// Adding blocks and edges.
    Add,
    /// Changing names, kinds, owners, descriptions, signs, kinds of edge and marks.
    Change,
    /// Removing blocks and edges.
    Remove,
    /// The chart's settings and Lay out again.
    Chart,
    /// Build code.
    Build,
    /// Filling in the lines Build code marked.
    Fill,
}

impl ChangeKind {
    pub const ALL: [ChangeKind; 6] = [
        ChangeKind::Add,
        ChangeKind::Change,
        ChangeKind::Remove,
        ChangeKind::Chart,
        ChangeKind::Build,
        ChangeKind::Fill,
    ];
}

/// A chart edit waiting for the user.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct Proposal {
    /// Unique while the app runs.
    pub id: u64,
    pub edit: ConceptEdit,
    pub kind: ChangeKind,
    /// What it does, in a few words.
    pub summary: String,
    /// The blocks it adds, changes or removes.
    pub blocks: Vec<String>,
    /// The edges it adds, changes or removes, as `[from, to]`.
    pub edges: Vec<[String; 2]>,
    /// Earlier proposals it needs: the ones that add the blocks and edges it uses.
    pub needs: Vec<u64>,
}

/// An agent type, which owns what it is joined to ([`concept::is_owner`]).
fn is_agent(f: &FlowFile, id: &str) -> bool {
    concept::is_owner(f, id)
}

fn has_edge(f: &FlowFile, from: &str, to: &str) -> bool {
    f.planned_edges
        .iter()
        .any(|e| e.from == from && e.to == to && concept::is_concept_edge(e.kind))
}

/// The kind of change an edit is, against the chart `f` it applies to: joining two blocks
/// that already have an edge, or joining an agent type (which makes it the other block's
/// owner), is a change.
pub fn kind_of(f: &FlowFile, e: &ConceptEdit) -> ChangeKind {
    match e {
        ConceptEdit::Add { .. } => ChangeKind::Add,
        ConceptEdit::Connect { from, to, .. } => {
            if is_agent(f, from) != is_agent(f, to) || has_edge(f, from, to) {
                ChangeKind::Change
            } else {
                ChangeKind::Add
            }
        }
        ConceptEdit::AddOutcome { from, to, .. } => {
            if has_edge(f, from, to) {
                ChangeKind::Change
            } else {
                ChangeKind::Add
            }
        }
        ConceptEdit::Change { .. }
        | ConceptEdit::ChangeEdge { .. }
        | ConceptEdit::Attach { .. }
        | ConceptEdit::Parts { .. }
        | ConceptEdit::RelabelOutcome { .. } => ChangeKind::Change,
        ConceptEdit::Remove { .. }
        | ConceptEdit::Disconnect { .. }
        | ConceptEdit::RemoveOutcome { .. } => ChangeKind::Remove,
        ConceptEdit::Chart { .. } | ConceptEdit::Layout => ChangeKind::Chart,
    }
}

/// The blocks and edges an edit adds, changes or removes, against the chart `f` it applies
/// to.
pub fn targets(f: &FlowFile, e: &ConceptEdit) -> (Vec<String>, Vec<[String; 2]>) {
    match e {
        ConceptEdit::Add { block } => (vec![block.id.clone()], Vec::new()),
        ConceptEdit::Change { id, .. } | ConceptEdit::Parts { id, .. } => {
            (vec![id.clone()], Vec::new())
        }
        ConceptEdit::Remove { ids } => (ids.clone(), Vec::new()),
        ConceptEdit::Connect { from, to, .. } => {
            if is_agent(f, from) && !is_agent(f, to) {
                (vec![to.clone()], Vec::new())
            } else if is_agent(f, to) && !is_agent(f, from) {
                (vec![from.clone()], Vec::new())
            } else {
                (Vec::new(), vec![[from.clone(), to.clone()]])
            }
        }
        ConceptEdit::ChangeEdge { from, to, .. }
        | ConceptEdit::Attach { from, to, .. }
        | ConceptEdit::Disconnect { from, to }
        | ConceptEdit::AddOutcome { from, to, .. } => {
            (Vec::new(), vec![[from.clone(), to.clone()]])
        }
        ConceptEdit::RelabelOutcome { from, label, .. }
        | ConceptEdit::RemoveOutcome { from, label } => (
            Vec::new(),
            outcome_to(f, from, label)
                .map(|to| [from.clone(), to])
                .into_iter()
                .collect(),
        ),
        ConceptEdit::Chart { .. } | ConceptEdit::Layout => (Vec::new(), Vec::new()),
    }
}

/// The block a decision's outcome leads to.
fn outcome_to(f: &FlowFile, from: &str, label: &str) -> Option<String> {
    concept::outcomes(f, from)
        .into_iter()
        .find(|(l, _)| *l == label.trim())
        .map(|(_, to)| to.to_owned())
}

/// The blocks an edit refers to: the ones it targets, the ends of its edges, and an owner it
/// gives.
fn uses(e: &ConceptEdit) -> Vec<&str> {
    match e {
        ConceptEdit::Add { block } => block.owner.as_deref().into_iter().collect(),
        ConceptEdit::Change { id, owner, .. } => {
            let mut v = vec![id.as_str()];
            v.extend(owner.as_deref().filter(|o| !o.is_empty()));
            v
        }
        ConceptEdit::Remove { ids } => ids.iter().map(String::as_str).collect(),
        ConceptEdit::Parts { id, .. } => vec![id.as_str()],
        ConceptEdit::Connect { from, to, .. }
        | ConceptEdit::ChangeEdge { from, to, .. }
        | ConceptEdit::Attach { from, to, .. }
        | ConceptEdit::Disconnect { from, to }
        | ConceptEdit::AddOutcome { from, to, .. } => vec![from.as_str(), to.as_str()],
        ConceptEdit::RelabelOutcome { from, .. } | ConceptEdit::RemoveOutcome { from, .. } => {
            vec![from.as_str()]
        }
        ConceptEdit::Chart { .. } | ConceptEdit::Layout => Vec::new(),
    }
}

/// The waiting proposals an edit needs: those that add a block it uses, or (for a change to
/// an edge or its removal) the edge itself.
pub fn needs_of(waiting: &[Proposal], e: &ConceptEdit) -> Vec<u64> {
    let blocks = uses(e);
    let edge = match e {
        ConceptEdit::ChangeEdge { from, to, .. } | ConceptEdit::Disconnect { from, to } => {
            Some((from.as_str(), to.as_str()))
        }
        _ => None,
    };
    waiting
        .iter()
        .filter(|p| match &p.edit {
            ConceptEdit::Add { block } => blocks.contains(&block.id.as_str()),
            ConceptEdit::Connect { from, to, .. } => {
                p.kind == ChangeKind::Add && edge == Some((from.as_str(), to.as_str()))
            }
            // Renaming or removing an outcome needs the proposal that adds it.
            ConceptEdit::AddOutcome { from, label, .. } => match e {
                ConceptEdit::RelabelOutcome {
                    from: f, label: l, ..
                }
                | ConceptEdit::RemoveOutcome { from: f, label: l } => {
                    f == from && l.trim() == label.trim()
                }
                _ => false,
            },
            _ => false,
        })
        .map(|p| p.id)
        .collect()
}

/// `ids` and every proposal they need, in the order they wait.
pub fn with_needs(waiting: &[Proposal], ids: &[u64]) -> Vec<u64> {
    let mut take: BTreeSet<u64> = ids.iter().copied().collect();
    loop {
        let more: Vec<u64> = waiting
            .iter()
            .filter(|p| take.contains(&p.id))
            .flat_map(|p| p.needs.iter().copied())
            .filter(|n| !take.contains(n))
            .collect();
        if more.is_empty() {
            break;
        }
        take.extend(more);
    }
    waiting
        .iter()
        .map(|p| p.id)
        .filter(|i| take.contains(i))
        .collect()
}

/// `ids` and every proposal that needs one of them, in the order they wait.
pub fn with_dependents(waiting: &[Proposal], ids: &[u64]) -> Vec<u64> {
    let mut take: BTreeSet<u64> = ids.iter().copied().collect();
    loop {
        let more: Vec<u64> = waiting
            .iter()
            .filter(|p| !take.contains(&p.id) && p.needs.iter().any(|n| take.contains(n)))
            .map(|p| p.id)
            .collect();
        if more.is_empty() {
            break;
        }
        take.extend(more);
    }
    waiting
        .iter()
        .map(|p| p.id)
        .filter(|i| take.contains(i))
        .collect()
}

/// Splits `edits` into those made at once and those that wait for the user: an edit waits
/// when `manual` says so for its kind, or when it uses a block or edge that is only proposed
/// (by a `waiting` proposal or an earlier edit that waits). `ahead` is the chart with the
/// waiting proposals made; the edits must apply to it.
pub fn split(
    ahead: &FlowFile,
    waiting: &[Proposal],
    edits: &[ConceptEdit],
    manual: impl Fn(ChangeKind) -> bool,
) -> Result<(Vec<ConceptEdit>, Vec<ConceptEdit>), String> {
    let mut g = ahead.clone();
    let mut proposed: Vec<Proposal> = waiting.to_vec();
    let (mut now, mut wait) = (Vec::new(), Vec::new());
    for e in edits {
        let kind = kind_of(&g, e);
        let needs = needs_of(&proposed, e);
        if manual(kind) || !needs.is_empty() {
            proposed.push(Proposal {
                id: u64::MAX - proposed.len() as u64,
                edit: e.clone(),
                kind,
                summary: String::new(),
                blocks: Vec::new(),
                edges: Vec::new(),
                needs,
            });
            wait.push(e.clone());
        } else {
            now.push(e.clone());
        }
        g.edit_concepts(std::slice::from_ref(e))?;
    }
    Ok((now, wait))
}

/// The chart with the waiting proposals made, in order, leaving out the chart's settings and
/// Lay out again when `whole_chart` is false (the canvas shows those in a bar, not on the
/// blocks). Returns the ids of proposals that no longer apply: an edit the user's own edits
/// made impossible, and the proposals that need it.
pub fn apply(f: &FlowFile, waiting: &[Proposal], whole_chart: bool) -> (FlowFile, Vec<u64>) {
    let mut out = f.clone();
    let mut failed: Vec<u64> = Vec::new();
    for p in waiting {
        if !whole_chart && p.kind == ChangeKind::Chart {
            continue;
        }
        if p.needs.iter().any(|n| failed.contains(n))
            || out.edit_concepts(std::slice::from_ref(&p.edit)).is_err()
        {
            failed.push(p.id);
        }
    }
    (out, failed)
}

/// A block's name in quotes, from the chart `f`, or its id.
fn quoted(f: &FlowFile, id: &str) -> String {
    match id {
        "agent:OBSERVER" => "globals".into(),
        "agent:PATCHES" => "patches".into(),
        _ => f
            .planned
            .iter()
            .find(|p| p.id == id)
            .map(|p| format!("\"{}\"", p.name))
            .unwrap_or_else(|| id.to_owned()),
    }
}

fn kind_name(k: ConceptKind) -> &'static str {
    match k {
        ConceptKind::Natural => "natural process",
        ConceptKind::Social => "social process",
        ConceptKind::State => "state",
        ConceptKind::Decision => "decision",
        ConceptKind::Agent => "agent type",
        ConceptKind::Note => "note",
    }
}

/// What an edit does, in a few words, against the chart `f` it applies to.
pub fn summary(f: &FlowFile, e: &ConceptEdit) -> String {
    match e {
        ConceptEdit::Add { block } => format!(
            "Add the {} \"{}\"",
            ConceptKind::of(block.kind, block.role).map_or("block", kind_name),
            block.name
        ),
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
            let mut what = Vec::new();
            if let Some(n) = name {
                what.push(format!("rename it \"{}\"", n.trim()));
            }
            if let Some(k) = kind {
                what.push(format!("make it a {}", kind_name(*k)));
            }
            if let Some(o) = owner {
                what.push(if o.is_empty() {
                    "remove its owner".into()
                } else {
                    format!("give it to {}", quoted(f, o))
                });
            }
            if description.is_some() {
                what.push("change its description".into());
            }
            if detail.is_some() {
                what.push("change the name of one of them".into());
            }
            if let Some(s) = slider {
                what.push(if *s {
                    "make its starting value a slider".into()
                } else {
                    "set its starting value in setup".into()
                });
            }
            if let Some(c) = conventions {
                what.push(if c.is_empty() {
                    "stop varying at random".into()
                } else {
                    "make it vary at random".into()
                });
            }
            if let Some(c) = code {
                what.push(if c.trim().is_empty() {
                    "unlink it from the code".into()
                } else {
                    format!(
                        "link it to {} in the code",
                        c.rsplit(':').next().unwrap_or(c).to_lowercase()
                    )
                });
            }
            if let Some(s) = style {
                what.push(if s.plain {
                    "restyle it as plain text".into()
                } else {
                    "restyle it".into()
                });
            }
            if what.is_empty() {
                what.push("change nothing".into());
            }
            format!("{}: {}", quoted(f, id), what.join(", "))
        }
        ConceptEdit::Parts { id, parts } => format!(
            "{}: stands for {} steps of the code",
            quoted(f, id),
            parts.len()
        ),
        ConceptEdit::Remove { ids } => format!(
            "Remove {}",
            ids.iter()
                .map(|i| quoted(f, i))
                .collect::<Vec<_>>()
                .join(", ")
        ),
        ConceptEdit::Connect {
            from,
            to,
            kind,
            sign,
            label,
        } => {
            if is_agent(f, from) != is_agent(f, to) {
                let (block, owner) = if is_agent(f, from) {
                    (to, from)
                } else {
                    (from, to)
                };
                return format!("Give {} to {}", quoted(f, block), quoted(f, owner));
            }
            let kind = kind.or_else(|| concept::edge_kind(f, from, to).ok());
            if kind == Some(EdgeKind::Outcome) {
                return format!(
                    "{} if \"{}\", leads to {}",
                    quoted(f, from),
                    label.as_deref().unwrap_or("another outcome").trim(),
                    quoted(f, to)
                );
            }
            let verb = match (kind, sign) {
                (Some(EdgeKind::Yes), _) => "if yes, leads to",
                (Some(EdgeKind::No), _) => "if no, leads to",
                (Some(EdgeKind::Influences), Some(Sign::Plus)) => "raises (+)",
                (Some(EdgeKind::Influences), Some(Sign::Minus)) => "lowers (-)",
                (Some(EdgeKind::Influences), None) => "influences",
                _ => "leads to",
            };
            format!("{} {verb} {}", quoted(f, from), quoted(f, to))
        }
        ConceptEdit::Attach { from, to, .. } => format!(
            "Join the line from {} to {} at the sides chosen",
            quoted(f, from),
            quoted(f, to)
        ),
        ConceptEdit::ChangeEdge {
            from,
            to,
            kind,
            sign,
            clear_sign,
            slider,
            clear_slider,
            label,
        } => {
            let mut what = Vec::new();
            if let Some(k) = kind {
                what.push(
                    match k {
                        EdgeKind::Yes => "make it the yes branch",
                        EdgeKind::No => "make it the no branch",
                        EdgeKind::Outcome => "make it an outcome",
                        EdgeKind::Influences => "make it an influence",
                        _ => "make it a step in the sequence",
                    }
                    .to_owned(),
                );
            }
            if let Some(l) = label {
                what.push(format!("label it \"{}\"", l.trim()));
            }
            if *clear_sign {
                what.push("remove its sign".into());
            } else if let Some(s) = sign {
                what.push(format!(
                    "give it the sign {}",
                    if *s == Sign::Plus { "+" } else { "-" }
                ));
            }
            if *clear_slider {
                what.push("use the chart's default for its value".into());
            } else if let Some(s) = slider {
                what.push(if *s {
                    "make its value a slider".into()
                } else {
                    "set its value in setup".into()
                });
            }
            if what.is_empty() {
                what.push("change nothing".into());
            }
            format!(
                "The edge from {} to {}: {}",
                quoted(f, from),
                quoted(f, to),
                what.join(", ")
            )
        }
        ConceptEdit::Disconnect { from, to } => format!(
            "Remove the edge from {} to {}",
            quoted(f, from),
            quoted(f, to)
        ),
        ConceptEdit::AddOutcome { from, to, label } => format!(
            "{} if \"{}\", leads to {}",
            quoted(f, from),
            label.trim(),
            quoted(f, to)
        ),
        ConceptEdit::RelabelOutcome {
            from,
            label,
            new_label,
        } => format!(
            "Rename {}'s outcome \"{}\" to \"{}\"",
            quoted(f, from),
            label.trim(),
            new_label.trim()
        ),
        ConceptEdit::RemoveOutcome { from, label } => {
            format!("Remove {}'s outcome \"{}\"", quoted(f, from), label.trim())
        }
        ConceptEdit::Chart { .. } => "Change the chart's settings".into(),
        ConceptEdit::Layout => "Lay out the chart again".into(),
    }
}

/// Distance between the starts of two steps of the sequence, as the layout places them.
const STEP: f64 = 120.0;
/// Distance between two blocks side by side.
const LANE: f64 = BLOCK_WIDTH + 60.0;

/// Places the blocks that `edits` add, for an agent that can't see the canvas: each next to a
/// block it is joined to in the same edits (a state beside the block it acts on or is acted
/// on by, another block one step after it), else to the right of the chart; never on top of
/// another block. `f` is the chart the edits apply to.
pub fn place_added(f: &FlowFile, edits: &mut [ConceptEdit]) {
    let chart = f.chart.clone().unwrap_or_default();
    let down = chart.direction == concept::Direction::Down;
    let height = |kind: BlockKind, role| {
        ConceptKind::of(kind, role).map_or(concept::CONCEPT_HEIGHT, |k| chart.shape(k).height())
    };
    // Every concept block's place and kind: the chart's, then the ones placed here.
    let mut placed: Vec<(String, f64, f64, f64, Option<ConceptKind>)> = f
        .planned
        .iter()
        .filter(|p| concept::is_concept(&p.id))
        .map(|p| {
            let s = f.blocks.get(&p.id);
            (
                p.id.clone(),
                s.and_then(|s| s.x).unwrap_or(p.x),
                s.and_then(|s| s.y).unwrap_or(p.y),
                height(p.kind, p.role),
                ConceptKind::of(p.kind, p.role),
            )
        })
        .collect();
    let joins: Vec<(String, String)> = edits
        .iter()
        .filter_map(|e| match e {
            ConceptEdit::Connect { from, to, .. } | ConceptEdit::AddOutcome { from, to, .. } => {
                Some((from.clone(), to.clone()))
            }
            _ => None,
        })
        .collect();
    for e in edits.iter_mut() {
        let ConceptEdit::Add { block } = e else {
            continue;
        };
        let kind = ConceptKind::of(block.kind, block.role);
        let h = height(block.kind, block.role);
        let free = |x: f64, y: f64, placed: &[(String, f64, f64, f64, Option<ConceptKind>)]| {
            let pad = 8.0;
            !placed.iter().any(|(_, ox, oy, oh, _)| {
                x - pad < ox + BLOCK_WIDTH
                    && ox < &(x + BLOCK_WIDTH + pad)
                    && y - pad < oy + oh
                    && oy < &(y + h + pad)
            })
        };
        // The first block it is joined to that has a place.
        let other = joins
            .iter()
            .filter_map(|(a, b)| {
                if *a == block.id {
                    Some(b)
                } else if *b == block.id {
                    Some(a)
                } else {
                    None
                }
            })
            .find_map(|o| placed.iter().find(|p| p.0 == *o).cloned());
        let (mut x, mut y, step) = match &other {
            // A state goes in the lane before the block it acts on, level with it.
            Some((_, ox, oy, _, ok))
                if kind == Some(ConceptKind::State) && *ok != Some(ConceptKind::State) =>
            {
                if down {
                    (ox - LANE, *oy, (0.0, STEP))
                } else {
                    (*ox, oy - STEP, (LANE, 0.0))
                }
            }
            Some((_, ox, oy, _, _)) => {
                if down {
                    (*ox, oy + STEP, (LANE, 0.0))
                } else {
                    (ox + LANE, *oy, (0.0, STEP))
                }
            }
            None => {
                let right = placed
                    .iter()
                    .map(|p| p.1 + BLOCK_WIDTH)
                    .fold(f64::NEG_INFINITY, f64::max);
                let top = placed.iter().map(|p| p.2).fold(f64::INFINITY, f64::min);
                if placed.is_empty() {
                    (0.0, 0.0, (0.0, STEP))
                } else {
                    (right + 60.0, top, (0.0, STEP))
                }
            }
        };
        for _ in 0..100 {
            if free(x, y, &placed) {
                break;
            }
            x += step.0;
            y += step.1;
        }
        block.x = (x / 8.0).round() * 8.0;
        block.y = (y / 8.0).round() * 8.0;
        placed.push((block.id.clone(), block.x, block.y, h, kind));
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::flow::PlannedBlock;

    fn add(id: &str, kind: ConceptKind, name: &str) -> ConceptEdit {
        let (k, role) = kind.block_kind();
        ConceptEdit::Add {
            block: PlannedBlock {
                id: id.into(),
                kind: k,
                name: name.into(),
                owner: Some("agent:OBSERVER".into()),
                detail: None,
                x: 0.0,
                y: 0.0,
                note: None,
                role,
                description: None,
                code: None,
                slider: false,
                conventions: Vec::new(),
                style: None,
            },
        }
    }

    fn connect(from: &str, to: &str) -> ConceptEdit {
        ConceptEdit::Connect {
            from: from.into(),
            to: to.into(),
            kind: None,
            sign: Some(Sign::Minus),
            label: None,
        }
    }

    /// Proposals for `edits`, each against the chart with the earlier ones made.
    fn propose(f: &FlowFile, edits: Vec<ConceptEdit>) -> Vec<Proposal> {
        let mut out: Vec<Proposal> = Vec::new();
        let mut g = f.clone();
        for (i, e) in edits.into_iter().enumerate() {
            let (blocks, edges) = targets(&g, &e);
            out.push(Proposal {
                id: i as u64 + 1,
                kind: kind_of(&g, &e),
                summary: summary(&g, &e),
                needs: needs_of(&out, &e),
                blocks,
                edges,
                edit: e.clone(),
            });
            g.edit_concepts(&[e]).unwrap();
        }
        out
    }

    fn fishery() -> FlowFile {
        FlowFile::parse(include_str!(
            "../../../../app/dev/examples/fishery/Fishery.flow.json"
        ))
        .unwrap()
    }

    #[test]
    fn giving_a_block_to_patches_or_globals_is_a_change() {
        let f = fishery();
        let ps = propose(
            &f,
            vec![
                connect("agent:PATCHES", "concept:11"),
                connect("concept:11", "agent:OBSERVER"),
            ],
        );
        assert!(ps.iter().all(|p| p.kind == ChangeKind::Change));
        assert_eq!(ps[0].blocks, ["concept:11"]);
        assert!(ps[0].edges.is_empty());
        assert_eq!(ps[0].summary, "Give \"Fish price\" to patches");
        assert_eq!(ps[1].summary, "Give \"Fish price\" to globals");
    }

    #[test]
    fn proposals_know_their_kind_targets_and_needs() {
        let f = fishery();
        let ps = propose(
            &f,
            vec![
                add("concept:13", ConceptKind::State, "Quota"),
                connect("concept:13", "concept:7"),
                ConceptEdit::ChangeEdge {
                    from: "concept:13".into(),
                    to: "concept:7".into(),
                    kind: None,
                    sign: None,
                    clear_sign: false,
                    slider: Some(true),
                    clear_slider: false,
                    label: None,
                },
                connect("concept:1", "concept:11"),
                connect("concept:7", "concept:5"),
                ConceptEdit::Remove {
                    ids: vec!["concept:12".into()],
                },
                ConceptEdit::Layout,
            ],
        );
        let kinds: Vec<ChangeKind> = ps.iter().map(|p| p.kind).collect();
        use ChangeKind::*;
        assert_eq!(kinds, [Add, Add, Change, Change, Change, Remove, Chart]);
        assert_eq!(
            ps[1].edges,
            [["concept:13".to_owned(), "concept:7".to_owned()]]
        );
        // Joining an agent type makes it the owner: a change of the other block.
        assert_eq!(ps[3].blocks, ["concept:11"]);
        assert_eq!(ps[3].summary, "Give \"Fish price\" to \"Fishers\"");
        assert_eq!(ps[1].summary, "\"Quota\" lowers (-) \"Fish\"");
        assert_eq!(ps[0].summary, "Add the state \"Quota\"");
        assert_eq!(
            ps[2].summary,
            "The edge from \"Quota\" to \"Fish\": make its value a slider"
        );
        assert_eq!(ps[1].needs, [1]);
        assert_eq!(ps[2].needs, [1, 2]);
        assert!(ps[3].needs.is_empty() && ps[4].needs.is_empty());
        // Approving the edge's change takes along the edge and the state; dismissing the
        // state takes along everything that uses it.
        assert_eq!(with_needs(&ps, &[3]), [1, 2, 3]);
        assert_eq!(with_needs(&ps, &[2]), [1, 2]);
        assert_eq!(with_dependents(&ps, &[1]), [1, 2, 3]);
        assert_eq!(with_dependents(&ps, &[2]), [2, 3]);
        assert_eq!(with_dependents(&ps, &[6]), [6]);
        // The canvas draws them without the layout; a proposal the user's own edit made
        // impossible no longer applies, with what needs it.
        let (drawn, failed) = apply(&f, &ps, false);
        assert!(failed.is_empty());
        assert!(drawn.planned.iter().any(|p| p.name == "Quota"));
        assert!(!drawn.planned.iter().any(|p| p.id == "concept:12"));
        assert_eq!(
            drawn
                .planned
                .iter()
                .find(|p| p.id == "concept:1")
                .unwrap()
                .x,
            0.0
        );
        let mut g = f.clone();
        g.edit_concepts(&[ConceptEdit::Remove {
            ids: vec!["concept:7".into()],
        }])
        .unwrap();
        let (_, failed) = apply(&g, &ps, true);
        assert_eq!(failed, [2, 3, 5]);
    }

    #[test]
    fn added_blocks_are_placed_beside_what_they_join() {
        let f = fishery();
        let mut edits = vec![
            add("concept:13", ConceptKind::State, "Quota"),
            connect("concept:13", "concept:7"),
            add("concept:14", ConceptKind::Social, "Repair the boat"),
            connect("concept:8", "concept:14"),
            add("concept:15", ConceptKind::Note, "Ask about quotas"),
        ];
        place_added(&f, &mut edits);
        let at = |i: usize| match &edits[i] {
            ConceptEdit::Add { block } => (block.x, block.y),
            _ => unreachable!(),
        };
        // Fish is at (0, 374) and Storminess-like states are in the lane before it; the lane
        // at x = -240 is free at Fish's level.
        assert_eq!(at(0), (-240.0, 376.0));
        // A step after Mend nets (240, 374) goes below it, where nothing is.
        assert_eq!(at(2), (240.0, 496.0));
        // A block joined to nothing goes right of the chart, clear of every block.
        let (x, _) = at(4);
        let right = f.planned.iter().map(|p| p.x).fold(f64::MIN, f64::max);
        assert!(x >= right + BLOCK_WIDTH, "{x}");
        // None of them sits on another block.
        let mut g = f.clone();
        g.edit_concepts(&edits).unwrap();
        let rects: Vec<(f64, f64, f64)> = g
            .planned
            .iter()
            .map(|p| {
                let k = ConceptKind::of(p.kind, p.role).unwrap();
                (p.x, p.y, g.chart.clone().unwrap().shape(k).height())
            })
            .collect();
        for (i, a) in rects.iter().enumerate() {
            for b in &rects[i + 1..] {
                let apart = a.0 + BLOCK_WIDTH <= b.0
                    || b.0 + BLOCK_WIDTH <= a.0
                    || a.1 + a.2 <= b.1
                    || b.1 + b.2 <= a.1;
                assert!(apart, "{a:?} overlaps {b:?}");
            }
        }
    }
}

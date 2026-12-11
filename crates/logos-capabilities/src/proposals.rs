//! Where proposed concept chart edits wait for the user. A host
//! that can draw them on a canvas (the app) keeps one store; `flow.concept` records proposals
//! in it and the canvas approves or dismisses them. They are kept in memory for each chart of a
//! model (`logos_project::flow::charts`), named by the chart's file, so they don't outlive the
//! app, and only one chat or client at a time has proposals waiting for a chart.

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::Mutex;
use std::sync::atomic::{AtomicU64, Ordering};

use logos_project::flow::FlowFile;
use logos_project::flow::concept::ConceptEdit;
use logos_project::flow::proposal::{self, Proposal};
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

use crate::SessionId;

/// Who proposed: a session and, for the assistant, which of its conversations.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct Proposer {
    pub session: SessionId,
    pub conversation: Option<String>,
}

/// What became of a proposal.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub enum ProposalOutcome {
    Approved,
    Dismissed,
    /// The user's own edits to the chart made it impossible.
    NoLongerApplies,
}

/// A proposal the user decided on, reported to the one who proposed it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct Decided {
    pub id: u64,
    pub summary: String,
    pub outcome: ProposalOutcome,
}

#[derive(Default)]
struct ModelProposals {
    by: Option<Proposer>,
    /// Who proposed, for the canvas: "the assistant (chat title)" or a client's name.
    label: String,
    waiting: Vec<Proposal>,
    decided: Vec<(Proposer, Decided)>,
}

/// The proposals of each chart.
#[derive(Default)]
pub struct ProposalStore {
    models: Mutex<HashMap<(PathBuf, String), ModelProposals>>,
    next: AtomicU64,
}

/// A model's chart: the model's path, and the chart's file name.
fn key(model: &Path, chart: &str) -> (PathBuf, String) {
    (logos_lsp::program::normalize(model), chart.to_lowercase())
}

/// What [`ProposalStore::decide`] did.
#[derive(Debug, Clone)]
pub struct Decision {
    /// The chart with the approved proposals made.
    pub file: FlowFile,
    pub approved: Vec<Proposal>,
    pub dismissed: Vec<Proposal>,
}

impl ProposalStore {
    pub fn new() -> ProposalStore {
        ProposalStore {
            models: Mutex::new(HashMap::new()),
            next: AtomicU64::new(1),
        }
    }

    /// Who proposed the edits waiting for a model's chart (by its file name), with a label for
    /// the canvas, and the edits in the order they were proposed.
    pub fn waiting(&self, model: &Path, chart: &str) -> Option<(Proposer, String, Vec<Proposal>)> {
        let models = self.models.lock().unwrap();
        let m = models.get(&key(model, chart))?;
        if m.waiting.is_empty() {
            return None;
        }
        Some((m.by.clone()?, m.label.clone(), m.waiting.clone()))
    }

    /// Records `edits` as proposals against the chart `f` (with the edits already waiting
    /// made first), all or none. Refused while another proposer's edits wait for the chart.
    pub fn propose(
        &self,
        model: &Path,
        chart: &str,
        by: &Proposer,
        label: &str,
        f: &FlowFile,
        edits: &[ConceptEdit],
    ) -> Result<Vec<Proposal>, String> {
        let mut models = self.models.lock().unwrap();
        let m = models.entry(key(model, chart)).or_default();
        if !m.waiting.is_empty() && m.by.as_ref() != Some(by) {
            return Err(format!(
                "proposed chart edits from {} are waiting for the user; they approve or \
                 dismiss those first",
                m.label
            ));
        }
        let (mut g, _) = proposal::apply(f, &m.waiting, true);
        let mut all = m.waiting.clone();
        let mut new = Vec::new();
        for e in edits {
            let (blocks, edges) = proposal::targets(&g, e);
            let p = Proposal {
                id: self.next.fetch_add(1, Ordering::Relaxed),
                kind: proposal::kind_of(&g, e),
                summary: proposal::summary(&g, e),
                needs: proposal::needs_of(&all, e),
                blocks,
                edges,
                edit: e.clone(),
            };
            g.edit_concepts(std::slice::from_ref(e))?;
            all.push(p.clone());
            new.push(p);
        }
        m.by = Some(by.clone());
        m.label = label.to_owned();
        m.waiting = all;
        Ok(new)
    }

    /// Approves `approve` (with the proposals they need) and dismisses `dismiss` (with the
    /// proposals that need them) for a model whose chart is `f`. Returns the chart with the
    /// approved edits made; the caller writes it. Nothing changes when an approved edit no
    /// longer applies.
    pub fn decide(
        &self,
        model: &Path,
        chart: &str,
        f: &FlowFile,
        approve: &[u64],
        dismiss: &[u64],
    ) -> Result<Decision, String> {
        let mut models = self.models.lock().unwrap();
        let m = models
            .get_mut(&key(model, chart))
            .ok_or("no chart edits are waiting for this chart")?;
        let take = proposal::with_needs(&m.waiting, approve);
        let drop = proposal::with_dependents(&m.waiting, dismiss);
        if let Some(id) = approve
            .iter()
            .chain(dismiss)
            .find(|i| !m.waiting.iter().any(|p| p.id == **i))
        {
            return Err(format!("no proposed chart edit {id} is waiting"));
        }
        if let Some(id) = take.iter().find(|i| drop.contains(i)) {
            return Err(format!(
                "proposed chart edit {id} can't be approved and dismissed at once"
            ));
        }
        let mut file = f.clone();
        let mut approved = Vec::new();
        for p in m.waiting.iter().filter(|p| take.contains(&p.id)) {
            file.edit_concepts(std::slice::from_ref(&p.edit))
                .map_err(|e| format!("\"{}\" no longer fits the chart: {e}", p.summary))?;
            approved.push(p.clone());
        }
        let dismissed: Vec<Proposal> = m
            .waiting
            .iter()
            .filter(|p| drop.contains(&p.id))
            .cloned()
            .collect();
        let by = m.by.clone();
        m.waiting
            .retain(|p| !take.contains(&p.id) && !drop.contains(&p.id));
        if let Some(by) = by {
            for (p, outcome) in approved
                .iter()
                .map(|p| (p, ProposalOutcome::Approved))
                .chain(dismissed.iter().map(|p| (p, ProposalOutcome::Dismissed)))
            {
                m.decided.push((
                    by.clone(),
                    Decided {
                        id: p.id,
                        summary: p.summary.clone(),
                        outcome,
                    },
                ));
            }
        }
        Ok(Decision {
            file,
            approved,
            dismissed,
        })
    }

    /// Drops the proposals that no longer apply to the chart `f` (after the user's own edits),
    /// with the ones that need them, and returns them.
    pub fn prune(&self, model: &Path, chart: &str, f: &FlowFile) -> Vec<Proposal> {
        let mut models = self.models.lock().unwrap();
        let Some(m) = models.get_mut(&key(model, chart)) else {
            return Vec::new();
        };
        let (_, failed) = proposal::apply(f, &m.waiting, true);
        if failed.is_empty() {
            return Vec::new();
        }
        let gone: Vec<Proposal> = m
            .waiting
            .iter()
            .filter(|p| failed.contains(&p.id))
            .cloned()
            .collect();
        m.waiting.retain(|p| !failed.contains(&p.id));
        if let Some(by) = m.by.clone() {
            for p in &gone {
                m.decided.push((
                    by.clone(),
                    Decided {
                        id: p.id,
                        summary: p.summary.clone(),
                        outcome: ProposalOutcome::NoLongerApplies,
                    },
                ));
            }
        }
        gone
    }

    /// What the user decided on `by`'s proposals for any chart of a model since it last
    /// asked, oldest first within each chart.
    pub fn take_decided(&self, model: &Path, by: &Proposer) -> Vec<Decided> {
        let mut models = self.models.lock().unwrap();
        let model = logos_lsp::program::normalize(model);
        let mut out = Vec::new();
        for (_, m) in models.iter_mut().filter(|((p, _), _)| *p == model) {
            let (mine, rest): (Vec<_>, Vec<_>) = std::mem::take(&mut m.decided)
                .into_iter()
                .partition(|(p, _)| p == by);
            m.decided = rest;
            out.extend(mine.into_iter().map(|(_, d)| d));
        }
        out
    }

    /// A chart was renamed: its proposals go along to its new file name.
    pub fn rename_chart(&self, model: &Path, from: &str, to: &str) {
        let mut models = self.models.lock().unwrap();
        if let Some(m) = models.remove(&key(model, from)) {
            models.insert(key(model, to), m);
        }
    }

    /// Forgets a chart's proposals (it was deleted); returns who proposed the ones still
    /// waiting and those proposals.
    pub fn close_chart(&self, model: &Path, chart: &str) -> Option<(Proposer, Vec<Proposal>)> {
        let m = self.models.lock().unwrap().remove(&key(model, chart))?;
        let by = m.by?;
        (!m.waiting.is_empty()).then_some((by, m.waiting))
    }

    /// Forgets the proposals for every chart of a model (it closed); returns, for each chart
    /// with proposals still waiting, who proposed them and those proposals.
    pub fn close(&self, model: &Path) -> Vec<(Proposer, Vec<Proposal>)> {
        let model = logos_lsp::program::normalize(model);
        let mut models = self.models.lock().unwrap();
        let keys: Vec<_> = models
            .keys()
            .filter(|(p, _)| *p == model)
            .cloned()
            .collect();
        keys.into_iter()
            .filter_map(|k| {
                let m = models.remove(&k)?;
                let by = m.by?;
                (!m.waiting.is_empty()).then_some((by, m.waiting))
            })
            .collect()
    }

    /// Every model with proposals waiting, for when the app closes.
    pub fn models(&self) -> Vec<PathBuf> {
        let mut out: Vec<PathBuf> = self
            .models
            .lock()
            .unwrap()
            .iter()
            .filter(|(_, m)| !m.waiting.is_empty())
            .map(|((p, _), _)| p.clone())
            .collect();
        out.sort();
        out.dedup();
        out
    }
}

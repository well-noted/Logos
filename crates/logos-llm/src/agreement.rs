//! How often a results folder's language model agents agreed with a baseline:
//! `llm/agreement.json`, written by the notebook analysis "Agents' decisions against a baseline"
//! from the recorded calls, and read here for the run record and Methods.

use std::collections::BTreeMap;
use std::path::Path;

use serde::{Deserialize, Serialize};

use crate::record::LLM_DIR;

pub const FILE: &str = "agreement.json";

/// One run's share, or the experiment's.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Share {
    /// Decisions compared.
    pub n: u64,
    /// Of those, how many the baseline made the same.
    pub agree: u64,
    /// `agree / n`; none when nothing was compared.
    pub agreement: Option<f64>,
    /// Cohen's kappa; none for numbers, or when every decision was the same option.
    pub kappa: Option<f64>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Baseline {
    /// `satisficing`, or `human coding`.
    pub baseline: String,
    /// `rule` or `human`.
    pub kind: String,
    /// The baseline's settings in a sentence: the rule's, or the coding file and how many
    /// decisions it corrected.
    #[serde(default)]
    pub description: String,
    #[serde(flatten)]
    pub share: Share,
    /// By run number.
    #[serde(default)]
    pub by_run: BTreeMap<String, Share>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Agreement {
    pub format: u32,
    /// RFC 3339.
    pub written: String,
    #[serde(default)]
    pub agent_type: Option<String>,
    /// The decisions read from the recorded calls.
    pub decisions: u64,
    pub baselines: Vec<Baseline>,
}

impl Agreement {
    /// A results folder's agreement, when the analysis has been run on it.
    pub fn read(results_dir: &Path) -> Option<Agreement> {
        let text = std::fs::read_to_string(results_dir.join(LLM_DIR).join(FILE)).ok()?;
        serde_json::from_str(&text).ok()
    }

    /// One line per baseline: `satisficing: 78% of 240 decisions agree, Cohen's kappa 0.52`;
    /// for `run`, that run's numbers.
    pub fn lines(&self, run: Option<u64>) -> Vec<String> {
        self.baselines
            .iter()
            .filter_map(|b| {
                let s = match run {
                    Some(r) => b.by_run.get(&r.to_string())?,
                    None => &b.share,
                };
                let agreement = s
                    .agreement
                    .map_or("no".into(), |a| format!("{:.0}%", a * 100.0));
                let kappa = s
                    .kappa
                    .map_or(String::new(), |k| format!(", Cohen's kappa {k:.2}"));
                Some(format!(
                    "{}: {agreement} of {} decisions agree{kappa}",
                    b.baseline, s.n
                ))
            })
            .collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// What the analysis writes (crates/logos-capabilities/src/llm_agreement.py).
    const WRITTEN: &str = r#"{
  "format": 1,
  "written": "2026-10-30T10:00:00-07:00",
  "source": "the recorded calls in llm/, read without calling a provider",
  "agentType": "homesteads",
  "decisions": 7,
  "baselines": [
    {"baseline": "satisficing", "kind": "rule", "description": "Satisficing (Simon 1955) replayed",
     "n": 5, "agree": 3, "agreement": 0.6, "kappa": null,
     "byRun": {"1": {"n": 5, "agree": 3, "agreement": 0.6, "kappa": null}}},
    {"baseline": "human coding", "kind": "human", "file": "llm-corrections.csv", "corrections": 1,
     "description": "llm-corrections.csv: 1 decisions corrected", "n": 7, "agree": 6,
     "agreement": 0.857, "kappa": 0.7667,
     "byRun": {"1": {"n": 7, "agree": 6, "agreement": 0.857, "kappa": 0.7667}}}
  ]
}"#;

    #[test]
    fn reads_what_the_analysis_writes() {
        let dir = tempfile::tempdir().unwrap();
        assert_eq!(Agreement::read(dir.path()), None);
        std::fs::create_dir_all(dir.path().join(LLM_DIR)).unwrap();
        std::fs::write(dir.path().join(LLM_DIR).join(FILE), WRITTEN).unwrap();
        let a = Agreement::read(dir.path()).unwrap();
        assert_eq!(a.decisions, 7);
        assert_eq!(a.agent_type.as_deref(), Some("homesteads"));
        assert_eq!(a.baselines[1].share.kappa, Some(0.7667));
        assert_eq!(
            a.lines(None),
            [
                "satisficing: 60% of 5 decisions agree",
                "human coding: 86% of 7 decisions agree, Cohen's kappa 0.77"
            ]
        );
        assert_eq!(a.lines(Some(1)).len(), 2);
        assert!(a.lines(Some(2)).is_empty());
    }
}

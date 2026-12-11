//! Whether measuring changes a run. A metric that changes the
//! model (a reporter procedure that sets a variable, creates or kills agents, or draws from the
//! main random number generator where the engine lets it) changes every later step, so a run's
//! results would depend on what it measures and how often. NetLogo 7.0.4's BehaviorSpace and
//! the native engine both measure on a copy of the main generator, so a metric's random
//! draws alone leave the run as it was; changes to the model's state don't. The check runs the
//! experiment's first combination once with a fixed seed and only a probe as its metric, and
//! once with the experiment's metrics and the same probe; the probe reads the numbers of
//! turtles and links and the next number from the main generator, after setup and each step
//! when the experiment measures each step, else at the end. If the probe's values differ,
//! measuring changed the run, and one run per metric (up to [`MAX_SINGLE`]) says which metrics
//! do it. Kept per change to the model's code and metrics.

use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};

use crate::behaviorspace::{Experiment, Variable};
use logos_bridge_client::protocol::{LabRunEnd, LabRunResult};

/// The probe: the state the two runs are compared on. Its `random` reads the main generator,
/// which a metric that draws from it would have moved.
pub const PROBE: &str = "(list count turtles count links random 2147483647)";
/// At most this many steps per run of the check.
pub const MAX_STEPS: u64 = 50;
/// At most this many metrics are tried one at a time to find which draws.
pub const MAX_SINGLE: usize = 12;
/// The seed both runs start from.
pub const SEED: i64 = 12345;

/// The outcome, kept in the results' `experiment.json` and shown on the run page.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct MeasuringCheck {
    /// `passed`, `failed`, or `skipped` (the check couldn't run; `note` says why).
    pub outcome: String,
    pub seed: i64,
    /// The steps the runs made.
    pub steps: u64,
    /// The metrics that change the model, when a failed check could tell.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub culprits: Vec<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub note: Option<String>,
    /// The model code and metrics the check was made for ([`check_key`]).
    pub key: String,
    /// When it was made (local time, RFC 3339).
    pub checked: String,
    /// `netlogo` or `native`.
    pub engine: String,
}

impl MeasuringCheck {
    pub fn skipped(key: &str, engine: &str, why: impl Into<String>) -> MeasuringCheck {
        MeasuringCheck {
            outcome: "skipped".into(),
            seed: SEED,
            steps: 0,
            culprits: Vec::new(),
            note: Some(why.into()),
            key: key.to_owned(),
            checked: chrono::Local::now().to_rfc3339(),
            engine: engine.to_owned(),
        }
    }

    /// One sentence for the run page and the Methods.
    pub fn sentence(&self) -> String {
        match self.outcome.as_str() {
            "passed" => format!(
                "Measuring doesn't change the run: with seed {} over {} steps, the model ran \
                 the same with and without the experiment's metrics.",
                self.seed, self.steps
            ),
            "failed" if !self.culprits.is_empty() => format!(
                "Measuring changes the run: {} change{} the model (its agents, variables or \
                 random numbers), so the results depend on what is measured and how often.",
                self.culprits
                    .iter()
                    .map(|m| format!("`{m}`"))
                    .collect::<Vec<_>>()
                    .join(", "),
                if self.culprits.len() == 1 { "s" } else { "" }
            ),
            "failed" => "Measuring changes the run: with the experiment's metrics the model \
                         ran differently from the same seed without them, so the results \
                         depend on what is measured and how often."
                .into(),
            _ => format!(
                "Whether measuring changes the run wasn't checked: {}.",
                self.note.as_deref().unwrap_or("no reason given")
            ),
        }
    }
}

/// What a check is kept for: the model's code, the engine, and what the experiment measures
/// and how. A change to any of them makes a new check.
pub fn check_key(code: &str, engine: &str, base: &Experiment) -> String {
    let mut h = Sha256::new();
    for part in [code, engine, &base.setup, &base.go, &base.exit_condition] {
        h.update(part.as_bytes());
        h.update([0]);
    }
    for m in &base.metrics {
        h.update(m.as_bytes());
        h.update([0]);
    }
    h.update([base.run_metrics_every_step as u8]);
    h.finalize().iter().map(|b| format!("{b:02x}")).collect()
}

/// The experiments the check runs, as a BehaviorSpace setup file.
#[derive(Debug, Clone)]
pub struct Plan {
    pub xml: String,
    pub without: String,
    pub with: String,
    /// One experiment per metric tried alone: (metric, experiment name).
    pub singles: Vec<(String, String)>,
    /// The experiment's metrics.
    pub metrics: Vec<String>,
    /// Metrics past [`MAX_SINGLE`], not tried alone.
    pub untried: usize,
}

/// One run of `base`'s first combination with `metrics`, at most [`MAX_STEPS`] steps.
fn one_run(base: &Experiment, name: &str, metrics: Vec<String>) -> Experiment {
    let first = base.runs().into_iter().next();
    let variables: Vec<Variable> = first
        .map(|r| {
            r.values
                .into_iter()
                .map(|(name, value)| Variable {
                    name,
                    values: vec![value],
                })
                .collect()
        })
        .unwrap_or_default();
    Experiment {
        name: name.to_owned(),
        repetitions: 1,
        time_limit: if base.time_limit > 0 {
            base.time_limit.min(MAX_STEPS)
        } else {
            MAX_STEPS
        },
        run_metrics_condition: String::new(),
        metrics,
        constants: variables.len(),
        variables,
        sub_experiments: Vec::new(),
        ..base.clone()
    }
}

pub fn plan(base: &Experiment) -> Plan {
    let without = "logos-measuring-without".to_owned();
    let with = "logos-measuring-with".to_owned();
    let probe = || PROBE.to_owned();
    let mut experiments = vec![
        one_run(base, &without, vec![probe()]),
        one_run(
            base,
            &with,
            base.metrics.iter().cloned().chain([probe()]).collect(),
        ),
    ];
    let mut singles = Vec::new();
    if base.metrics.len() > 1 {
        for (i, m) in base.metrics.iter().take(MAX_SINGLE).enumerate() {
            let name = format!("logos-measuring-only-{}", i + 1);
            experiments.push(one_run(base, &name, vec![m.clone(), probe()]));
            singles.push((m.clone(), name));
        }
    }
    let body: Vec<String> = experiments
        .iter()
        .map(|e| crate::design::experiment_xml_with_rows(e, &[], &[]))
        .collect();
    Plan {
        xml: format!(
            "<?xml version=\"1.0\" encoding=\"utf-8\"?>\n<experiments>\n{}\n</experiments>\n",
            body.join("\n")
        ),
        without,
        with,
        singles,
        metrics: base.metrics.clone(),
        untried: base.metrics.len().saturating_sub(MAX_SINGLE),
    }
}

/// The probe's values through a run (its last column), or why they can't be read.
fn probe_series(r: &LabRunResult) -> Result<Vec<(u64, String)>, String> {
    if let Some(e) = r.errors.first() {
        return Err(format!(
            "a run of the check stopped with an error: {}",
            e.message.lines().next().unwrap_or("")
        ));
    }
    if r.reason == LabRunEnd::Failed {
        return Err("a run of the check failed".into());
    }
    Ok(r.measurements
        .iter()
        .filter_map(|m| m.values.last().map(|c| (m.step, c.text.clone())))
        .collect())
}

/// Compares the runs: `without`, `with`, and the single-metric runs that ran, by experiment
/// name. Returns the outcome, the culprits and a note.
pub fn judge(
    plan: &Plan,
    run: &dyn Fn(&str) -> Result<LabRunResult, String>,
) -> (String, u64, Vec<String>, Option<String>) {
    let skipped = |why: String| ("skipped".to_owned(), 0, Vec::new(), Some(why));
    let without = match run(&plan.without).and_then(|r| probe_series(&r).map(|s| (r.steps, s))) {
        Ok(v) => v,
        Err(e) => return skipped(e),
    };
    let with = match run(&plan.with).and_then(|r| probe_series(&r)) {
        Ok(v) => v,
        Err(e) => return skipped(e),
    };
    let (steps, without) = without;
    if with == without {
        return ("passed".into(), steps, Vec::new(), None);
    }
    let mut culprits = Vec::new();
    let mut unknown = Vec::new();
    for (metric, name) in &plan.singles {
        match run(name).and_then(|r| probe_series(&r)) {
            Ok(s) if s != without => culprits.push(metric.clone()),
            Ok(_) => {}
            Err(_) => unknown.push(metric.clone()),
        }
    }
    // With one metric, it is the one.
    if plan.metrics.len() == 1 {
        culprits = plan.metrics.clone();
    }
    let mut notes = Vec::new();
    if !unknown.is_empty() {
        notes.push(format!(
            "{} couldn't be tried alone",
            unknown
                .iter()
                .map(|m| format!("`{m}`"))
                .collect::<Vec<_>>()
                .join(", ")
        ));
    }
    if plan.untried > 0 {
        notes.push(format!(
            "{} more metric{} weren't tried alone",
            plan.untried,
            if plan.untried == 1 { "" } else { "s" }
        ));
    }
    if culprits.is_empty() && plan.singles.len() > 1 {
        notes.push(
            "no metric changes the run alone; together they do, or one of them changes the \
             model's state"
                .into(),
        );
    }
    (
        "failed".into(),
        steps,
        culprits,
        (!notes.is_empty()).then(|| notes.join("; ")),
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::behaviorspace::find_experiment_full;
    use serde_json::json;

    fn base() -> Experiment {
        let xml = r#"<experiments><experiment name="sweep" repetitions="5" runMetricsEveryStep="true" timeLimit="200">
            <setup>setup</setup><go>go</go>
            <metrics><metric>count sheep</metric><metric>[energy] of one-of sheep</metric></metrics>
            <constants><enumeratedValueSet variable="grass?"><value value="true"></value><value value="false"></value></enumeratedValueSet>
            <steppedValueSet variable="n" first="10" step="10" last="30"></steppedValueSet></constants>
            </experiment></experiments>"#;
        find_experiment_full(xml, "sweep").unwrap()
    }

    #[test]
    fn the_plan_runs_the_first_combination_once_with_and_without_the_metrics() {
        let p = plan(&base());
        let without = find_experiment_full(&p.xml, &p.without).unwrap();
        assert_eq!(without.metrics, vec![PROBE.to_owned()]);
        assert_eq!(without.runs().len(), 1, "one combination, once");
        assert_eq!(without.time_limit, MAX_STEPS);
        assert_eq!(
            without.runs()[0].values,
            vec![
                ("grass?".to_owned(), "true".to_owned()),
                ("n".to_owned(), "10".to_owned())
            ]
        );
        let with = find_experiment_full(&p.xml, &p.with).unwrap();
        assert_eq!(with.metrics.len(), 3);
        assert_eq!(with.metrics.last().unwrap(), PROBE);
        assert!(with.run_metrics_every_step);
        assert_eq!(p.singles.len(), 2);
        let only = find_experiment_full(&p.xml, &p.singles[1].1).unwrap();
        assert_eq!(
            only.metrics,
            vec!["[energy] of one-of sheep".to_owned(), PROBE.to_owned()]
        );
    }

    fn result(probes: &[&str]) -> LabRunResult {
        LabRunResult::from_json(&json!({
            "runNumber": 1, "settings": [], "reason": "completed", "steps": probes.len() - 1,
            "measurements": probes.iter().enumerate().map(|(i, p)| json!({
                "step": i, "values": [{ "text": "1" }, { "text": p }],
            })).collect::<Vec<_>>(),
            "errors": [],
        }))
        .unwrap()
    }

    #[test]
    fn a_metric_that_moves_the_random_stream_is_named() {
        let p = plan(&base());
        let same = |name: &str| -> Result<LabRunResult, String> {
            Ok(match name {
                n if n.ends_with("-2") || n.ends_with("-with") => {
                    result(&["[10 0 7]", "[10 0 99]"])
                }
                _ => result(&["[10 0 7]", "[10 0 8]"]),
            })
        };
        let (outcome, steps, culprits, note) = judge(&p, &same);
        assert_eq!(outcome, "failed");
        assert_eq!(steps, 1);
        assert_eq!(culprits, vec!["[energy] of one-of sheep".to_owned()]);
        assert_eq!(note, None);
        let check = MeasuringCheck {
            outcome,
            seed: SEED,
            steps,
            culprits,
            note,
            key: "k".into(),
            checked: String::new(),
            engine: "native".into(),
        };
        assert!(
            check
                .sentence()
                .contains("`[energy] of one-of sheep` changes the model")
        );

        let (outcome, ..) = judge(&p, &|_| Ok(result(&["[10 0 7]"])));
        assert_eq!(outcome, "passed");
        let (outcome, _, _, note) = judge(&p, &|_| Err("no NetLogo".into()));
        assert_eq!(outcome, "skipped");
        assert_eq!(note.as_deref(), Some("no NetLogo"));
    }

    #[test]
    fn the_key_follows_the_code_and_the_metrics() {
        let b = base();
        let k = check_key("to go end", "native", &b);
        assert_eq!(k, check_key("to go end", "native", &b));
        assert_ne!(k, check_key("to go tick end", "native", &b));
        let mut fewer = b.clone();
        fewer.metrics.pop();
        assert_ne!(k, check_key("to go end", "native", &fewer));
    }
}

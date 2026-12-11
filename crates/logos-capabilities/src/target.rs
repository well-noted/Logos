//! `model.check_target`: whether the model reproduces a published result.
//! Code that runs isn't a replication: Janssen's chapter 5 shows generated Nowak and May code
//! that ran but didn't reproduce Figure 3. The caller states the target (a figure's pattern, a
//! table's numbers, a deterministic model's exact states) as reporters to read at given steps
//! and what each should be; the check runs the model in a world of its own on the native engine,
//! as `model.try_run` does, and reports a match or the first difference. It is a run, so it
//! asks first unless the chat runs freely.

use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant};

use logos_engine_native::Model;
use logos_engine_native::dump::dump;
use logos_experiment::native::observe;
use logos_nlogox::Nlogox;
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use serde_json::Value as Json;

use crate::native_engine::on_big_stack;
use crate::trial::{build, buttons, commands_of};
use crate::{CallError, Capability, Category, Context};

/// How long a check may take in all.
const TIME_LIMIT: Duration = Duration::from_secs(60);

/// The most steps a check runs.
const MAX_STEPS: u32 = 100_000;

#[derive(Debug, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct TargetParams {
    /// The published result the model should reproduce, in words, with its source ("Nowak and
    /// May 1992, Figure 3: from one defector in the centre, the share of cooperators settles
    /// near 0.32").
    pub target: String,
    /// A `.nlogox` path relative to the session's model folder; the session's model if left
    /// out.
    pub model: Option<String>,
    /// The commands that start a run; the model's setup button or `setup` if left out.
    pub setup: Option<String>,
    /// The commands for one step; the model's go button or `go` if left out.
    pub go: Option<String>,
    /// The random seed (default 42), so the check can be repeated.
    pub seed: Option<i32>,
    /// What the target says, as reporters read at given steps.
    pub checks: Vec<TargetCheck>,
}

#[derive(Debug, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct TargetCheck {
    /// The reporter, as the observer runs it (`count patches with [ cooperator? ] / count
    /// patches`).
    pub reporter: String,
    /// The steps to read it at: 0 is right after setup, n after the step has run n times.
    pub at: Vec<u32>,
    /// The values the target gives, one for each step in `at` or one for all: numbers, or text
    /// and true/false for exact states.
    #[serde(default)]
    pub expect: Vec<Json>,
    /// How far a number may be from the value expected (default 0: exactly).
    pub tolerance: Option<f64>,
    /// A range every reading must be in, for a pattern rather than numbers.
    pub min: Option<f64>,
    pub max: Option<f64>,
    /// A pattern over the readings in step order: `rising`, `falling` or `steady` (within the
    /// tolerance).
    pub trend: Option<String>,
}

#[derive(Debug, Serialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct TargetResult {
    pub target: String,
    /// Whether every check matched.
    pub matched: bool,
    /// What failed before the checks could be read: the model not building, or setup or a step
    /// failing.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub error: Option<String>,
    pub checks: Vec<CheckResult>,
    /// The steps that ran, and whether the step stopped itself before the last one needed.
    pub steps_run: u32,
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub stopped: bool,
    /// In a sentence: the match, or the first difference.
    pub summary: String,
}

#[derive(Debug, Serialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct CheckResult {
    pub reporter: String,
    pub at: Vec<u32>,
    /// The value at each step, as NetLogo prints it; none where the step wasn't reached or the
    /// reporter failed.
    pub got: Vec<Option<String>>,
    /// What the target says, in words.
    pub expected: String,
    pub matched: bool,
    /// The first difference, in words.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub difference: Option<String>,
}

pub struct ModelCheckTarget;

impl Capability for ModelCheckTarget {
    const NAME: &'static str = "model.check_target";
    const DESCRIPTION: &'static str = "Checks whether the model reproduces a published result: give the target in words with its source, and the checks that say it in numbers (reporters read at given steps, with the values, range or trend the paper gives: a figure's pattern, a table's numbers, a deterministic model's exact states). Runs the model in a world of its own on the native engine, as model.try_run does, and reports whether it matches or the first difference. Use it whenever you write or change a model to replicate a result, and report the match or the difference: code that runs isn't a replication until it passes.";
    const CATEGORIES: &'static [Category] = &[Category::Run];
    type Params = TargetParams;
    type Output = TargetResult;

    fn call(cx: &Context, p: TargetParams) -> Result<TargetResult, CallError> {
        if p.checks.is_empty() {
            return Err(CallError::new(
                crate::ErrorKind::InvalidParams,
                "give at least one check: a reporter, the steps to read it at, and what the target says it is",
            ));
        }
        for c in &p.checks {
            if c.at.is_empty() {
                return Err(CallError::new(
                    crate::ErrorKind::InvalidParams,
                    format!("the check of {} gives no steps to read it at", c.reporter),
                ));
            }
            if c.expect.is_empty() && c.min.is_none() && c.max.is_none() && c.trend.is_none() {
                return Err(CallError::new(
                    crate::ErrorKind::InvalidParams,
                    format!(
                        "the check of {} says nothing to compare with: give expect, min and max, or trend",
                        c.reporter
                    ),
                ));
            }
            if c.expect.len() > 1 && c.expect.len() != c.at.len() {
                return Err(CallError::new(
                    crate::ErrorKind::InvalidParams,
                    format!(
                        "the check of {} has {} expected values for {} steps",
                        c.reporter,
                        c.expect.len(),
                        c.at.len()
                    ),
                ));
            }
        }
        let path = cx.model(p.model.as_deref())?;
        let text = cx.host.text(&path).ok_or_else(|| {
            CallError::not_found(format!("cannot read {}", path.to_string_lossy()))
        })?;
        let nlogox = Nlogox::parse(text)
            .map_err(|e| CallError::failed(format!("not a model file NetLogo 7 can read: {e}")))?;
        let mut model = match build(cx, &path, &nlogox, p.seed.unwrap_or(42) as u32) {
            Ok(m) => m,
            Err(e) => return Ok(failed(&p, format!("the model can't be built: {e}"), 0)),
        };
        Ok(on_big_stack(|| check(&mut model, &nlogox, &p)))
    }

    fn summary(p: &TargetParams) -> String {
        let steps = p
            .checks
            .iter()
            .flat_map(|c| c.at.iter())
            .max()
            .unwrap_or(&0);
        format!(
            "Check the model against the target, running {steps} steps in a world of its own: {}",
            p.target
        )
    }
}

fn failed(p: &TargetParams, error: String, steps_run: u32) -> TargetResult {
    TargetResult {
        target: p.target.clone(),
        matched: false,
        summary: format!("Not checked: {error}."),
        error: Some(error),
        checks: Vec::new(),
        steps_run,
        stopped: false,
    }
}

fn check(model: &mut Model, nlogox: &Nlogox, p: &TargetParams) -> TargetResult {
    let halt = Arc::new(AtomicBool::new(false));
    let done = Arc::new(AtomicBool::new(false));
    model.set_halt(Some(halt.clone()));
    let watch = {
        let (halt, done) = (halt.clone(), done.clone());
        std::thread::spawn(move || {
            let end = Instant::now() + TIME_LIMIT;
            while !done.load(Ordering::Relaxed) {
                if Instant::now() >= end {
                    halt.store(true, Ordering::Relaxed);
                    return;
                }
                std::thread::sleep(Duration::from_millis(20));
            }
        })
    };
    let result = run_checks(model, nlogox, p, &halt);
    done.store(true, Ordering::Relaxed);
    let _ = watch.join();
    model.set_halt(None);
    result
}

fn run_checks(
    model: &mut Model,
    nlogox: &Nlogox,
    p: &TargetParams,
    halt: &AtomicBool,
) -> TargetResult {
    let message = |e: logos_engine_native::ModelError| {
        if halt.load(Ordering::Relaxed) {
            format!(
                "it didn't finish within {} seconds, so it was halted",
                TIME_LIMIT.as_secs()
            )
        } else {
            e.to_string()
        }
    };
    let (setup, go) = commands_of(model, &buttons(nlogox));
    let setup = p.setup.clone().or(setup);
    let go = p.go.clone().or(go);
    let last = p
        .checks
        .iter()
        .flat_map(|c| c.at.iter().copied())
        .max()
        .unwrap_or(0)
        .min(MAX_STEPS);
    // Readings by check, then by its steps.
    let mut got: Vec<Vec<Option<String>>> =
        p.checks.iter().map(|c| vec![None; c.at.len()]).collect();
    let read = |model: &mut Model, step: u32, got: &mut Vec<Vec<Option<String>>>| {
        for (i, c) in p.checks.iter().enumerate() {
            for (j, at) in c.at.iter().enumerate() {
                if *at == step {
                    got[i][j] = observe(model, &c.reporter)
                        .ok()
                        .map(|v| dump(model.world(), &v, false));
                }
            }
        }
    };
    if model.program().procedure("startup").is_some()
        && let Err(e) = model.run("startup")
    {
        return failed(p, format!("startup failed: {}", message(e)), 0);
    }
    if let Some(s) = &setup
        && let Err(e) = model.run(s)
    {
        return failed(p, format!("setup failed: {}", message(e)), 0);
    }
    read(model, 0, &mut got);
    let mut steps_run = 0;
    let mut stopped = false;
    if last > 0 {
        let Some(go) = &go else {
            return failed(
                p,
                "the model has no go button or go procedure; give the step's commands as go".into(),
                0,
            );
        };
        while steps_run < last {
            match model.run(go) {
                Ok(stop) => {
                    steps_run += 1;
                    read(model, steps_run, &mut got);
                    if stop {
                        stopped = steps_run < last;
                        break;
                    }
                }
                Err(e) => {
                    return failed(
                        p,
                        format!("step {} failed: {}", steps_run + 1, message(e)),
                        steps_run,
                    );
                }
            }
        }
    }
    let checks: Vec<CheckResult> = p
        .checks
        .iter()
        .zip(got)
        .map(|(c, got)| compare(c, got, steps_run))
        .collect();
    let matched = checks.iter().all(|c| c.matched);
    let summary = if matched {
        format!(
            "Matches the target: all {} checks pass ({}).",
            checks.len(),
            p.target
        )
    } else {
        let wrong: Vec<&CheckResult> = checks.iter().filter(|c| !c.matched).collect();
        format!(
            "Doesn't match the target ({}): {}{}",
            p.target,
            wrong[0].difference.as_deref().unwrap_or(""),
            if wrong.len() > 1 {
                format!(" ({} of {} checks differ)", wrong.len(), checks.len())
            } else {
                String::new()
            }
        )
    };
    TargetResult {
        target: p.target.clone(),
        matched,
        error: None,
        checks,
        steps_run,
        stopped,
        summary,
    }
}

fn number(v: &Json) -> Option<f64> {
    v.as_f64()
        .or_else(|| v.as_str().and_then(|s| s.trim().parse().ok()))
}

/// A JSON value as NetLogo prints it: `true`, `cooperate`, `3`.
fn shown(v: &Json) -> String {
    match v {
        Json::String(s) => s.clone(),
        other => other.to_string(),
    }
}

fn compare(c: &TargetCheck, got: Vec<Option<String>>, steps_run: u32) -> CheckResult {
    let tolerance = c.tolerance.unwrap_or(0.0).abs();
    let mut parts = Vec::new();
    if !c.expect.is_empty() {
        let values: Vec<String> = c.expect.iter().map(shown).collect();
        parts.push(if tolerance > 0.0 {
            format!("{} (within {tolerance})", values.join(", "))
        } else {
            values.join(", ")
        });
    }
    if c.min.is_some() || c.max.is_some() {
        parts.push(format!(
            "between {} and {}",
            c.min.map_or("any".into(), |x| x.to_string()),
            c.max.map_or("any".into(), |x| x.to_string())
        ));
    }
    if let Some(t) = &c.trend {
        parts.push(t.clone());
    }
    let expected = parts.join("; ");
    let mut difference = None;
    let mut differ = |d: String| {
        difference.get_or_insert(d);
    };
    for (j, at) in c.at.iter().enumerate() {
        let Some(value) = &got[j] else {
            differ(if *at > steps_run {
                format!(
                    "{} at step {at} wasn't read: the model stopped after {steps_run} steps",
                    c.reporter
                )
            } else {
                format!("{} at step {at} couldn't be reported", c.reporter)
            });
            continue;
        };
        let x = value.trim().parse::<f64>().ok();
        if let Some(e) = c.expect.get(if c.expect.len() == 1 { 0 } else { j }) {
            let same = match (number(e), x) {
                (Some(e), Some(x)) => (x - e).abs() <= tolerance,
                _ => value.trim().trim_matches('"') == shown(e),
            };
            if !same {
                differ(format!(
                    "{} at step {at} is {value}, the target says {}",
                    c.reporter,
                    shown(e)
                ));
            }
        }
        if let Some(x) = x {
            if c.min.is_some_and(|m| x < m) || c.max.is_some_and(|m| x > m) {
                differ(format!(
                    "{} at step {at} is {value}, outside {}",
                    c.reporter,
                    parts[if c.expect.is_empty() { 0 } else { 1 }]
                ));
            }
        } else if c.min.is_some() || c.max.is_some() || c.trend.is_some() {
            differ(format!(
                "{} at step {at} is {value}, not a number",
                c.reporter
            ));
        }
    }
    if let Some(t) = &c.trend {
        let xs: Vec<f64> = got
            .iter()
            .filter_map(|g| g.as_ref()?.trim().parse().ok())
            .collect();
        if xs.len() >= 2 {
            let (first, last) = (xs[0], xs[xs.len() - 1]);
            let spread = xs.iter().cloned().fold(f64::MIN, f64::max)
                - xs.iter().cloned().fold(f64::MAX, f64::min);
            let ok = match t.as_str() {
                "rising" => xs.windows(2).all(|w| w[1] >= w[0] - tolerance) && last > first,
                "falling" => xs.windows(2).all(|w| w[1] <= w[0] + tolerance) && last < first,
                "steady" => spread <= tolerance,
                other => {
                    differ(format!(
                        "the trend {other} isn't one of rising, falling, steady"
                    ));
                    true
                }
            };
            if !ok {
                let shown: Vec<String> = xs.iter().map(|x| x.to_string()).collect();
                differ(format!(
                    "{} isn't {t} over steps {:?}: {}",
                    c.reporter,
                    c.at,
                    shown.join(", ")
                ));
            }
        }
    }
    CheckResult {
        reporter: c.reporter.clone(),
        at: c.at.clone(),
        matched: difference.is_none(),
        difference,
        expected,
        got,
    }
}

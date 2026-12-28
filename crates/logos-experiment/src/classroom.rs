//! Classroom experiments: a one-factor sweep made in one step, the per-value summary of its
//! runs (mean, standard deviation, minimum and maximum of each metric's final value) with a
//! chart, the person's notes (hypothesis, reasoning, answers), and instructor presets that
//! pre-fill an experiment and lock sliders.
//!
//! Notes and presets live in `<model name>.experiments.toml` beside the design:
//! `[experiments.<name>.notes]`, `[presets.<name>]`, and `preset = "<name>"` in an experiment's
//! table for the preset it was made from. The `.nlogox` keeps only BehaviorSpace's settings.

use logos_bridge_client::protocol::{LabRunResult, NlValue};
use logos_nlogox::Nlogox;
use serde::{Deserialize, Serialize};
use toml_edit::{Array, ArrayOfTables, DocumentMut, InlineTable, Item, Table, value};

use crate::behaviorspace::Experiment;

// ---- the one-factor sweep -----------------------------------------------------------------

/// One slider (or other global) over a few values, repeated, stopped at a tick or by the model,
/// measured at the end of each run.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct OneFactor {
    pub name: String,
    pub parameter: String,
    /// NetLogo literals, as BehaviorSpace writes them.
    pub values: Vec<String>,
    /// Runs per value, each with its own seed: `random-seed` is swept over 1 to this, so every
    /// run's seed is recorded and the run can be repeated exactly.
    pub repetitions: u64,
    /// The tick the runs stop at; 0 lets the model stop itself (its `go` calls `stop`).
    pub stop_tick: u64,
    /// Reporters measured at the end of each run.
    pub metrics: Vec<String>,
    #[serde(default = "default_setup")]
    pub setup: String,
    #[serde(default = "default_go")]
    pub go: String,
    /// Commands run once before the runs, before any setting is made; none when empty.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub pre_experiment: String,
    /// When true, a run ends; it is asked before each `go`, the first included. None when empty.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub exit_condition: String,
    /// Globals held at one value in every run (a preset's locked sliders).
    #[serde(default)]
    pub constants: Vec<LockedValue>,
}

fn default_setup() -> String {
    "setup".into()
}
fn default_go() -> String {
    "go".into()
}

/// Adds `spec` to the model's BehaviorSpace experiments.
pub fn add_one_factor(n: &mut Nlogox, spec: &OneFactor) -> Result<(), String> {
    let name = spec.name.trim();
    if name.is_empty() {
        return Err("give the experiment a name".into());
    }
    if n.experiment_index(name).is_some() {
        return Err(format!("the model already has an experiment named {name}"));
    }
    if spec.parameter.trim().is_empty() || spec.values.is_empty() {
        return Err("choose the slider to vary and at least one value".into());
    }
    let metrics: Vec<String> = spec
        .metrics
        .iter()
        .map(|m| m.trim().to_owned())
        .filter(|m| !m.is_empty())
        .collect();
    if metrics.is_empty() {
        return Err("choose at least one monitor or reporter to record".into());
    }
    if n.section("experiments").is_none() {
        n.insert_element(&[], None, "<experiments/>")
            .map_err(|e| e.to_string())?;
    }
    let section = n
        .section_path("experiments")
        .ok_or_else(|| "the model has no <experiments> section".to_owned())?;
    let escaped = logos_nlogox::text::encode_attribute(name, b'"');
    let limit = if spec.stop_tick > 0 {
        format!(" timeLimit=\"{}\"", spec.stop_tick)
    } else {
        String::new()
    };
    let part = |tag: &str, text: &str| {
        if text.trim().is_empty() {
            String::new()
        } else {
            format!("  <{tag}>{tag}</{tag}>\n")
        }
    };
    let pre = part("preExperiment", &spec.pre_experiment);
    let exit = part("exitCondition", &spec.exit_condition);
    let xml = format!(
        "<experiment name=\"{escaped}\" repetitions=\"1\" sequentialRunOrder=\"true\" runMetricsEveryStep=\"false\"{limit}>\n\
         {pre}  <setup>setup</setup>\n  \
         <go>go</go>\n\
         {exit}  <metrics>\n    \
           <metric>ticks</metric>\n  \
         </metrics>\n  \
         <constants/>\n\
         </experiment>"
    );
    n.insert_element(&section, None, &xml)
        .map_err(|e| e.to_string())?;
    let idx = n
        .experiment_index(name)
        .ok_or_else(|| format!("experiment {name} not found after adding it"))?;
    let e = |r: Result<(), logos_nlogox::ExperimentEditError>| r.map_err(|e| e.to_string());
    e(n.set_experiment_text(idx, "setup", &spec.setup))?;
    e(n.set_experiment_text(idx, "go", &spec.go))?;
    if !pre.is_empty() {
        e(n.set_experiment_text(idx, "preExperiment", &spec.pre_experiment))?;
    }
    if !exit.is_empty() {
        e(n.set_experiment_text(idx, "exitCondition", &spec.exit_condition))?;
    }
    e(n.set_experiment_metrics(idx, &metrics))?;
    e(n.set_experiment_values(idx, spec.parameter.trim(), &spec.values))?;
    let seeds: Vec<String> = (1..=spec.repetitions.max(1))
        .map(|i| i.to_string())
        .collect();
    e(n.set_experiment_values(idx, SEED, &seeds))?;
    for c in &spec.constants {
        if !c.name.eq_ignore_ascii_case(spec.parameter.trim()) {
            e(n.set_experiment_values(idx, &c.name, std::slice::from_ref(&c.value)))?;
        }
    }
    Ok(())
}

// ---- the summary --------------------------------------------------------------------------

/// The name the summary gives the tick each run stopped at, beside the experiment's metrics.
pub const FINAL_TICK: &str = "final tick";

/// One run's settings and its metrics' final values (numbers; `None` for a value that isn't).
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct RunFinal {
    pub run: u64,
    pub settings: Vec<(String, String)>,
    pub steps: u64,
    pub values: Vec<Option<f64>>,
}

/// Each saved run's final values, in run order.
pub fn finals(runs: &[LabRunResult]) -> Vec<RunFinal> {
    let mut out: Vec<RunFinal> = runs
        .iter()
        .map(|r| RunFinal {
            run: r.run_number,
            settings: r
                .settings
                .iter()
                .map(|s| (s.name.clone(), s.cell.text.clone()))
                .collect(),
            steps: r.steps,
            values: r
                .measurements
                .last()
                .map(|m| {
                    m.values
                        .iter()
                        .map(|c| match &c.value {
                            Ok(NlValue::Number(x)) if x.is_finite() => Some(*x),
                            _ => c.text.trim().parse::<f64>().ok().filter(|x| x.is_finite()),
                        })
                        .collect()
                })
                .unwrap_or_default(),
        })
        .collect();
    out.sort_by_key(|r| r.run);
    out
}

/// The variable BehaviorSpace seeds each run from; a sweep's repetitions are its values.
pub const SEED: &str = "random-seed";

/// The variables whose value differs between runs, in the runs' order, but the seed.
pub fn varied(runs: &[RunFinal]) -> Vec<String> {
    let Some(first) = runs.first() else {
        return Vec::new();
    };
    first
        .settings
        .iter()
        .enumerate()
        .filter(|(i, (n, v))| {
            !n.eq_ignore_ascii_case(SEED)
                && runs
                    .iter()
                    .any(|r| r.settings.get(*i).is_some_and(|s| &s.1 != v))
        })
        .map(|(_, (n, _))| n.clone())
        .collect()
}

/// Mean, standard deviation (of a sample, `n - 1`), minimum and maximum.
#[derive(Debug, Clone, Copy, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Stats {
    pub n: usize,
    pub mean: f64,
    /// `None` with fewer than two values.
    pub sd: Option<f64>,
    pub min: f64,
    pub max: f64,
}

impl Stats {
    pub fn of(values: &[f64]) -> Option<Stats> {
        if values.is_empty() {
            return None;
        }
        let n = values.len();
        let mean = values.iter().sum::<f64>() / n as f64;
        let sd = (n > 1).then(|| {
            (values.iter().map(|v| (v - mean).powi(2)).sum::<f64>() / (n - 1) as f64).sqrt()
        });
        Some(Stats {
            n,
            mean,
            sd,
            min: values.iter().copied().fold(f64::INFINITY, f64::min),
            max: values.iter().copied().fold(f64::NEG_INFINITY, f64::max),
        })
    }
}

/// The runs at one value of the parameter.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Group {
    /// The value as BehaviorSpace writes it.
    pub value: String,
    pub runs: Vec<u64>,
    /// Per metric (in [`Summary::metrics`] order): each run's final value.
    pub points: Vec<Vec<Option<f64>>>,
    /// Per metric: the statistics of its numbers, `None` when there are none.
    pub stats: Vec<Option<Stats>>,
}

/// The per-value summary of a one-factor sweep.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Summary {
    pub parameter: String,
    /// The experiment's metrics, then [`FINAL_TICK`].
    pub metrics: Vec<String>,
    pub groups: Vec<Group>,
    /// Other variables that differ between runs, which the groups mix.
    pub also_varied: Vec<String>,
}

/// Summarizes `runs` by the value of `parameter`. The groups are in numeric order when every
/// value is a number, else in the order the runs first give them.
pub fn summarize(runs: &[RunFinal], metrics: &[String], parameter: &str) -> Summary {
    let mut names: Vec<String> = metrics.to_vec();
    names.push(FINAL_TICK.to_owned());
    let value_of = |r: &RunFinal| {
        r.settings
            .iter()
            .find(|(n, _)| n.eq_ignore_ascii_case(parameter))
            .map(|(_, v)| v.clone())
            .unwrap_or_default()
    };
    let mut values: Vec<String> = Vec::new();
    for r in runs {
        let v = value_of(r);
        if !values.contains(&v) {
            values.push(v);
        }
    }
    let numeric: Option<Vec<f64>> = values
        .iter()
        .map(|v| v.trim().parse::<f64>().ok())
        .collect();
    if let Some(nums) = numeric {
        let mut order: Vec<usize> = (0..values.len()).collect();
        order.sort_by(|&a, &b| nums[a].total_cmp(&nums[b]));
        values = order.into_iter().map(|i| values[i].clone()).collect();
    }
    let groups = values
        .into_iter()
        .map(|value| {
            let members: Vec<&RunFinal> = runs.iter().filter(|r| value_of(r) == value).collect();
            let points: Vec<Vec<Option<f64>>> = (0..names.len())
                .map(|m| {
                    members
                        .iter()
                        .map(|r| {
                            if m == metrics.len() {
                                Some(r.steps as f64)
                            } else {
                                r.values.get(m).copied().flatten()
                            }
                        })
                        .collect()
                })
                .collect();
            let stats = points
                .iter()
                .map(|p| Stats::of(&p.iter().flatten().copied().collect::<Vec<_>>()))
                .collect();
            Group {
                value,
                runs: members.iter().map(|r| r.run).collect(),
                points,
                stats,
            }
        })
        .collect();
    Summary {
        parameter: parameter.to_owned(),
        metrics: names,
        groups,
        also_varied: varied(runs)
            .into_iter()
            .filter(|v| !v.eq_ignore_ascii_case(parameter))
            .collect(),
    }
}

/// A number for a table: up to four decimals, without trailing zeros.
pub fn fmt_number(x: f64) -> String {
    if x.fract() == 0.0 && x.abs() < 1e15 {
        return format!("{}", x as i64);
    }
    let s = if x.abs() >= 1e6 || x.abs() < 1e-3 {
        format!("{x:.4e}")
    } else {
        format!("{x:.4}")
    };
    if s.contains('e') {
        s
    } else {
        s.trim_end_matches('0').trim_end_matches('.').to_owned()
    }
}

/// The decimals a measure's numbers read well with, from their size: none when they are
/// all whole or reach 1000, one from 100, two below that, and two significant figures for
/// numbers all under 0.1.
pub fn decimals_for(values: &[f64]) -> usize {
    let finite: Vec<f64> = values.iter().copied().filter(|x| x.is_finite()).collect();
    if finite.iter().all(|x| x.fract() == 0.0) {
        return 0;
    }
    let big = finite.iter().fold(0.0f64, |m, x| m.max(x.abs()));
    if big >= 1000.0 {
        0
    } else if big >= 100.0 {
        1
    } else if big >= 0.1 {
        2
    } else {
        // 0.0123 has its first figure at the second decimal: show to the third.
        (1.0 - big.log10().floor()).clamp(2.0, 8.0) as usize
    }
}

/// `x` with `decimals` decimals, so a column of a measure reads alike ("90.00" beside "95.80").
pub fn fmt_fixed(x: f64, decimals: usize) -> String {
    if !x.is_finite() {
        return "–".into();
    }
    if decimals == 0 && x.fract() == 0.0 && x.abs() < 1e15 {
        return format!("{}", x as i64);
    }
    let s = format!("{x:.decimals$}");
    // "-0.00" reads as nought.
    if s.trim_start_matches('-')
        .chars()
        .all(|c| c == '0' || c == '.')
    {
        s.trim_start_matches('-').to_owned()
    } else {
        s
    }
}

// ---- the chart ----------------------------------------------------------------------------

/// The colors of a chart: CSS colors, or `var(...)`s for the app's themes.
#[derive(Debug, Clone, Copy)]
pub struct ChartStyle {
    pub text: &'static str,
    pub muted: &'static str,
    pub grid: &'static str,
    pub point: &'static str,
    pub mean: &'static str,
}

impl ChartStyle {
    /// Fixed colors, for a report.
    pub const PRINT: ChartStyle = ChartStyle {
        text: "#1f2328",
        muted: "#59636e",
        grid: "#d1d9e0",
        point: "#0969da",
        mean: "#bc4c00",
    };
    /// The app's theme colors.
    pub const APP: ChartStyle = ChartStyle {
        text: "var(--text)",
        muted: "var(--text-muted)",
        grid: "var(--border)",
        point: "var(--syn-number)",
        mean: "var(--warning)",
    };
}

fn xml(s: &str) -> String {
    s.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;")
}

fn ticks(lo: f64, hi: f64) -> Vec<f64> {
    let span = (hi - lo).max(f64::EPSILON);
    let raw = span / 4.0;
    let mag = 10f64.powf(raw.log10().floor());
    let step = [1.0, 2.0, 2.5, 5.0, 10.0]
        .iter()
        .map(|m| m * mag)
        .find(|s| span / s <= 5.0)
        .unwrap_or(10.0 * mag);
    let mut out = Vec::new();
    let mut t = (lo / step).floor() * step;
    while t <= hi + step * 0.5 && out.len() < 12 {
        out.push(t);
        t += step;
    }
    out
}

/// Metric `m` of `s` against the parameter: each run's final value as a point, the mean of
/// each value as a bar, and a line through the means. The parameter's values are evenly
/// spaced, in the summary's order. `None` when the metric has no numbers.
pub fn chart_svg(s: &Summary, m: usize, style: ChartStyle) -> Option<String> {
    let all: Vec<f64> = s
        .groups
        .iter()
        .flat_map(|g| g.points.get(m).into_iter().flatten().flatten().copied())
        .collect();
    if all.is_empty() {
        return None;
    }
    let metric = s.metrics.get(m)?;
    let (w, h) = (560.0, 300.0);
    let (left, right, top, bottom) = (64.0, 16.0, 16.0, 52.0);
    let mut lo = all.iter().copied().fold(f64::INFINITY, f64::min);
    let mut hi = all.iter().copied().fold(f64::NEG_INFINITY, f64::max);
    if lo == hi {
        lo -= lo.abs().max(1.0) * 0.5;
        hi += hi.abs().max(1.0) * 0.5;
    }
    let ts = ticks(lo, hi);
    let (lo, hi) = (
        ts.first().copied().unwrap_or(lo).min(lo),
        ts.last().copied().unwrap_or(hi).max(hi),
    );
    let y = |v: f64| top + (h - top - bottom) * (1.0 - (v - lo) / (hi - lo));
    let k = s.groups.len().max(1) as f64;
    let band = (w - left - right) / k;
    let x = |i: usize| left + band * (i as f64 + 0.5);
    let mut out = format!(
        "<svg xmlns=\"http://www.w3.org/2000/svg\" viewBox=\"0 0 {w} {h}\" width=\"{w}\" height=\"{h}\" \
         font-family=\"sans-serif\" font-size=\"12\" role=\"img\" aria-label=\"{} against {}: each run's final value and the mean\">\n",
        xml(metric),
        xml(&s.parameter)
    );
    for t in &ts {
        let ty = y(*t);
        out.push_str(&format!(
            "<line x1=\"{left}\" x2=\"{}\" y1=\"{ty:.1}\" y2=\"{ty:.1}\" stroke=\"{}\" stroke-width=\"1\"/>\n\
             <text x=\"{}\" y=\"{:.1}\" text-anchor=\"end\" fill=\"{}\">{}</text>\n",
            w - right,
            style.grid,
            left - 6.0,
            ty + 4.0,
            style.muted,
            xml(&fmt_number(*t))
        ));
    }
    let mut means = Vec::new();
    for (i, g) in s.groups.iter().enumerate() {
        let cx = x(i);
        out.push_str(&format!(
            "<text x=\"{cx:.1}\" y=\"{}\" text-anchor=\"middle\" fill=\"{}\">{}</text>\n",
            h - bottom + 18.0,
            style.text,
            xml(g.value.trim_matches('"'))
        ));
        let pts: Vec<f64> = g
            .points
            .get(m)
            .into_iter()
            .flatten()
            .flatten()
            .copied()
            .collect();
        // Points spread across part of the band so equal values stay apart.
        let spread = (band * 0.4).min(48.0);
        // The mean first, so the points stay visible on it.
        if let Some(Some(st)) = g.stats.get(m) {
            let my = y(st.mean);
            means.push((cx, my));
            out.push_str(&format!(
                "<line x1=\"{:.1}\" x2=\"{:.1}\" y1=\"{my:.1}\" y2=\"{my:.1}\" stroke=\"{}\" stroke-width=\"3\"><title>mean {}</title></line>\n",
                cx - spread * 0.5 - 8.0,
                cx + spread * 0.5 + 8.0,
                style.mean,
                xml(&fmt_number(st.mean))
            ));
        }
        for (j, v) in pts.iter().enumerate() {
            let dx = if pts.len() > 1 {
                spread * (j as f64 / (pts.len() - 1) as f64 - 0.5)
            } else {
                0.0
            };
            out.push_str(&format!(
                "<circle cx=\"{:.1}\" cy=\"{:.1}\" r=\"4\" fill=\"{}\" fill-opacity=\"0.75\"><title>{}</title></circle>\n",
                cx + dx,
                y(*v),
                style.point,
                xml(&fmt_number(*v))
            ));
        }
    }
    if means.len() > 1 {
        let path: Vec<String> = means
            .iter()
            .map(|(a, b)| format!("{a:.1},{b:.1}"))
            .collect();
        out.push_str(&format!(
            "<polyline points=\"{}\" fill=\"none\" stroke=\"{}\" stroke-width=\"1.5\" stroke-dasharray=\"4 3\"/>\n",
            path.join(" "),
            style.mean
        ));
    }
    out.push_str(&format!(
        "<line x1=\"{left}\" x2=\"{left}\" y1=\"{top}\" y2=\"{}\" stroke=\"{}\"/>\n\
         <text x=\"{:.1}\" y=\"{}\" text-anchor=\"middle\" fill=\"{}\">{}</text>\n\
         <text transform=\"translate(14 {:.1}) rotate(-90)\" text-anchor=\"middle\" fill=\"{}\">{}</text>\n\
         </svg>\n",
        h - bottom,
        style.muted,
        left + (w - left - right) / 2.0,
        h - 10.0,
        style.text,
        xml(&s.parameter),
        top + (h - top - bottom) / 2.0,
        style.text,
        xml(metric)
    ));
    Some(out)
}

// ---- notes --------------------------------------------------------------------------------

/// One answer, to a preset's question or free-form (an empty question).
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Answer {
    #[serde(default)]
    pub question: String,
    #[serde(default)]
    pub answer: String,
}

/// What the person wrote about an experiment, saved with it.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Notes {
    #[serde(default)]
    pub hypothesis: String,
    #[serde(default)]
    pub reasoning: String,
    #[serde(default)]
    pub answers: Vec<Answer>,
}

impl Notes {
    pub fn is_empty(&self) -> bool {
        self.hypothesis.trim().is_empty()
            && self.reasoning.trim().is_empty()
            && self
                .answers
                .iter()
                .all(|a| a.answer.trim().is_empty() && a.question.trim().is_empty())
    }

    /// Reads `[experiments.<name>.notes]`.
    pub fn from_doc(doc: &DocumentMut, experiment: &str) -> Notes {
        let Some(t) = doc
            .get("experiments")
            .and_then(|e| e.get(experiment))
            .and_then(|e| e.get("notes"))
            .and_then(Item::as_table_like)
        else {
            return Notes::default();
        };
        let text = |k: &str| t.get(k).and_then(Item::as_str).unwrap_or("").to_owned();
        let answers = match t.get("answers") {
            Some(Item::ArrayOfTables(a)) => a
                .iter()
                .map(|x| Answer {
                    question: x
                        .get("question")
                        .and_then(Item::as_str)
                        .unwrap_or("")
                        .into(),
                    answer: x.get("answer").and_then(Item::as_str).unwrap_or("").into(),
                })
                .collect(),
            _ => Vec::new(),
        };
        Notes {
            hypothesis: text("hypothesis"),
            reasoning: text("reasoning"),
            answers,
        }
    }

    /// Writes `[experiments.<name>.notes]`, or removes it when there is nothing to keep.
    pub fn to_doc(&self, doc: &mut DocumentMut, experiment: &str) {
        let Some(exp) = doc
            .get_mut("experiments")
            .and_then(Item::as_table_mut)
            .and_then(|t| t.get_mut(experiment))
            .and_then(Item::as_table_mut)
        else {
            return;
        };
        if self.is_empty() {
            exp.remove("notes");
            return;
        }
        let mut t = Table::new();
        t["hypothesis"] = value(self.hypothesis.as_str());
        t["reasoning"] = value(self.reasoning.as_str());
        let mut answers = ArrayOfTables::new();
        for a in &self.answers {
            let mut at = Table::new();
            at["question"] = value(a.question.as_str());
            at["answer"] = value(a.answer.as_str());
            answers.push(at);
        }
        if !answers.is_empty() {
            t["answers"] = Item::ArrayOfTables(answers);
        }
        exp["notes"] = Item::Table(t);
    }
}

// ---- presets ------------------------------------------------------------------------------

/// A global held at one value: a preset's locked slider.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct LockedValue {
    pub name: String,
    /// A NetLogo literal.
    pub value: String,
}

/// A parameter a preset varies: the values it starts with, and the range the person may choose
/// values in.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PresetParameter {
    pub name: String,
    #[serde(default)]
    pub values: Vec<String>,
    #[serde(default)]
    pub min: Option<f64>,
    #[serde(default)]
    pub max: Option<f64>,
}

/// A setting a student may choose to vary, in a part where the student chooses: the
/// values it starts with and the range they may choose in, and the value it is held at when
/// another one is chosen.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PresetChoice {
    pub name: String,
    #[serde(default)]
    pub values: Vec<String>,
    #[serde(default)]
    pub min: Option<f64>,
    #[serde(default)]
    pub max: Option<f64>,
    /// A NetLogo literal.
    #[serde(default)]
    pub value: String,
}

/// An instructor's preset: what an experiment made from it starts with, which sliders it locks,
/// and the questions the student answers.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Preset {
    pub name: String,
    #[serde(default)]
    pub instructions: String,
    #[serde(default)]
    pub parameters: Vec<PresetParameter>,
    #[serde(default)]
    pub locked: Vec<LockedValue>,
    #[serde(default)]
    pub metrics: Vec<String>,
    #[serde(default = "default_repetitions")]
    pub repetitions: u64,
    /// 0 lets the model stop itself.
    #[serde(default)]
    pub stop_tick: u64,
    #[serde(default)]
    pub questions: Vec<String>,
    /// A part where the student chooses: the settings they may choose one of to vary,
    /// with `parameters` empty. Before the choice none of them is locked; after it the chosen
    /// one is varied and the others held at their values ([`Preset::with_choice`]).
    #[serde(default)]
    pub choices: Vec<PresetChoice>,
    /// An experiment Logos runs, or an observation the student makes: running the model
    /// themselves on the Interface tab and taking snapshots.
    #[serde(default)]
    pub kind: PartKind,
    /// In an observation part, the snapshots it names, each with its questions; empty for
    /// snapshots the student takes as they like, with the part's questions.
    #[serde(default)]
    pub snapshots: Vec<SnapshotSpec>,
    /// Questions the student answers by choosing one of a few options: the variable to
    /// record ("Choose one of the variables below"), the hypothesis to support. Each is also in
    /// `questions`, so its answer is kept as any other.
    #[serde(default)]
    pub picks: Vec<Pick>,
    /// The outline the instructor's document has the student fill in, in its order: the
    /// fields, the table of runs, the grid of measures and the questions. Empty when the import
    /// found no form; the exported document then has no outline for the part.
    #[serde(default)]
    pub form: Vec<FormItem>,
    /// In an experiment part, the pictures of the view it asks for: at a tick of chosen
    /// runs, or at their end, with the monitors. Logos takes them by running those runs again on
    /// the Interface tab from their seeds.
    #[serde(default)]
    pub pictures: Vec<PictureSpec>,
    /// What the student must have done before Run: of
    /// [`RUN_NEEDS`]; `None` for all of them.
    #[serde(default)]
    pub before_run: Option<Vec<String>>,
    /// What makes the part complete, before the next part and Submit: of [`NEXT_NEEDS`]; `None`
    /// for all of them.
    #[serde(default)]
    pub before_next: Option<Vec<String>>,
    /// Keep the hypothesis and reasoning once the runs start: changing them asks first, and the
    /// submission and its check show them as they were at Run.
    #[serde(default)]
    pub keep_hypothesis: bool,
    /// The instructor's answer key: an expected answer for some
    /// of the questions, with a tolerance for a number. It stays in the instructor's settings:
    /// the assignment package leaves it out, and the check page marks the submitted answers.
    #[serde(default)]
    pub keys: Vec<AnswerKey>,
}

/// An expected answer to one of a preset's questions. With a `tolerance`, the answer is a number
/// that may be off by at most that much (or by that percent of the expected value, with
/// `percent`); without one, the answer must match the expected text, ignoring case and spaces.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AnswerKey {
    pub question: String,
    #[serde(default)]
    pub expected: String,
    #[serde(default)]
    pub tolerance: Option<f64>,
    #[serde(default)]
    pub percent: bool,
}

/// How a submitted answer compares with its key.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Mark {
    /// The number is within the tolerance, or the text matches.
    Within,
    /// The number is outside the tolerance, or the text differs.
    Outside,
    /// A number was expected and the answer has none, or several: the instructor reads it.
    Review,
    /// No answer was given.
    Missing,
}

/// One question's answer marked against its key, for the check page.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct MarkedAnswer {
    pub question: String,
    pub answer: String,
    pub expected: String,
    /// The tolerance in words ("± 5", "± 10 %"), empty for a text answer.
    pub tolerance: String,
    pub mark: Mark,
    /// Why, in a few words: "off by 12, more than 5", "two numbers in the answer".
    pub note: String,
}

/// The numbers written in `text`: an optional sign, digits with an optional decimal point and
/// exponent. A comma separates numbers ("1,5" is two), so "1,234" asks for review.
pub fn numbers_in(text: &str) -> Vec<f64> {
    let b = text.as_bytes();
    let mut out = Vec::new();
    let mut i = 0;
    while i < b.len() {
        let start = i;
        let mut j = i;
        if (b[j] == b'-' || b[j] == b'+') && j + 1 < b.len() {
            j += 1;
        }
        let digits_from = j;
        while j < b.len() && b[j].is_ascii_digit() {
            j += 1;
        }
        let mut has_digits = j > digits_from;
        if j < b.len() && b[j] == b'.' {
            let k = j + 1;
            let mut m = k;
            while m < b.len() && b[m].is_ascii_digit() {
                m += 1;
            }
            if m > k {
                has_digits = true;
                j = m;
            } else if has_digits {
                j = k;
            }
        }
        if !has_digits {
            i = start + 1;
            continue;
        }
        if j < b.len() && (b[j] == b'e' || b[j] == b'E') {
            let mut k = j + 1;
            if k < b.len() && (b[k] == b'-' || b[k] == b'+') {
                k += 1;
            }
            let e = k;
            while k < b.len() && b[k].is_ascii_digit() {
                k += 1;
            }
            if k > e {
                j = k;
            }
        }
        // A sign counts only at the start or after a space or bracket, not in "3-4".
        let signed = b[start] == b'-' || b[start] == b'+';
        let from = if signed && start > 0 && !b"( [".contains(&b[start - 1]) {
            start + 1
        } else {
            start
        };
        if let Ok(v) = text[from..j].parse::<f64>() {
            out.push(v);
        }
        i = j;
    }
    out
}

impl AnswerKey {
    /// Whether this key marks anything: an expected answer is written.
    pub fn is_set(&self) -> bool {
        !self.expected.trim().is_empty()
    }

    /// The tolerance in words, empty for a text answer.
    pub fn tolerance_text(&self) -> String {
        match self.tolerance {
            Some(t) if self.percent => format!("\u{b1} {} %", fmt_num(t)),
            Some(t) => format!("\u{b1} {}", fmt_num(t)),
            None => String::new(),
        }
    }

    /// Marks `answer` against this key. A tolerance asks for exactly one number in the answer;
    /// the bounds are inclusive, and a tolerance of 0 asks for the expected number itself.
    pub fn mark(&self, answer: &str) -> (Mark, String) {
        let a = answer.trim();
        if a.is_empty() {
            return (Mark::Missing, "no answer".into());
        }
        let Some(tol) = self.tolerance else {
            // Case, spaces and the punctuation around the words don't count: "No." is "no".
            let norm = |s: &str| {
                s.split_whitespace()
                    .collect::<Vec<_>>()
                    .join(" ")
                    .trim_matches(|c: char| {
                        c.is_ascii_punctuation() || c == '\u{201c}' || c == '\u{201d}'
                    })
                    .trim()
                    .to_lowercase()
            };
            return if norm(a) == norm(&self.expected) {
                (Mark::Within, "matches".into())
            } else {
                (Mark::Outside, "differs from the expected answer".into())
            };
        };
        let Some(expected) = numbers_in(&self.expected).first().copied() else {
            return (Mark::Review, "the expected answer has no number".into());
        };
        let nums = numbers_in(a);
        let got = match nums.as_slice() {
            [] => return (Mark::Review, "no number in the answer".into()),
            [one] => *one,
            _ => {
                return (
                    Mark::Review,
                    format!("{} numbers in the answer", nums.len()),
                );
            }
        };
        let allowed = if self.percent {
            tol.abs() / 100.0 * expected.abs()
        } else {
            tol.abs()
        };
        let off = (got - expected).abs();
        // Within a hair of the bound counts as on it: 0.1 + 0.2 is 0.30000000000000004.
        let slack = 1e-9 * expected.abs().max(allowed).max(1.0);
        if off <= allowed + slack {
            (
                Mark::Within,
                if off == 0.0 {
                    "exact".into()
                } else {
                    format!("off by {}", fmt_num(off))
                },
            )
        } else {
            (
                Mark::Outside,
                format!("off by {}, more than {}", fmt_num(off), fmt_num(allowed)),
            )
        }
    }
}

fn fmt_num(v: f64) -> String {
    let r = (v * 1e6).round() / 1e6;
    if r == r.trunc() && r.abs() < 1e15 {
        format!("{}", r as i64)
    } else {
        format!("{r}")
    }
}

impl Preset {
    /// The answers in `notes` to the questions this preset has a key for, marked.
    pub fn marked_answers(&self, notes: &Notes) -> Vec<MarkedAnswer> {
        self.keys
            .iter()
            .filter(|k| k.is_set())
            .map(|k| {
                let answer = notes
                    .answers
                    .iter()
                    .find(|a| a.question.trim() == k.question.trim())
                    .map(|a| a.answer.clone())
                    .unwrap_or_default();
                let (mark, note) = k.mark(&answer);
                MarkedAnswer {
                    question: k.question.clone(),
                    answer,
                    expected: k.expected.clone(),
                    tolerance: k.tolerance_text(),
                    mark,
                    note,
                }
            })
            .collect()
    }
}

/// What [`Preset::before_run`] may ask for: the hypothesis, the reasoning, and the part's choices
/// (the variable to record, the hypothesis to support).
pub const RUN_NEEDS: [&str; 3] = ["hypothesis", "reasoning", "choices"];
/// What [`Preset::before_next`] may ask for: the runs done (or an observation's snapshots), the
/// pictures taken, every question answered.
pub const NEXT_NEEDS: [&str; 3] = ["runs", "pictures", "answers"];

/// A picture of the view, with the monitors, that an experiment part asks for: "at tick
/// 500 of the first run of each value".
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PictureSpec {
    /// The tick, counted as BehaviorSpace counts a run's steps; `None` at the end of each run.
    #[serde(default)]
    pub tick: Option<u64>,
    /// Which runs: `first`, `first of each value`, `every`, or run numbers ("1, 4").
    #[serde(default)]
    pub runs: String,
}

/// [`PictureSpec::runs`] for the first run of each value of the setting varied.
pub const FIRST_OF_EACH_VALUE: &str = "first of each value";

impl PictureSpec {
    /// The run numbers this picture is of, among `runs` (each run's number and the value of the
    /// setting varied), in order.
    pub fn runs_of(&self, runs: &[(u64, String)]) -> Vec<u64> {
        let mut sorted: Vec<&(u64, String)> = runs.iter().collect();
        sorted.sort_by_key(|(n, _)| *n);
        let which = self.runs.trim().to_lowercase();
        match which.as_str() {
            "" | FIRST_OF_EACH_VALUE => {
                let mut seen: Vec<&str> = Vec::new();
                sorted
                    .into_iter()
                    .filter(|(_, v)| {
                        let fresh = !seen.iter().any(|s| same_literal(s, v));
                        if fresh {
                            seen.push(v);
                        }
                        fresh
                    })
                    .map(|(n, _)| *n)
                    .collect()
            }
            "first" => sorted.first().map(|(n, _)| *n).into_iter().collect(),
            "every" => sorted.into_iter().map(|(n, _)| *n).collect(),
            numbers => {
                let wanted: Vec<u64> = numbers
                    .split(|c: char| !c.is_ascii_digit())
                    .filter_map(|n| n.parse().ok())
                    .collect();
                sorted
                    .into_iter()
                    .map(|(n, _)| *n)
                    .filter(|n| wanted.contains(n))
                    .collect()
            }
        }
    }

    /// In words, as the preset editor writes it: "At tick 500 of the first run of each value".
    pub fn text(&self) -> String {
        let at = match self.tick {
            Some(t) => format!("At tick {t}"),
            None => "At the end".into(),
        };
        let which = match self.runs.trim().to_lowercase().as_str() {
            "" | FIRST_OF_EACH_VALUE => "the first run of each value".to_owned(),
            "first" => "the first run".to_owned(),
            "every" => "every run".to_owned(),
            numbers => {
                let n: Vec<&str> = numbers
                    .split(|c: char| !c.is_ascii_digit())
                    .filter(|s| !s.is_empty())
                    .collect();
                format!(
                    "run{} {}",
                    if n.len() == 1 { "" } else { "s" },
                    n.join(", ")
                )
            }
        };
        format!("{at} of {which}")
    }

    /// The name of its picture of run `run`: "Run 3 at tick 500", "Run 3 at the end".
    pub fn name(&self, run: u64) -> String {
        match self.tick {
            Some(t) => format!("Run {run} at tick {t}"),
            None => format!("Run {run} at the end"),
        }
    }
}

/// A question answered by choosing one of `options`. A pick of the variable to record names
/// each option's reporter in `reporters` (the same length), so the results lead with it.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Pick {
    pub question: String,
    #[serde(default)]
    pub options: Vec<String>,
    #[serde(default)]
    pub reporters: Vec<String>,
}

impl Pick {
    /// The reporter of the option `answer` names, for a pick of the variable to record.
    pub fn reporter_of(&self, answer: &str) -> Option<&str> {
        let a = answer.trim();
        let i = self.options.iter().position(|o| o.trim() == a)?;
        self.reporters.get(i).map(String::as_str)
    }
}

/// One element of a part's form, as the document lays it out.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", tag = "kind")]
pub enum FormItem {
    /// A line the student fills in: "Parameter Chosen ():". `fills` says with what:
    /// `name` (the student's name and the date), `parameter` (the setting varied, with its
    /// values), `hypothesis`, `reasoning`, or `answer` (the answer to `question`).
    Field {
        label: String,
        fills: String,
        #[serde(default)]
        question: String,
    },
    /// The table of each run's value of the chosen variable: a column per value of the
    /// parameter, a row per run at that value, and the average. The document's own labels.
    Runs {
        #[serde(default)]
        columns: Vec<String>,
        #[serde(default)]
        rows: Vec<String>,
    },
    /// A grid of measures by the parameter's values: a row per measure (`reporters[i]` for
    /// `rows[i]`), a column per value.
    Grid {
        #[serde(default)]
        corner: String,
        #[serde(default)]
        columns: Vec<String>,
        #[serde(default)]
        rows: Vec<String>,
        #[serde(default)]
        reporters: Vec<String>,
    },
    /// A question, its answer under it.
    Question { question: String },
    /// Where the document asks for pictures of the view ("Take a screenshot at tick 500"):
    /// the part's pictures go here. `label` is the document's words.
    Pictures {
        #[serde(default)]
        label: String,
    },
}

/// What a part asks the student to do.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum PartKind {
    /// Set up an experiment from the preset, and run it.
    #[default]
    Experiment,
    /// Run the model on the Interface tab and take snapshots.
    Observe,
}

/// A moment an observation part names ("At tick 200", "When the foragers cluster"), with the
/// questions about it.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SnapshotSpec {
    pub name: String,
    #[serde(default)]
    pub questions: Vec<String>,
}

fn default_repetitions() -> u64 {
    1
}

fn strings(item: Option<&Item>) -> Vec<String> {
    item.and_then(Item::as_array)
        .map(|a| {
            a.iter()
                .filter_map(|v| v.as_str().map(str::to_owned))
                .collect()
        })
        .unwrap_or_default()
}

fn as_f64(v: &toml_edit::Value) -> Option<f64> {
    v.as_float().or_else(|| v.as_integer().map(|i| i as f64))
}

fn string_array(items: &[String]) -> Array {
    let mut a = Array::new();
    for s in items {
        a.push(s.as_str());
    }
    a
}

fn inline_strings(it: &InlineTable, key: &str) -> Vec<String> {
    it.get(key)
        .and_then(|x| x.as_array())
        .map(|a| {
            a.iter()
                .filter_map(|s| s.as_str().map(str::to_owned))
                .collect()
        })
        .unwrap_or_default()
}

fn inline_str(it: &InlineTable, key: &str) -> String {
    it.get(key)
        .and_then(|x| x.as_str())
        .unwrap_or_default()
        .to_owned()
}

impl FormItem {
    fn read(it: &InlineTable) -> Option<FormItem> {
        Some(match it.get("kind")?.as_str()? {
            "field" => FormItem::Field {
                label: inline_str(it, "label"),
                fills: inline_str(it, "fills"),
                question: inline_str(it, "question"),
            },
            "runs" => FormItem::Runs {
                columns: inline_strings(it, "columns"),
                rows: inline_strings(it, "rows"),
            },
            "grid" => FormItem::Grid {
                corner: inline_str(it, "corner"),
                columns: inline_strings(it, "columns"),
                rows: inline_strings(it, "rows"),
                reporters: inline_strings(it, "reporters"),
            },
            "question" => FormItem::Question {
                question: inline_str(it, "question"),
            },
            "pictures" => FormItem::Pictures {
                label: inline_str(it, "label"),
            },
            _ => return None,
        })
    }

    fn write(&self) -> InlineTable {
        let mut it = InlineTable::new();
        match self {
            FormItem::Field {
                label,
                fills,
                question,
            } => {
                it.insert("kind", "field".into());
                it.insert("label", label.as_str().into());
                it.insert("fills", fills.as_str().into());
                if !question.is_empty() {
                    it.insert("question", question.as_str().into());
                }
            }
            FormItem::Runs { columns, rows } => {
                it.insert("kind", "runs".into());
                it.insert("columns", string_array(columns).into());
                it.insert("rows", string_array(rows).into());
            }
            FormItem::Grid {
                corner,
                columns,
                rows,
                reporters,
            } => {
                it.insert("kind", "grid".into());
                it.insert("corner", corner.as_str().into());
                it.insert("columns", string_array(columns).into());
                it.insert("rows", string_array(rows).into());
                it.insert("reporters", string_array(reporters).into());
            }
            FormItem::Question { question } => {
                it.insert("kind", "question".into());
                it.insert("question", question.as_str().into());
            }
            FormItem::Pictures { label } => {
                it.insert("kind", "pictures".into());
                it.insert("label", label.as_str().into());
            }
        }
        it
    }
}

impl Preset {
    /// The presets in `[presets]`, in the file's order.
    pub fn all(doc: &DocumentMut) -> Vec<Preset> {
        let Some(t) = doc.get("presets").and_then(Item::as_table_like) else {
            return Vec::new();
        };
        t.iter()
            .filter_map(|(name, item)| Preset::read(name, item))
            .collect()
    }

    pub fn get(doc: &DocumentMut, name: &str) -> Option<Preset> {
        doc.get("presets")
            .and_then(|p| p.get(name))
            .and_then(|item| Preset::read(name, item))
    }

    fn read(name: &str, item: &Item) -> Option<Preset> {
        let t = item.as_table_like()?;
        let mut p = Preset {
            name: name.to_owned(),
            instructions: t
                .get("instructions")
                .and_then(Item::as_str)
                .unwrap_or("")
                .into(),
            metrics: strings(t.get("metrics")),
            questions: strings(t.get("questions")),
            repetitions: t
                .get("repetitions")
                .and_then(Item::as_integer)
                .filter(|n| *n > 0)
                .map_or(1, |n| n as u64),
            stop_tick: t
                .get("stop_tick")
                .and_then(Item::as_integer)
                .filter(|n| *n > 0)
                .map_or(0, |n| n as u64),
            ..Preset::default()
        };
        for v in t
            .get("locked")
            .and_then(Item::as_array)
            .into_iter()
            .flatten()
        {
            if let Some(it) = v.as_inline_table()
                && let (Some(n), Some(val)) = (
                    it.get("name").and_then(|x| x.as_str()),
                    it.get("value").and_then(|x| x.as_str()),
                )
            {
                p.locked.push(LockedValue {
                    name: n.into(),
                    value: val.into(),
                });
            }
        }
        for v in t
            .get("parameters")
            .and_then(Item::as_array)
            .into_iter()
            .flatten()
        {
            if let Some(it) = v.as_inline_table()
                && let Some(n) = it.get("name").and_then(|x| x.as_str())
            {
                p.parameters.push(PresetParameter {
                    name: n.into(),
                    values: it
                        .get("values")
                        .and_then(|x| x.as_array())
                        .map(|a| {
                            a.iter()
                                .filter_map(|s| s.as_str().map(str::to_owned))
                                .collect()
                        })
                        .unwrap_or_default(),
                    min: it.get("min").and_then(as_f64),
                    max: it.get("max").and_then(as_f64),
                });
            }
        }
        if t.get("kind").and_then(Item::as_str) == Some("observe") {
            p.kind = PartKind::Observe;
        }
        for v in t
            .get("snapshots")
            .and_then(Item::as_array)
            .into_iter()
            .flatten()
        {
            if let Some(it) = v.as_inline_table()
                && let Some(n) = it.get("name").and_then(|x| x.as_str())
            {
                p.snapshots.push(SnapshotSpec {
                    name: n.into(),
                    questions: it
                        .get("questions")
                        .and_then(|x| x.as_array())
                        .map(|a| {
                            a.iter()
                                .filter_map(|s| s.as_str().map(str::to_owned))
                                .collect()
                        })
                        .unwrap_or_default(),
                });
            }
        }
        for v in t
            .get("choices")
            .and_then(Item::as_array)
            .into_iter()
            .flatten()
        {
            if let Some(it) = v.as_inline_table()
                && let Some(n) = it.get("name").and_then(|x| x.as_str())
            {
                p.choices.push(PresetChoice {
                    name: n.into(),
                    values: it
                        .get("values")
                        .and_then(|x| x.as_array())
                        .map(|a| {
                            a.iter()
                                .filter_map(|s| s.as_str().map(str::to_owned))
                                .collect()
                        })
                        .unwrap_or_default(),
                    min: it.get("min").and_then(as_f64),
                    max: it.get("max").and_then(as_f64),
                    value: it
                        .get("value")
                        .and_then(|x| x.as_str())
                        .unwrap_or_default()
                        .into(),
                });
            }
        }
        for v in t.get("keys").and_then(Item::as_array).into_iter().flatten() {
            if let Some(it) = v.as_inline_table() {
                p.keys.push(AnswerKey {
                    question: inline_str(it, "question"),
                    expected: inline_str(it, "expected"),
                    tolerance: it.get("tolerance").and_then(as_f64),
                    percent: it.get("percent").and_then(|x| x.as_bool()).unwrap_or(false),
                });
            }
        }
        for v in t
            .get("picks")
            .and_then(Item::as_array)
            .into_iter()
            .flatten()
        {
            if let Some(it) = v.as_inline_table() {
                p.picks.push(Pick {
                    question: inline_str(it, "question"),
                    options: inline_strings(it, "options"),
                    reporters: inline_strings(it, "reporters"),
                });
            }
        }
        p.form = t
            .get("form")
            .and_then(Item::as_array)
            .into_iter()
            .flatten()
            .filter_map(|v| v.as_inline_table().and_then(FormItem::read))
            .collect();
        let needs = |key: &str| {
            t.get(key).and_then(Item::as_array).map(|a| {
                a.iter()
                    .filter_map(|v| v.as_str().map(str::to_owned))
                    .collect::<Vec<_>>()
            })
        };
        p.before_run = needs("before_run");
        p.before_next = needs("before_next");
        p.keep_hypothesis = t
            .get("keep_hypothesis")
            .and_then(Item::as_bool)
            .unwrap_or(false);
        p.pictures = t
            .get("pictures")
            .and_then(Item::as_array)
            .into_iter()
            .flatten()
            .filter_map(|v| v.as_inline_table())
            .map(|it| PictureSpec {
                tick: it
                    .get("tick")
                    .and_then(|x| x.as_integer())
                    .filter(|n| *n >= 0)
                    .map(|n| n as u64),
                runs: inline_str(it, "runs"),
            })
            .collect();
        Some(p)
    }

    /// Writes `[presets.<name>]`.
    pub fn to_doc(&self, doc: &mut DocumentMut) {
        if !doc.contains_key("presets") {
            let mut t = Table::new();
            t.set_implicit(true);
            doc["presets"] = Item::Table(t);
        }
        let Some(presets) = doc["presets"].as_table_mut() else {
            return;
        };
        let mut t = Table::new();
        if !self.instructions.is_empty() {
            t["instructions"] = value(self.instructions.as_str());
        }
        let mut params = Array::new();
        for p in &self.parameters {
            let mut it = InlineTable::new();
            it.insert("name", p.name.as_str().into());
            it.insert("values", string_array(&p.values).into());
            if let Some(min) = p.min {
                it.insert("min", min.into());
            }
            if let Some(max) = p.max {
                it.insert("max", max.into());
            }
            params.push(it);
        }
        t["parameters"] = value(params);
        let mut locked = Array::new();
        for l in &self.locked {
            let mut it = InlineTable::new();
            it.insert("name", l.name.as_str().into());
            it.insert("value", l.value.as_str().into());
            locked.push(it);
        }
        t["locked"] = value(locked);
        t["metrics"] = value(string_array(&self.metrics));
        t["repetitions"] = value(self.repetitions.max(1) as i64);
        t["stop_tick"] = value(self.stop_tick as i64);
        t["questions"] = value(string_array(&self.questions));
        if self.kind == PartKind::Observe {
            t["kind"] = value("observe");
            let mut snaps = Array::new();
            for sn in &self.snapshots {
                let mut it = InlineTable::new();
                it.insert("name", sn.name.as_str().into());
                it.insert("questions", string_array(&sn.questions).into());
                snaps.push(it);
            }
            t["snapshots"] = value(snaps);
        }
        if !self.choices.is_empty() {
            let mut choices = Array::new();
            for c in &self.choices {
                let mut it = InlineTable::new();
                it.insert("name", c.name.as_str().into());
                it.insert("values", string_array(&c.values).into());
                if let Some(min) = c.min {
                    it.insert("min", min.into());
                }
                if let Some(max) = c.max {
                    it.insert("max", max.into());
                }
                it.insert("value", c.value.as_str().into());
                choices.push(it);
            }
            t["choices"] = value(choices);
        }
        let keys: Vec<&AnswerKey> = self.keys.iter().filter(|k| k.is_set()).collect();
        if !keys.is_empty() {
            let mut arr = Array::new();
            for k in keys {
                let mut it = InlineTable::new();
                it.insert("question", k.question.as_str().into());
                it.insert("expected", k.expected.as_str().into());
                if let Some(t) = k.tolerance {
                    it.insert("tolerance", t.into());
                    if k.percent {
                        it.insert("percent", true.into());
                    }
                }
                arr.push(it);
            }
            for v in arr.iter_mut() {
                v.decor_mut().set_prefix("\n  ");
            }
            arr.set_trailing("\n");
            t["keys"] = value(arr);
        }
        if !self.picks.is_empty() {
            let mut picks = Array::new();
            for k in &self.picks {
                let mut it = InlineTable::new();
                it.insert("question", k.question.as_str().into());
                it.insert("options", string_array(&k.options).into());
                if !k.reporters.is_empty() {
                    it.insert("reporters", string_array(&k.reporters).into());
                }
                picks.push(it);
            }
            t["picks"] = value(picks);
        }
        if !self.form.is_empty() {
            let mut form = Array::new();
            for f in &self.form {
                form.push(f.write());
            }
            // One element a line, as the document reads.
            for v in form.iter_mut() {
                v.decor_mut().set_prefix("\n  ");
            }
            form.set_trailing("\n");
            t["form"] = value(form);
        }
        if !self.pictures.is_empty() {
            let mut pictures = Array::new();
            for p in &self.pictures {
                let mut it = InlineTable::new();
                if let Some(tick) = p.tick {
                    it.insert("tick", (tick as i64).into());
                }
                it.insert("runs", p.runs.as_str().into());
                pictures.push(it);
            }
            t["pictures"] = value(pictures);
        }
        if let Some(n) = &self.before_run {
            t["before_run"] = value(string_array(n));
        }
        if let Some(n) = &self.before_next {
            t["before_next"] = value(string_array(n));
        }
        if self.keep_hypothesis {
            t["keep_hypothesis"] = value(true);
        }
        presets.insert(&self.name, Item::Table(t));
    }

    pub fn remove(doc: &mut DocumentMut, name: &str) {
        if let Some(t) = doc.get_mut("presets").and_then(Item::as_table_mut) {
            t.remove(name);
        }
    }

    /// The preset an experiment made from this one keeps to. In a part where the student
    /// chooses, `chosen` (one of [`Preset::choices`]) is varied with its values and range and
    /// the other choices are held at their values, as "keep all other parameters the same"
    /// says; with nothing chosen yet, or a name it doesn't offer, none of them is locked.
    pub fn with_choice(&self, chosen: Option<&str>) -> Preset {
        let Some(c) = chosen.and_then(|n| self.choice(n)) else {
            return self.clone();
        };
        let mut p = self.clone();
        p.parameters = vec![PresetParameter {
            name: c.name.clone(),
            values: c.values.clone(),
            min: c.min,
            max: c.max,
        }];
        for o in self
            .choices
            .iter()
            .filter(|o| !o.name.eq_ignore_ascii_case(&c.name))
        {
            if p.locked_value(&o.name).is_none() {
                p.locked.push(LockedValue {
                    name: o.name.clone(),
                    value: o.value.clone(),
                });
            }
        }
        p.choices.clear();
        p
    }

    /// Whether the part's form has a place for the hypothesis (or reasoning): a part whose form has
    /// none (the student picks a hypothesis instead) doesn't ask for it as free text.
    pub fn asks_for(&self, what: &str) -> bool {
        self.form.is_empty()
            || self
                .form
                .iter()
                .any(|f| matches!(f, FormItem::Field { fills, .. } if fills == what))
    }

    /// What Run asks for in this part.
    pub fn run_needs(&self) -> Vec<String> {
        self.before_run
            .clone()
            .unwrap_or_else(|| RUN_NEEDS.iter().map(|s| s.to_string()).collect())
    }

    /// What makes this part complete.
    pub fn next_needs(&self) -> Vec<String> {
        self.before_next
            .clone()
            .unwrap_or_else(|| NEXT_NEEDS.iter().map(|s| s.to_string()).collect())
    }

    /// What the student still has to do before Run, in words: "your hypothesis", "your choice
    /// of Variable Chosen ()". Empty when Run may go.
    pub fn run_missing(&self, notes: &Notes) -> Vec<String> {
        let needs = self.run_needs();
        let answer = |q: &str| {
            notes
                .answers
                .iter()
                .find(|a| a.question == q)
                .is_some_and(|a| !a.answer.trim().is_empty())
        };
        let mut out = Vec::new();
        if needs.iter().any(|n| n == "hypothesis")
            && self.asks_for("hypothesis")
            && notes.hypothesis.trim().is_empty()
        {
            out.push("your hypothesis".to_owned());
        }
        if needs.iter().any(|n| n == "reasoning")
            && self.asks_for("reasoning")
            && notes.reasoning.trim().is_empty()
        {
            out.push("your reasoning".to_owned());
        }
        if needs.iter().any(|n| n == "choices") {
            for k in &self.picks {
                if !answer(&k.question) {
                    out.push(format!(
                        "your choice of {}",
                        k.question.trim_end_matches(':')
                    ));
                }
            }
        }
        out
    }

    /// The questions not answered yet (a choice counts as an answer).
    pub fn unanswered(&self, notes: &Notes) -> Vec<String> {
        self.questions
            .iter()
            .filter(|q| {
                !notes
                    .answers
                    .iter()
                    .any(|a| &a.question == *q && !a.answer.trim().is_empty())
            })
            .cloned()
            .collect()
    }

    /// The setting named `name` among those the student may choose.
    pub fn choice(&self, name: &str) -> Option<&PresetChoice> {
        self.choices
            .iter()
            .find(|c| c.name.eq_ignore_ascii_case(name))
    }

    /// The reporter of the variable the student chose to record, from their answer to the
    /// part's pick of it; `None` before they choose, or in a part without one.
    pub fn measure_chosen(&self, answers: &[Answer]) -> Option<String> {
        self.picks
            .iter()
            .filter(|k| !k.reporters.is_empty())
            .find_map(|k| {
                let a = answers.iter().find(|a| a.question == k.question)?;
                k.reporter_of(&a.answer).map(str::to_owned)
            })
    }

    /// The document's own name for the measure `reporter`: an option of a pick, or a row of the
    /// grid, without its quotation marks.
    pub fn wording(&self, reporter: &str) -> Option<String> {
        let flat = |s: &str| s.split_whitespace().collect::<Vec<_>>().join(" ");
        let r = flat(reporter);
        let picked = self.picks.iter().find_map(|k| {
            k.reporters
                .iter()
                .position(|x| flat(x) == r)
                .and_then(|i| k.options.get(i))
        });
        let gridded = || {
            self.form.iter().find_map(|f| match f {
                FormItem::Grid {
                    rows, reporters, ..
                } => reporters
                    .iter()
                    .position(|x| flat(x) == r)
                    .and_then(|i| rows.get(i)),
                _ => None,
            })
        };
        picked
            .or_else(gridded)
            .map(|s| s.trim_matches(|c| "“”\"‘’'".contains(c)).trim().to_owned())
            .filter(|s| !s.is_empty())
    }

    /// The one-factor sweep this preset starts an experiment with, named `name`. Its first
    /// parameter is the one varied.
    pub fn sweep(&self, name: &str) -> Result<OneFactor, String> {
        let p = self
            .parameters
            .first()
            .ok_or_else(|| format!("the preset {} names no parameter to vary", self.name))?;
        let values = if p.values.is_empty() {
            match (p.min, p.max) {
                (Some(a), Some(b)) => vec![
                    crate::design::format_netlogo_float(a),
                    crate::design::format_netlogo_float(b),
                ],
                _ => {
                    return Err(format!(
                        "the preset {} gives {} no values",
                        self.name, p.name
                    ));
                }
            }
        } else {
            p.values.clone()
        };
        Ok(OneFactor {
            name: name.to_owned(),
            parameter: p.name.clone(),
            values,
            repetitions: self.repetitions.max(1),
            stop_tick: self.stop_tick,
            metrics: self.metrics.clone(),
            setup: default_setup(),
            go: default_go(),
            pre_experiment: String::new(),
            exit_condition: String::new(),
            constants: self.locked.clone(),
        })
    }

    pub fn locked_value(&self, variable: &str) -> Option<&LockedValue> {
        self.locked
            .iter()
            .find(|l| l.name.eq_ignore_ascii_case(variable))
    }

    fn parameter(&self, variable: &str) -> Option<&PresetParameter> {
        self.parameters
            .iter()
            .find(|p| p.name.eq_ignore_ascii_case(variable))
    }

    /// Why setting `variable` to `values` (NetLogo literals; empty to remove it) breaks this
    /// preset, or `None` when it doesn't.
    pub fn refuse(&self, variable: &str, values: &[String]) -> Option<String> {
        if let Some(l) = self.locked_value(variable) {
            if values.len() == 1 && same_literal(&values[0], &l.value) {
                return None;
            }
            return Some(format!(
                "{} is locked at {} by the preset {}: changing it deviates from the assignment",
                l.name, l.value, self.name
            ));
        }
        let p = self.parameter(variable)?;
        if values.is_empty() {
            return Some(format!(
                "the preset {} varies {}: it can't be removed from this experiment",
                self.name, p.name
            ));
        }
        if p.min.is_none() && p.max.is_none() {
            return None;
        }
        let lo = p.min.unwrap_or(f64::NEG_INFINITY);
        let hi = p.max.unwrap_or(f64::INFINITY);
        let outside: Vec<&String> = values
            .iter()
            .filter(|v| v.trim().parse::<f64>().map_or(true, |x| x < lo || x > hi))
            .collect();
        if outside.is_empty() {
            return None;
        }
        let range = match (p.min, p.max) {
            (Some(a), Some(b)) => format!("from {} to {}", fmt_number(a), fmt_number(b)),
            (Some(a), None) => format!("of at least {}", fmt_number(a)),
            (None, Some(b)) => format!("of at most {}", fmt_number(b)),
            (None, None) => unreachable!(),
        };
        Some(format!(
            "the preset {} allows {} values {range}; {} {} outside it",
            self.name,
            p.name,
            outside
                .iter()
                .map(|s| s.as_str())
                .collect::<Vec<_>>()
                .join(", "),
            if outside.len() == 1 { "is" } else { "are" }
        ))
    }

    /// What in `e` breaks this preset, each as a sentence; empty when it keeps to it.
    pub fn check(&self, e: &Experiment) -> Vec<String> {
        self.deviations(e, &[])
            .into_iter()
            .map(|d| {
                format!(
                    "{} is {} where the preset {} has {}",
                    d.name, d.used, self.name, d.default
                )
            })
            .collect()
    }

    /// Where `e` differs from this preset: each locked setting whose values aren't the locked
    /// one, each parameter value outside its allowed range, and each setting in `unlocked`
    /// even when it is back at its default; with the default, the value used, and when it was
    /// unlocked.
    pub fn deviations(&self, e: &Experiment, unlocked: &[Unlock]) -> Vec<Deviation> {
        let values_of = |name: &str| {
            e.variables
                .iter()
                .find(|v| v.name.eq_ignore_ascii_case(name))
                .map(|v| v.values.clone())
        };
        let unlock_of = |name: &str| {
            unlocked
                .iter()
                .find(|u| u.name.eq_ignore_ascii_case(name))
                .map(|u| u.at.clone())
        };
        let mut out = Vec::new();
        for l in &self.locked {
            let used = values_of(&l.name);
            let differs = self
                .refuse(&l.name, used.as_deref().unwrap_or_default())
                .is_some();
            let unlocked = unlock_of(&l.name);
            if differs || unlocked.is_some() {
                out.push(Deviation {
                    name: l.name.clone(),
                    default: l.value.clone(),
                    used: used.map_or_else(
                        || "the interface's value (not set in the experiment)".into(),
                        |v| v.join(", "),
                    ),
                    unlocked,
                });
            }
        }
        for p in &self.parameters {
            let Some(used) = values_of(&p.name) else {
                continue;
            };
            let unlocked = unlock_of(&p.name);
            if self.refuse(&p.name, &used).is_some() || unlocked.is_some() {
                let default = match (p.min, p.max) {
                    (Some(a), Some(b)) => {
                        format!("values from {} to {}", fmt_number(a), fmt_number(b))
                    }
                    (Some(a), None) => format!("values of at least {}", fmt_number(a)),
                    (None, Some(b)) => format!("values of at most {}", fmt_number(b)),
                    (None, None) => p.values.join(", "),
                };
                out.push(Deviation {
                    name: p.name.clone(),
                    default,
                    used: used.join(", "),
                    unlocked,
                });
            }
        }
        out
    }
}

// ---- observation parts --------------------------------------------------------------

/// The file in an observation part's folder that holds its snapshots and answers.
pub const OBSERVATION_FILE: &str = "observation.json";

/// Something the student did between setup and a snapshot, at a tick: a setting changed
/// (`set`, its value a NetLogo literal) or a button pressed (`press`, its value the button's
/// code; empty when it can't be known).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct LogEvent {
    pub tick: f64,
    pub kind: String,
    pub name: String,
    #[serde(default)]
    pub value: String,
}

/// A monitor's value as the view showed it, with its reporter and decimal places.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct MonitorValue {
    pub label: String,
    pub reporter: String,
    pub text: String,
    #[serde(default)]
    pub precision: Option<i64>,
}

/// A snapshot the student took: the moment's name, the tick, the view's picture (a file in
/// the part's folder), every monitor's value, and what re-running it needs: the settings and
/// seed at setup, the setup and go code, what changed since setup, and the engine.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Snapshot {
    pub name: String,
    pub tick: f64,
    #[serde(default)]
    pub picture: String,
    #[serde(default)]
    pub monitors: Vec<MonitorValue>,
    /// The interface's settings when the model was last set up.
    #[serde(default)]
    pub settings: Vec<LockedValue>,
    /// The seed Logos set at that setup; `None` when the run wasn't set up in Logos.
    #[serde(default)]
    pub seed: Option<i64>,
    #[serde(default)]
    pub setup: String,
    #[serde(default)]
    pub go: String,
    #[serde(default)]
    pub log: Vec<LogEvent>,
    /// `native` or `netlogo`.
    #[serde(default)]
    pub engine: String,
    #[serde(default)]
    pub note: String,
    #[serde(default)]
    pub answers: Vec<Answer>,
    /// Local time, RFC 3339.
    #[serde(default)]
    pub at: String,
    /// The hash of the model's code when it was taken (`assignment::model_code_sha256`); the
    /// interface's values are in `settings` and `log`.
    #[serde(default)]
    pub model_core_sha256: String,
    /// A picture an experiment part asked for: the run it is of, by its number in the
    /// results; `settings` and `seed` are that run's. `None` for an observation's snapshot.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub run: Option<u64>,
    /// A picture at the run's end, which runs again to the run's own end rather than to its
    /// step count: the step whose go ran `stop` isn't counted, but it changed the world.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub end: bool,
}

/// The file in an experiment's results folder that lists the pictures its part asked for, each
/// a [`Snapshot`] with its `run`; the pictures are in [`PICTURES_DIR`] beside it.
pub const PICTURES_FILE: &str = "pictures.json";
pub const PICTURES_DIR: &str = "pictures";

/// Whether `s`, a picture of a run, has the settings and seed the run `settings` recorded:
/// every setting the picture names at the run's value, and the run's seed.
pub fn picture_of_run(s: &Snapshot, settings: &[(String, String)]) -> bool {
    let value = |name: &str| {
        settings
            .iter()
            .find(|(n, _)| n.eq_ignore_ascii_case(name))
            .map(|(_, v)| v.as_str())
    };
    let seed_ok = match (s.seed, value(SEED)) {
        (Some(a), Some(b)) => same_literal(&a.to_string(), b),
        (None, None) => true,
        _ => false,
    };
    seed_ok
        && settings
            .iter()
            .filter(|(n, _)| !n.eq_ignore_ascii_case(SEED))
            .all(|(n, v)| {
                s.settings
                    .iter()
                    .any(|l| l.name.eq_ignore_ascii_case(n) && same_literal(&l.value, v))
            })
}

/// A student's observation of a part: the snapshots and the answers to the part's questions.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Observation {
    pub part: String,
    #[serde(default)]
    pub snapshots: Vec<Snapshot>,
    #[serde(default)]
    pub answers: Vec<Answer>,
}

impl Snapshot {
    /// Why this snapshot can't be re-run faithfully from its seed and settings, or `None`: no
    /// seed (the run wasn't set up in Logos), a change between ticks, or a button whose code
    /// isn't known.
    pub fn not_replayable(&self) -> Option<String> {
        if self.seed.is_none() {
            return Some("the model wasn't set up in Logos before it".into());
        }
        if self.setup.trim().is_empty() || self.go.trim().is_empty() {
            return Some("its setup or go button isn't known".into());
        }
        for e in &self.log {
            if e.tick.fract() != 0.0 {
                return Some(format!("{} changed between ticks", e.name));
            }
            if e.kind == "press" && e.value.trim().is_empty() {
                return Some(format!(
                    "{} was pressed, and what it does isn't known",
                    e.name
                ));
            }
            if e.kind == "command" {
                return Some(format!(
                    "a command was typed in the Command Center at tick {}",
                    e.tick
                ));
            }
            if e.kind != "press" && e.kind != "set" {
                return Some(format!(
                    "{} was changed in a way Logos can't repeat",
                    e.name
                ));
            }
        }
        None
    }

    /// The go commands that replay the run: each change at its tick, then go.
    pub fn replay_go(&self) -> String {
        let mut out = String::new();
        for e in &self.log {
            let t = e.tick as i64;
            match e.kind.as_str() {
                "set" => out.push_str(&format!("if ticks = {t} [ set {} {} ]\n", e.name, e.value)),
                _ => out.push_str(&format!("if ticks = {t} [ {} ]\n", e.value.trim())),
            }
        }
        out.push_str(self.go.trim());
        out
    }
}

/// Whether `shown`, a monitor's text at `precision` decimal places, is `value` as the monitor
/// shows it.
pub fn same_shown(shown: &str, value: &str, precision: Option<i64>) -> bool {
    match (shown.trim().parse::<f64>(), value.trim().parse::<f64>()) {
        (Ok(a), Ok(b)) => {
            let tolerance = precision.map_or(1e-9 * a.abs().max(1.0), |p| {
                0.5 * 10f64.powi(-(p.clamp(0, 17) as i32)) + 1e-12
            });
            (a - b).abs() <= tolerance
        }
        _ => shown.trim().trim_matches('"') == value.trim().trim_matches('"'),
    }
}

// ---- deviations from an assignment ------------------------------------------------------

/// A locked setting the person chose to change anyway ("Enable anyway"), and when.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Unlock {
    pub name: String,
    /// Local time, RFC 3339.
    pub at: String,
}

/// A setting that differs from the assignment's preset.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Deviation {
    pub name: String,
    /// The preset's value (a locked setting) or allowed values (a parameter).
    pub default: String,
    /// The value or values the experiment used.
    pub used: String,
    /// When the person unlocked it; `None` for a change made outside the app's prompt.
    #[serde(default)]
    pub unlocked: Option<String>,
}

/// The unlocks recorded for an experiment: `unlocked = [{ name, at }]` in its table.
pub fn unlocks_of(doc: &DocumentMut, experiment: &str) -> Vec<Unlock> {
    doc.get("experiments")
        .and_then(|e| e.get(experiment))
        .and_then(|e| e.get("unlocked"))
        .and_then(Item::as_array)
        .into_iter()
        .flatten()
        .filter_map(|v| {
            let t = v.as_inline_table()?;
            Some(Unlock {
                name: t.get("name")?.as_str()?.to_owned(),
                at: t
                    .get("at")
                    .and_then(|x| x.as_str())
                    .unwrap_or("")
                    .to_owned(),
            })
        })
        .collect()
}

/// Records that `name` was unlocked in `experiment` at `at`; an unlock already recorded keeps
/// its first time.
pub fn add_unlock(doc: &mut DocumentMut, experiment: &str, name: &str, at: &str) {
    if unlocks_of(doc, experiment)
        .iter()
        .any(|u| u.name.eq_ignore_ascii_case(name))
    {
        return;
    }
    if !doc.contains_key("experiments") {
        let mut t = Table::new();
        t.set_implicit(true);
        doc["experiments"] = Item::Table(t);
    }
    let Some(exps) = doc["experiments"].as_table_mut() else {
        return;
    };
    if !exps.contains_key(experiment) {
        exps.insert(experiment, Item::Table(Table::new()));
    }
    let Some(t) = exps[experiment].as_table_mut() else {
        return;
    };
    if !t.get("unlocked").is_some_and(Item::is_array) {
        t["unlocked"] = value(Array::new());
    }
    let mut it = InlineTable::new();
    it.insert("name", name.into());
    it.insert("at", at.into());
    if let Some(a) = t["unlocked"].as_array_mut() {
        a.push(it);
    }
}

/// The locked settings unlocked on the Interface tab of an assignment's model:
/// `[assignment] unlocked = [{ name, at }]`.
pub fn interface_unlocks(doc: &DocumentMut) -> Vec<Unlock> {
    doc.get("assignment")
        .and_then(|a| a.get("unlocked"))
        .and_then(Item::as_array)
        .into_iter()
        .flatten()
        .filter_map(|v| {
            let t = v.as_inline_table()?;
            Some(Unlock {
                name: t.get("name")?.as_str()?.to_owned(),
                at: t
                    .get("at")
                    .and_then(|x| x.as_str())
                    .unwrap_or("")
                    .to_owned(),
            })
        })
        .collect()
}

/// Records an Interface tab unlock; one already recorded keeps its first time.
pub fn add_interface_unlock(doc: &mut DocumentMut, name: &str, at: &str) {
    if interface_unlocks(doc)
        .iter()
        .any(|u| u.name.eq_ignore_ascii_case(name))
    {
        return;
    }
    if !doc.get("assignment").is_some_and(Item::is_table) {
        doc["assignment"] = Item::Table(Table::new());
    }
    let Some(t) = doc["assignment"].as_table_mut() else {
        return;
    };
    if !t.get("unlocked").is_some_and(Item::is_array) {
        t["unlocked"] = value(Array::new());
    }
    let mut it = InlineTable::new();
    it.insert("name", name.into());
    it.insert("at", at.into());
    if let Some(a) = t["unlocked"].as_array_mut() {
        a.push(it);
    }
}

/// The file in a results folder that records the assignment the runs were made for and where
/// they deviated from it.
pub const ASSIGNMENT_FILE: &str = "assignment.json";

/// The assignment (preset) a set of runs was made for, and where they deviated from it, kept
/// with the runs so every output made from them later says so.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AssignmentRecord {
    pub preset: String,
    /// In a part where the student chooses, the setting they chose to vary.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub chosen: Option<String>,
    pub deviations: Vec<Deviation>,
    /// Locked settings unlocked on the Interface tab of an assignment's model. The runs use
    /// the experiment's own values, but the outputs list these too.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub interface_unlocked: Vec<Unlock>,
    /// The SHA-256 of the model the runs read without its BehaviorSpace experiments
    /// (`assignment::model_core_sha256`), for checking a submission.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub model_core_sha256: Option<String>,
    /// The hypothesis and reasoning when the part's runs first started, so a submission shows
    /// whether they were changed afterwards.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub hypothesis: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub reasoning: Option<String>,
}

impl AssignmentRecord {
    /// Whether `notes` have a hypothesis or reasoning other than the record's from Run.
    pub fn notes_changed(&self, notes: &Notes) -> bool {
        let differs =
            |at: &Option<String>, now: &str| at.as_deref().is_some_and(|a| a.trim() != now.trim());
        differs(&self.hypothesis, &notes.hypothesis) || differs(&self.reasoning, &notes.reasoning)
    }

    pub fn read(results: &std::path::Path) -> Option<AssignmentRecord> {
        let text = std::fs::read_to_string(results.join(ASSIGNMENT_FILE)).ok()?;
        serde_json::from_str(&text).ok()
    }

    pub fn write(&self, results: &std::path::Path) -> std::io::Result<()> {
        let text = serde_json::to_string_pretty(self).expect("the record serializes");
        std::fs::write(results.join(ASSIGNMENT_FILE), text)
    }

    /// The record as lines for the top of an output: the sentence, then one line per
    /// deviation.
    pub fn lines(&self) -> Vec<String> {
        if self.deviations.is_empty() && self.interface_unlocked.is_empty() {
            return vec![format!(
                "No settings deviated from the assignment (preset {}).",
                self.preset
            )];
        }
        let mut out = vec![format!(
            "These settings deviated from the assignment (preset {}):",
            self.preset
        )];
        for d in &self.deviations {
            out.push(format!(
                "{}: the assignment has {}, these runs used {}{}",
                d.name,
                d.default,
                d.used,
                match &d.unlocked {
                    // RFC 3339 to the minute: `2026-11-01T18:20:16-07:00` reads 2026-11-01 18:20.
                    Some(at) if !at.is_empty() => format!(
                        " (unlocked {})",
                        at.get(..16).unwrap_or(at).replace('T', " ")
                    ),
                    Some(_) => " (unlocked)".into(),
                    None => " (changed without unlocking it)".into(),
                }
            ));
        }
        for u in &self.interface_unlocked {
            out.push(format!(
                "{}: unlocked on the Interface tab {} (the runs use the experiment's value)",
                u.name,
                u.at.get(..16).unwrap_or(&u.at).replace('T', " ")
            ));
        }
        out
    }
}

/// Whether two NetLogo literals are the same value: equal text, or equal numbers.
pub fn same_literal(a: &str, b: &str) -> bool {
    let (a, b) = (a.trim(), b.trim());
    a == b
        || matches!((a.parse::<f64>(), b.parse::<f64>()), (Ok(x), Ok(y)) if (x - y).abs() <= 1e-12 * x.abs().max(1.0))
}

/// In an experiment made from a part where the student chooses, the setting they chose:
/// `chosen = "<name>"` in its table.
pub fn chosen_of(doc: &DocumentMut, experiment: &str) -> Option<String> {
    doc.get("experiments")
        .and_then(|e| e.get(experiment))
        .and_then(|e| e.get("chosen"))
        .and_then(Item::as_str)
        .map(str::to_owned)
}

/// The preset an experiment was made from: `preset = "<name>"` in its table.
pub fn preset_of(doc: &DocumentMut, experiment: &str) -> Option<String> {
    doc.get("experiments")
        .and_then(|e| e.get(experiment))
        .and_then(|e| e.get("preset"))
        .and_then(Item::as_str)
        .map(str::to_owned)
}

#[cfg(test)]
mod tests;

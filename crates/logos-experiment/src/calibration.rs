//! Adaptive calibration: finding parameter values that make the model's
//! metrics match observed values, in waves of runs where each wave is chosen from the results
//! so far.
//!
//! Five methods:
//! - **ABC-SMC** (approximate Bayesian computation, sequential Monte Carlo; Beaumont et al.
//!   2009, "Adaptive approximate Bayesian computation"): a population of parameter sets moves
//!   from the prior towards the posterior as the tolerance shrinks. Each wave perturbs the
//!   previous population with a Gaussian kernel (twice its weighted variance), keeps the runs
//!   within the new tolerance (a quantile of the population's distances, so it shrinks every
//!   wave; Drovandi & Pettitt 2011), and weights them by prior / proposal density. The result
//!   is a weighted sample of the posterior.
//! - **NSGA-II** (Deb et al. 2002): a genetic algorithm with one objective per target (its
//!   scaled error), so trade-offs between targets show as a Pareto front rather than being
//!   hidden in a single distance.
//! - **GP expected improvement** (Jones, Schonlau & Welch 1998): a Gaussian-process surrogate
//!   of the log distance (`surrogate::Gp`) chooses the points most likely to improve on the best
//!   so far; a batch is spread out by penalizing candidates near points already chosen.
//! - **Simulated annealing** (Kirkpatrick, Gelatt & Vecchi 1983): one bounded random-walk
//!   proposal per iteration, accepted according to the current temperature.
//! - **DE/rand/1/bin** (Storn & Price 1997): a population-based differential-evolution search
//!   that mutates three distinct members and crosses the mutant with the target member.
//!
//! Two more read one batch of runs instead of steering waves:
//! - **A shared sample**: one space-filling sample that every method able to share it reads
//!   (Janssen's *Introduction to Agent-Based Modeling*, ch. 13, fits Artificial Anasazi three
//!   ways and compares the estimates): the settings within the tolerance of the best, rejection
//!   ABC, pattern-oriented acceptance and a Gaussian-process surrogate, side by side.
//! - **A profile**: each parameter varied across its range with the others at a point (the
//!   best fit), to show which parameters the data pin down and which have a flat fit.
//!
//! How a setting is judged: the root mean square of the targets' scaled errors, or Janssen,
//! DeCaro and Lee's (2022) fit index I = 1 − Σ|observed − simulated| / Σ|observed| per series,
//! averaged over the series. A setting's runs are summarized by the fit of their mean values,
//! or by the median, mean or trimmed mean of the runs' own fits (ch. 13 uses the median: a few
//! runs that never match dominate a mean). Qualitative patterns ("count homesteads >= 20") are
//! passed or failed by each run, per condition. Targets marked holdout are left out of the fit
//! and reported beside it.
//!
//! The runner is independent of NetLogo: `next_batch` gives parameter sets to run, and
//! `observe_runs` takes what each of their runs produced (`observe` takes one row of values per
//! setting, replicates averaged by the caller); the state can be saved between waves and
//! resumed.

use std::path::Path;

use serde::{Deserialize, Serialize};

use crate::design::{
    Design, DesignMethod, Rng, VariableRange, lhs_unit, morris_unit, row_of_settings,
};
use crate::optim::{Hybrid, HybridConfig, LocalSearch};
use crate::results::ResultsDir;
use crate::surrogate::{Gp, Kernel, metric_at};

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Parameter {
    pub name: String,
    pub min: f64,
    pub max: f64,
}

/// A metric to match: its observed value, and the scale its error is measured in (the observed
/// value's size when left out, or 1 when that is 0).
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Target {
    pub metric: String,
    pub observed: f64,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub scale: Option<f64>,
    /// The step the value was observed at; the run's final value when left out. A metric's
    /// targets at several steps make a series.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub step: Option<u64>,
    /// Left out of the fit and reported beside it, to see whether the fit holds on values it
    /// wasn't fitted to.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub holdout: bool,
}

/// How a setting's values are compared with the observed ones.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum Fit {
    /// The root mean square of the targets' scaled errors: 0 is a perfect match.
    #[default]
    Distance,
    /// Janssen, DeCaro and Lee's (2022) index per series, I = 1 − Σ|observed − simulated| /
    /// Σ|observed| (1 a perfect fit, below 0 an error larger than the data), averaged over the
    /// series; the calibration minimizes 1 − I.
    Index,
}

/// How a setting's runs are summarized into its fit.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum Summary {
    /// The fit of the runs' mean values.
    #[default]
    MeanValues,
    /// The median of the runs' fits: a few runs that never match don't dominate it.
    Median,
    /// The mean of the runs' fits.
    Mean,
    /// The mean of the runs' fits without the best and worst tenth.
    TrimmedMean,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum PatternOp {
    #[serde(rename = "<")]
    Lt,
    #[serde(rename = "<=")]
    Le,
    #[serde(rename = ">")]
    Gt,
    #[serde(rename = ">=")]
    Ge,
}

/// A qualitative pattern the model must reproduce, as a metric's value against a threshold,
/// passed or failed by each run.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Pattern {
    pub metric: String,
    pub op: PatternOp,
    pub value: f64,
    /// The step the metric is read at; the run's final value when left out.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub step: Option<u64>,
}

impl Pattern {
    pub fn label(&self) -> String {
        let op = match self.op {
            PatternOp::Lt => "<",
            PatternOp::Le => "<=",
            PatternOp::Gt => ">",
            PatternOp::Ge => ">=",
        };
        let at = self.step.map_or(String::new(), |s| format!(" at step {s}"));
        format!("{} {op} {}{at}", self.metric, self.value)
    }

    /// Whether a run's value passes; a run without a number fails.
    pub fn passes(&self, v: f64) -> bool {
        v.is_finite()
            && match self.op {
                PatternOp::Lt => v < self.value,
                PatternOp::Le => v <= self.value,
                PatternOp::Gt => v > self.value,
                PatternOp::Ge => v >= self.value,
            }
    }
}

/// What one run of a setting produced: the combination of the experiment's other swept
/// variables it ran under (empty when there are none), each target's value and each pattern's.
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RunObservation {
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub condition: String,
    /// One value per target; NaN (null in JSON) where the metric had no number.
    #[serde(with = "nullable::nan")]
    pub targets: Vec<f64>,
    #[serde(default, skip_serializing_if = "Vec::is_empty", with = "nullable::nan")]
    pub patterns: Vec<f64>,
    /// For each recorded series, the run's values at that series' steps for its condition.
    #[serde(
        default,
        skip_serializing_if = "Vec::is_empty",
        with = "nullable::nan_rows"
    )]
    pub series: Vec<Vec<f64>>,
    /// For each recorded series, whether the run's metric reached 0 at some step.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub extinct: Vec<bool>,
    /// A run with a held-out seed: left out of the fit and reported beside it.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub holdout: bool,
}

/// A metric's series as recorded in a data file of the project, to set the runs' series
/// against per condition. The file is read when the calibration starts, so the calibration
/// keeps the values it was fitted to.
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SeriesTarget {
    pub metric: String,
    /// The CSV file, relative to the model's folder.
    pub file: String,
    pub step_column: String,
    pub value_column: String,
    /// A column naming the condition each row was recorded under (a value of one of the
    /// experiment's other swept variables); without it a row is for every condition.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub condition_column: Option<String>,
    /// Steps from here on are held out: the rules don't use them and are reported on them
    /// apart.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub holdout_from: Option<u64>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub points: Vec<SeriesPoint>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SeriesPoint {
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub condition: String,
    pub step: u64,
    pub value: f64,
}

impl SeriesTarget {
    /// The points recorded for a run's condition: those of its condition, or every point when
    /// the file has no condition column.
    pub fn points_for(&self, condition: &str) -> Vec<&SeriesPoint> {
        self.points
            .iter()
            .filter(|p| condition_matches(condition, &p.condition))
            .collect()
    }
}

/// Whether a run's condition ("paradigm = satisficing, rate = 0.2") is the recorded one
/// ("satisficing", or the whole condition); an empty recorded condition is every condition.
pub fn condition_matches(run: &str, recorded: &str) -> bool {
    let recorded = recorded.trim().trim_matches('"');
    recorded.is_empty()
        || run == recorded
        || run
            .split(", ")
            .any(|part| part.split(" = ").nth(1) == Some(recorded))
}

/// What an acceptance rule measures on a condition's mean series against the recorded one.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum Measure {
    /// The model's highest value over the recorded one's (1 is the same height).
    PeakHeight,
    /// The step of the model's highest value over the recorded one's (1 is the same time).
    PeakTime,
    /// The root mean square of the differences, in the metric's units.
    Rms,
    /// Pearson's correlation of the two series.
    Correlation,
    /// The share of the condition's runs whose metric reached 0.
    Extinction,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum RuleOp {
    #[serde(rename = "<")]
    Lt,
    #[serde(rename = "<=")]
    Le,
    #[serde(rename = ">")]
    Gt,
    #[serde(rename = ">=")]
    Ge,
    /// Within the value of 1, for a ratio: |v − 1| ≤ value.
    #[serde(rename = "within")]
    Within,
}

/// One row of an acceptance rule; a condition is accepted when every row passes.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AcceptRule {
    /// The recorded series, by its place in the spec's.
    pub series: usize,
    pub measure: Measure,
    pub op: RuleOp,
    pub value: f64,
}

impl AcceptRule {
    pub fn label(&self, spec: &Spec) -> String {
        let metric = spec
            .series
            .get(self.series)
            .map_or("?", |s| s.metric.as_str());
        let measure = match self.measure {
            Measure::PeakHeight => "peak height ratio",
            Measure::PeakTime => "peak time ratio",
            Measure::Rms => "RMS error",
            Measure::Correlation => "correlation",
            Measure::Extinction => "extinct runs",
        };
        let op = match self.op {
            RuleOp::Lt => "<".to_owned(),
            RuleOp::Le => "<=".to_owned(),
            RuleOp::Gt => ">".to_owned(),
            RuleOp::Ge => ">=".to_owned(),
            RuleOp::Within => "within ±".to_owned(),
        };
        let target = if self.op == RuleOp::Within {
            format!("{} of 1", self.value)
        } else {
            self.value.to_string()
        };
        format!("{metric}: {measure} {op} {target}")
    }

    pub fn passes(&self, v: f64) -> bool {
        v.is_finite()
            && match self.op {
                RuleOp::Lt => v < self.value,
                RuleOp::Le => v <= self.value,
                RuleOp::Gt => v > self.value,
                RuleOp::Ge => v >= self.value,
                RuleOp::Within => (v - 1.0).abs() <= self.value,
            }
    }
}

/// A measure of the model's series `m` against the recorded `r` at `steps`; `extinct` is the
/// share of runs whose metric reached 0.
pub fn measure(kind: Measure, steps: &[u64], m: &[f64], r: &[f64], extinct: f64) -> f64 {
    let pairs: Vec<(u64, f64, f64)> = steps
        .iter()
        .zip(m)
        .zip(r)
        .filter(|((_, a), b)| a.is_finite() && b.is_finite())
        .map(|((s, a), b)| (*s, *a, *b))
        .collect();
    if pairs.is_empty() && kind != Measure::Extinction {
        return f64::NAN;
    }
    let peak = |f: fn(&(u64, f64, f64)) -> f64| {
        pairs
            .iter()
            .max_by(|a, b| f(a).total_cmp(&f(b)))
            .copied()
            .unwrap()
    };
    match kind {
        Measure::PeakHeight => peak(|p| p.1).1 / peak(|p| p.2).2,
        Measure::PeakTime => {
            let (tm, tr) = (peak(|p| p.1).0, peak(|p| p.2).0);
            if tr == 0 {
                f64::NAN
            } else {
                tm as f64 / tr as f64
            }
        }
        Measure::Rms => {
            (pairs.iter().map(|p| (p.1 - p.2).powi(2)).sum::<f64>() / pairs.len() as f64).sqrt()
        }
        Measure::Correlation => {
            let n = pairs.len() as f64;
            let (ma, mb) = (
                pairs.iter().map(|p| p.1).sum::<f64>() / n,
                pairs.iter().map(|p| p.2).sum::<f64>() / n,
            );
            let cov: f64 = pairs.iter().map(|p| (p.1 - ma) * (p.2 - mb)).sum();
            let va: f64 = pairs.iter().map(|p| (p.1 - ma).powi(2)).sum();
            let vb: f64 = pairs.iter().map(|p| (p.2 - mb).powi(2)).sum();
            if va > 0.0 && vb > 0.0 {
                cov / (va * vb).sqrt()
            } else {
                f64::NAN
            }
        }
        Measure::Extinction => extinct,
    }
}

/// Reads each recorded series' points from its file, relative to `dir` (the model's folder).
pub fn resolve_series(dir: &Path, spec: &mut Spec) -> Result<(), String> {
    for s in &mut spec.series {
        let path = dir.join(&s.file);
        let text =
            std::fs::read_to_string(&path).map_err(|e| format!("can't read {}: {e}", s.file))?;
        let mut lines = text.lines().filter(|l| !l.trim().is_empty());
        let cells = |l: &str| -> Vec<String> {
            l.split(',')
                .map(|c| c.trim().trim_matches('"').to_owned())
                .collect()
        };
        let header = cells(lines.next().ok_or_else(|| format!("{} is empty", s.file))?);
        let col = |name: &str| {
            header.iter().position(|h| h == name).ok_or_else(|| {
                format!(
                    "{} has no column {name}; its columns are {}",
                    s.file,
                    header.join(", ")
                )
            })
        };
        let (step, value) = (col(&s.step_column)?, col(&s.value_column)?);
        let condition = match &s.condition_column {
            Some(c) if !c.trim().is_empty() => Some(col(c)?),
            _ => None,
        };
        s.points = lines
            .filter_map(|l| {
                let row = cells(l);
                let at = row.get(step)?.parse::<f64>().ok()?;
                let v = row.get(value)?.parse::<f64>().ok()?;
                (at >= 0.0 && v.is_finite()).then(|| SeriesPoint {
                    condition: condition
                        .and_then(|c| row.get(c).cloned())
                        .unwrap_or_default(),
                    step: at.round() as u64,
                    value: v,
                })
            })
            .collect();
        if s.points.is_empty() {
            return Err(format!(
                "{} has no rows with numbers in {} and {}",
                s.file, s.step_column, s.value_column
            ));
        }
    }
    Ok(())
}

/// JSON has no NaN or infinity: they are written as null, and read back as NaN for a value
/// and as infinity for a distance.
mod nullable {
    use serde::{Deserialize, Deserializer, Serialize, Serializer};

    fn out(v: &[f64]) -> Vec<Option<f64>> {
        v.iter().map(|x| x.is_finite().then_some(*x)).collect()
    }

    fn back(v: Vec<Option<f64>>, missing: f64) -> Vec<f64> {
        v.into_iter().map(|x| x.unwrap_or(missing)).collect()
    }

    macro_rules! flat {
        ($name:ident, $missing:expr) => {
            pub mod $name {
                use super::*;
                pub fn serialize<S: Serializer>(v: &[f64], s: S) -> Result<S::Ok, S::Error> {
                    out(v).serialize(s)
                }
                pub fn deserialize<'de, D: Deserializer<'de>>(d: D) -> Result<Vec<f64>, D::Error> {
                    Ok(back(Vec::deserialize(d)?, $missing))
                }
            }
        };
    }

    macro_rules! rows {
        ($name:ident, $missing:expr) => {
            pub mod $name {
                use super::*;
                pub fn serialize<S: Serializer>(v: &[Vec<f64>], s: S) -> Result<S::Ok, S::Error> {
                    v.iter().map(|r| out(r)).collect::<Vec<_>>().serialize(s)
                }
                pub fn deserialize<'de, D: Deserializer<'de>>(
                    d: D,
                ) -> Result<Vec<Vec<f64>>, D::Error> {
                    let rows: Vec<Vec<Option<f64>>> = Vec::deserialize(d)?;
                    Ok(rows.into_iter().map(|r| back(r, $missing)).collect())
                }
            }
        };
    }

    flat!(nan, f64::NAN);
    flat!(inf, f64::INFINITY);

    pub mod inf_one {
        use super::*;
        pub fn serialize<S: Serializer>(v: &f64, s: S) -> Result<S::Ok, S::Error> {
            v.is_finite().then_some(*v).serialize(s)
        }
        pub fn deserialize<'de, D: Deserializer<'de>>(d: D) -> Result<f64, D::Error> {
            Ok(Option::<f64>::deserialize(d)?.unwrap_or(f64::INFINITY))
        }
    }
    rows!(nan_rows, f64::NAN);
    rows!(inf_rows, f64::INFINITY);
}

impl Target {
    fn scale(&self) -> f64 {
        self.scale.filter(|s| *s > 0.0).unwrap_or_else(|| {
            if self.observed != 0.0 {
                self.observed.abs()
            } else {
                1.0
            }
        })
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "kebab-case")]
pub enum Method {
    /// `particles` runs per wave; each wave's tolerance is the `quantile` of the current
    /// population's distances.
    AbcSmc {
        particles: usize,
        waves: usize,
        quantile: f64,
    },
    /// `population` runs per generation.
    Nsga2 {
        population: usize,
        generations: usize,
    },
    /// Differential evolution with mutation factor `f` and binomial crossover rate `cr`.
    DifferentialEvolution {
        population: usize,
        f: f64,
        cr: f64,
        generations: usize,
    },
    /// `initial` space-filling runs, then `waves` batches of `batch` runs.
    GpEi {
        initial: usize,
        batch: usize,
        waves: usize,
    },
    /// One bounded random-walk proposal per iteration. `step_size` is a fraction of each
    /// parameter's range, and `cooling_rate` multiplies the temperature after each observation.
    SimulatedAnnealing {
        iterations: usize,
        initial_temperature: f64,
        cooling_rate: f64,
        step_size: f64,
    },
    /// IPOP-CMA-ES (Auger and Hansen 2005) over the parameters, `generations` waves of it with
    /// up to `restarts` restarts at double the population, then `polish_waves` waves of a local
    /// search from the best setting (docs/hybrid-evolutionary-calibration.md).
    HybridEvolutionary {
        generations: usize,
        #[serde(default)]
        restarts: usize,
        /// The first generation's settings; `4 + floor(3 ln n)` when left out.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        population: Option<usize>,
        /// The first step size, as a fraction of each parameter's range.
        #[serde(default = "default_sigma")]
        sigma: f64,
        #[serde(default)]
        local_search: LocalSearch,
        #[serde(default = "default_polish_waves")]
        polish_waves: usize,
    },
    /// Morris screening (Morris 1991), then `then` on the parameters it finds matter, the
    /// others held at their values in the best screening run (docs/morris-to-fit.md). One
    /// wave of `trajectories` trajectories of `parameters + 1` settings each.
    MorrisFit {
        trajectories: usize,
        /// The grid levels of the trajectories: even, at least 2.
        #[serde(default = "default_levels")]
        levels: usize,
        /// A parameter is kept when its mean absolute elementary effect is at least this
        /// fraction of the largest one.
        #[serde(default = "default_keep")]
        keep: f64,
        /// What fits the kept parameters: differential evolution, simulated annealing or the
        /// hybrid evolutionary method.
        then: Box<Method>,
    },
    /// One space-filling sample of `settings` parameter sets, which every method that can
    /// share it reads.
    Sample { settings: usize },
    /// Each parameter at `steps` values across its range, the others held at `center`.
    Profile { center: Vec<f64>, steps: usize },
}

impl Default for Method {
    fn default() -> Method {
        Method::AbcSmc {
            particles: 100,
            waves: 5,
            quantile: 0.5,
        }
    }
}

impl Method {
    pub fn as_str(&self) -> &'static str {
        match self {
            Method::AbcSmc { .. } => "abc-smc",
            Method::Nsga2 { .. } => "nsga2",
            Method::DifferentialEvolution { .. } => "differential-evolution",
            Method::GpEi { .. } => "gp-ei",
            Method::SimulatedAnnealing { .. } => "simulated-annealing",
            Method::HybridEvolutionary { .. } => "hybrid-evolutionary",
            Method::MorrisFit { .. } => "morris-fit",
            Method::Sample { .. } => "sample",
            Method::Profile { .. } => "profile",
        }
    }

    /// The waves it runs.
    pub fn waves(&self) -> usize {
        match self {
            Method::AbcSmc { waves, .. } => *waves,
            Method::Nsga2 { generations, .. } => *generations,
            Method::DifferentialEvolution { generations, .. } => *generations,
            Method::GpEi { waves, .. } => waves + 1,
            Method::SimulatedAnnealing { iterations, .. } => *iterations,
            Method::HybridEvolutionary {
                generations,
                polish_waves,
                local_search,
                ..
            } => {
                generations
                    + if *local_search == LocalSearch::None {
                        0
                    } else {
                        *polish_waves
                    }
            }
            Method::MorrisFit { then, .. } => 1 + then.waves(),
            Method::Sample { .. } | Method::Profile { .. } => 1,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Spec {
    pub method: Method,
    pub parameters: Vec<Parameter>,
    pub targets: Vec<Target>,
    #[serde(default = "default_seed")]
    pub seed: u64,
    #[serde(default)]
    pub fit: Fit,
    #[serde(default)]
    pub summary: Summary,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub patterns: Vec<Pattern>,
    /// Weights that share a whole (a heterogeneous mix's paradigms), calibrated together.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub shares: Vec<ShareGroup>,
    /// What the calibration is, in a few words ("a mix of 2 paradigms"), for the saved list.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub label: Option<String>,
    /// Series recorded in the data, and the rules a condition's mean series must pass against
    /// them.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub series: Vec<SeriesTarget>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub rules: Vec<AcceptRule>,
    /// Values of the replicate or seed variable whose runs are held out of the fit and
    /// reported beside it.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub holdout_seeds: Vec<String>,
    /// Replicates of every setting, seeded by the calibration: with common random numbers, and
    /// with as many more as each setting's fit needs (docs/common-random-numbers.md,
    /// docs/adaptive-replication.md). Left out, a setting's runs are the experiment's own
    /// repetitions.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub replication: Option<Replication>,
}

/// How a calibration replicates and seeds each setting's runs.
///
/// Each replicate is a run that sets `random-seed` itself, so the experiment must run each
/// design row once (repetitions 1) and not set `random-seed` of its own.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Replication {
    /// Runs of each setting in a wave; with `adaptive`, the first round of them and the
    /// number added in each later round.
    pub replicates: usize,
    /// Every setting of a wave is run with the same seeds (common random numbers), so the
    /// differences between settings are not the seeds' luck. When false each run has a seed of
    /// its own. Either way the seeds follow from the calibration's seed alone.
    #[serde(default = "default_true")]
    pub common_random_numbers: bool,
    /// Add replicates to the settings whose fit is still uncertain.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub adaptive: Option<AdaptiveReplication>,
}

fn default_sigma() -> f64 {
    0.3
}

fn default_polish_waves() -> usize {
    40
}

fn default_levels() -> usize {
    4
}

fn default_keep() -> f64 {
    0.1
}

fn default_true() -> bool {
    true
}

/// Replicates are added to a setting, `Replication::replicates` at a time, until the 95%
/// confidence interval of the mean of its runs' own distances has a half-width below
/// `half_width` (in the units of the distance), or it has `max_replicates` runs.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AdaptiveReplication {
    pub half_width: f64,
    pub max_replicates: usize,
}

/// A request for replicates of one setting of a wave: replicate numbers `first` up to
/// `first + count`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct Ask {
    pub setting: usize,
    pub first: usize,
    pub count: usize,
}

/// SplitMix64 (Steele, Lea and Flood 2014): a fixed integer mix, the same on every platform.
fn mix64(mut z: u64) -> u64 {
    z = z.wrapping_add(0x9E37_79B9_7F4A_7C15);
    z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
    z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
    z ^ (z >> 31)
}

/// The variable a replicated wave sets in every run.
pub const SEED_VARIABLE: &str = "random-seed";

/// Weights calibrated as shares of a whole: `weights` always sum to 1, `off` are 0. A group of
/// k weights is k − 1 parameters, fractions in [0, 1] broken off what is left in turn
/// (stick-breaking), spread so a uniform sample of the fractions is a uniform sample of the
/// mixes; so the surrogate and ABC work on it unchanged.
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ShareGroup {
    pub label: String,
    pub weights: Vec<String>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub off: Vec<String>,
}

impl Spec {
    /// The space a calibration searches: the parameters, then each share group's fractions.
    pub fn space(&self) -> Vec<Parameter> {
        let mut out = self.parameters.clone();
        for g in &self.shares {
            for i in 1..g.weights.len() {
                out.push(Parameter {
                    name: format!("{}: fraction {i}", g.label),
                    min: 0.0,
                    max: 1.0,
                });
            }
        }
        out
    }

    /// The variables reported for a point: the parameters, then each group's weights.
    pub fn reported(&self) -> Vec<String> {
        let mut out: Vec<String> = self.parameters.iter().map(|p| p.name.clone()).collect();
        out.extend(self.shares.iter().flat_map(|g| g.weights.iter().cloned()));
        out
    }

    /// A point's reported values: the parameters' values, then each group's weights.
    pub fn reported_values(&self, point: &[f64]) -> Vec<f64> {
        let n = self.parameters.len();
        let mut out: Vec<f64> = point.iter().take(n).copied().collect();
        let mut at = n;
        for g in &self.shares {
            let k = g.weights.len();
            let fractions = point.get(at..at + k.saturating_sub(1)).unwrap_or(&[]);
            out.extend(stick_breaking(fractions, k));
            at += k.saturating_sub(1);
        }
        out
    }

    /// Every variable a run of a point sets: the reported ones, then the weights held at 0.
    pub fn variables(&self) -> Vec<String> {
        let mut out = self.reported();
        out.extend(self.shares.iter().flat_map(|g| g.off.iter().cloned()));
        out
    }

    /// The values of [`Spec::variables`] for a point.
    pub fn expand(&self, point: &[f64]) -> Vec<f64> {
        let mut out = self.reported_values(point);
        out.extend(self.shares.iter().flat_map(|g| g.off.iter().map(|_| 0.0)));
        out
    }

    /// The waves the calibration runs: one when there is nothing to search (a mix of one
    /// paradigm and no parameters).
    pub fn waves(&self) -> usize {
        if self.space().is_empty() {
            1
        } else {
            self.method.waves()
        }
    }

    /// The design a wave runs: its points' variables as a table.
    pub fn wave_design(&self, batch: &[Vec<f64>]) -> Design {
        let ranges = self
            .parameters
            .iter()
            .map(|p| VariableRange {
                name: p.name.clone(),
                min: p.min,
                max: p.max,
            })
            .chain(
                self.variables()
                    .into_iter()
                    .skip(self.parameters.len())
                    .map(|name| VariableRange {
                        name,
                        min: 0.0,
                        max: 1.0,
                    }),
            )
            .collect();
        Design {
            method: DesignMethod::LatinHypercube,
            samples: batch.len(),
            seed: self.seed,
            second_order: false,
            levels: 4,
            maximin_tries: 1,
            ranges,
            table: batch.iter().map(|p| self.expand(p)).collect(),
        }
    }

    /// The seed of replicate `replicate` of setting `setting` in wave `wave` (both from 1): a
    /// positive number below 2^31, from the calibration's seed. With common random numbers it
    /// is the same for every setting and wave, so replicate 1 of two settings is the same
    /// random stream.
    pub fn replicate_seed(&self, wave: usize, setting: usize, replicate: usize) -> u64 {
        let common = self
            .replication
            .as_ref()
            .is_none_or(|r| r.common_random_numbers);
        let mut z = mix64(self.seed ^ 0x5eed_c0de);
        if !common {
            z = mix64(z ^ wave as u64);
            z = mix64(z ^ setting as u64);
        }
        z = mix64(z ^ replicate as u64);
        1 + z % 2_147_483_646
    }

    /// The design of one round of a replicated wave: for each request, its setting's row once
    /// for each replicate asked, with the replicate's seed in `random-seed`.
    pub fn replicated_design(&self, batch: &[Vec<f64>], wave: usize, asks: &[Ask]) -> Design {
        let points: Vec<Vec<f64>> = batch.to_vec();
        let mut design = self.wave_design(&points);
        design.ranges.push(VariableRange {
            name: SEED_VARIABLE.into(),
            min: 1.0,
            max: 2_147_483_646.0,
        });
        design.table = asks
            .iter()
            .flat_map(|a| (a.first..a.first + a.count).map(move |r| (a.setting, r)))
            .map(|(setting, r)| {
                let mut row = self.expand(&batch[setting]);
                row.push(self.replicate_seed(wave, setting + 1, r + 1) as f64);
                row
            })
            .collect();
        design.samples = design.table.len();
        design
    }

    /// The first round of a replicated wave: every setting's first replicates. Empty without
    /// replication.
    pub fn first_round(&self, settings: usize) -> Vec<Ask> {
        match &self.replication {
            Some(r) => (0..settings)
                .map(|setting| Ask {
                    setting,
                    first: 0,
                    count: r.replicates.max(1),
                })
                .collect(),
            None => Vec::new(),
        }
    }
}

/// k weights summing to 1 from k − 1 fractions in [0, 1]: each takes its share of what is left.
/// Fraction i becomes 1 − (1 − u)^(1 / (k − 1 − i)), so uniform fractions give uniform mixes
/// (a flat Dirichlet).
pub fn stick_breaking(fractions: &[f64], k: usize) -> Vec<f64> {
    if k == 0 {
        return Vec::new();
    }
    let mut left = 1.0;
    let mut out = Vec::with_capacity(k);
    for i in 0..k - 1 {
        let u = fractions.get(i).copied().unwrap_or(0.0).clamp(0.0, 1.0);
        let f = 1.0 - (1.0 - u).powf(1.0 / (k - 1 - i) as f64);
        out.push(left * f);
        left -= left * f;
    }
    out.push(left);
    out
}

fn default_seed() -> u64 {
    42
}

#[derive(Debug, thiserror::Error, PartialEq)]
pub enum CalibrationError {
    #[error("calibrate at least one parameter or mix")]
    NoParameters,
    #[error("give at least one target metric with its observed value")]
    NoTargets,
    #[error("the range of {0} must have finite min < max")]
    BadRange(String),
    #[error("{0}")]
    BadMethod(String),
}

/// One wave: the parameter sets run, the target metrics each produced, and its distances.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Wave {
    pub points: Vec<Vec<f64>>,
    /// One row per point, one value per target (the mean over its runs); NaN where the metric
    /// had no number.
    #[serde(with = "nullable::nan_rows")]
    pub outputs: Vec<Vec<f64>>,
    /// Each point's fit as distance (smaller is better): infinite where a metric had no number.
    #[serde(with = "nullable::inf")]
    pub distances: Vec<f64>,
    /// ABC-SMC: the tolerance this wave accepted at.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub epsilon: Option<f64>,
    /// Each point's runs, when they were observed one by one.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub runs: Vec<Vec<RunObservation>>,
    /// Each point's runs' own distances.
    #[serde(
        default,
        skip_serializing_if = "Vec::is_empty",
        with = "nullable::inf_rows"
    )]
    pub run_distances: Vec<Vec<f64>>,
}

/// A weighted parameter set of the ABC population or a member of the NSGA-II population.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Member {
    pub point: Vec<f64>,
    pub weight: f64,
    pub distance: f64,
    /// NSGA-II: the scaled error for each target.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub objectives: Vec<f64>,
}

/// The calibration's state: everything needed to continue it.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Calibration {
    pub spec: Spec,
    pub waves: Vec<Wave>,
    /// ABC-SMC: the current population; NSGA-II: the current parents.
    pub population: Vec<Member>,
    rng: u64,
    /// A batch handed out and not yet observed.
    #[serde(default)]
    pending: Option<Vec<Vec<f64>>>,
    #[serde(default)]
    annealing_current: Option<Vec<f64>>,
    #[serde(default)]
    annealing_distance: Option<f64>,
    #[serde(default)]
    annealing_temperature: Option<f64>,
    /// Differential evolution: the trials of the batch being run, so results are paired with
    /// their parents by the trial itself and not by position.
    #[serde(default)]
    de_batch: Option<Vec<Vec<f64>>>,
    /// The hybrid evolutionary search's state.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    hybrid: Option<Hybrid>,
    /// What Morris screening found, once its wave is read; the method is then the one that
    /// fits the kept parameters.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub screening: Option<Screening>,
}

/// What the hybrid evolutionary method has done.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct HybridReport {
    /// What it is doing now.
    pub phase: String,
    pub restarts: usize,
    /// Why each run of the evolution strategy ended.
    pub stops: Vec<String>,
}

/// The outcome of Morris screening (Morris 1991; Campolongo, Cariboni and Saltelli 2007): each
/// parameter's elementary effects on the distance, and which parameters were kept.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Screening {
    pub names: Vec<String>,
    /// The mean elementary effect of each parameter on the distance (per unit of its range).
    pub mu: Vec<f64>,
    /// The mean absolute elementary effect: how much the parameter matters.
    pub mu_star: Vec<f64>,
    /// The standard deviation of the elementary effects: interactions and nonlinearity.
    pub sigma: Vec<f64>,
    pub kept: Vec<bool>,
    /// For each parameter left out, the value it was held at.
    pub fixed: Vec<Option<f64>>,
    /// The ranges the parameters had before the fit narrowed them.
    pub original: Vec<Parameter>,
    pub trajectories: usize,
    pub levels: usize,
    pub keep: f64,
    /// The method fitting the kept parameters.
    pub then: String,
}

/// Summary of one parameter's posterior (ABC-SMC) or of the best points (other methods).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ParameterEstimate {
    pub name: String,
    pub mean: f64,
    pub sd: f64,
    /// 2.5% and 97.5% weighted quantiles.
    pub low: f64,
    pub high: f64,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CalibrationResult {
    pub method: String,
    pub runs: usize,
    pub waves: usize,
    pub done: bool,
    /// The parameter set with the smallest distance observed, and that distance.
    pub best: Vec<f64>,
    pub best_distance: f64,
    /// Morris screening's outcome, for a calibration that began with it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub screening: Option<Screening>,
    /// The hybrid evolutionary method: why each run of its evolution strategy ended, and the
    /// restarts it used.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub hybrid: Option<HybridReport>,
    pub estimates: Vec<ParameterEstimate>,
    /// ABC-SMC: the effective sample size of the population.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub effective_sample_size: Option<f64>,
    /// NSGA-II: the non-dominated members.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub pareto: Vec<Member>,
    #[serde(default)]
    pub fit: Fit,
    #[serde(default)]
    pub summary: Summary,
    /// How much worse than the best a fit can be and still count as about as good: a tenth of
    /// the best distance, twice the standard error of the best setting's runs, or 0.02,
    /// whichever is largest.
    #[serde(default)]
    pub tolerance: f64,
    /// The best setting's runs' own distances, to show the runs that don't match.
    #[serde(default, skip_serializing_if = "Vec::is_empty", with = "nullable::inf")]
    pub best_runs: Vec<f64>,
    /// The best setting's fit under each condition (each combination of the other swept
    /// variables).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub conditions: Vec<ConditionFit>,
    /// Each condition's own best setting, and whether it fits about as well as the best
    /// condition (equifinality across paradigms, say).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub condition_best: Vec<ConditionFit>,
    /// Each pattern at the best setting: the runs that passed, per condition.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub patterns: Vec<PatternCheck>,
    /// The holdout targets' distance at the best setting.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub holdout_distance: Option<f64>,
    /// The observed values fitted (targets not held out), and AIC and BIC from the best
    /// setting's squared scaled errors, when there are more values than parameters plus one.
    #[serde(default)]
    pub observations: usize,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub aic: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub bic: Option<f64>,
    /// The settings within the tolerance of the best, in groups that are far apart in
    /// parameter space: more than one group means several explanations fit about as well.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub clusters: Vec<Cluster>,
    /// A shared sample: each method's estimates from it.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub comparison: Vec<MethodEstimate>,
    /// Where the best setting falls when each setting's runs are resampled (a bootstrap over
    /// seeds): how firmly the runs fix each estimate.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub bootstrap: Vec<ParameterEstimate>,
    /// A profile: the fit along each parameter.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub profiles: Vec<ProfileLine>,
    /// The reported variables (the parameters, then the mixes' weights) and the best setting's
    /// values of them.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub variables: Vec<String>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub best_values: Vec<f64>,
    /// The acceptance rule at the best setting, per condition.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub acceptance: Vec<AcceptanceCheck>,
    /// The recorded series and the best setting's mean series, per condition.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub series_fits: Vec<SeriesFit>,
    /// The runs with held-out seeds at the best setting: their fit.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub holdout_seed_distance: Option<f64>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AcceptanceCheck {
    pub condition: String,
    pub rules: Vec<RuleCheck>,
    /// Every rule passes on the fitted runs and steps.
    pub passed: bool,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RuleCheck {
    pub label: String,
    #[serde(with = "nullable::inf_one")]
    pub value: f64,
    pub passed: bool,
    /// On the held-out steps, and on the runs with held-out seeds.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub holdout_steps: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub holdout_steps_passed: Option<bool>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub holdout_seeds: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub holdout_seeds_passed: Option<bool>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SeriesFit {
    pub condition: String,
    pub metric: String,
    pub steps: Vec<u64>,
    pub recorded: Vec<f64>,
    #[serde(with = "nullable::nan")]
    pub model: Vec<f64>,
    /// Steps from here on were held out.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub holdout_from: Option<u64>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ConditionFit {
    pub condition: String,
    #[serde(with = "nullable::inf_one")]
    pub distance: f64,
    pub runs: usize,
    /// The setting, for a condition's own best.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub point: Vec<f64>,
    /// For a condition's own best: within the tolerance of the best condition's.
    #[serde(default)]
    pub near_best: bool,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PatternCheck {
    pub label: String,
    /// (condition, runs that passed, runs).
    pub conditions: Vec<(String, usize, usize)>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Cluster {
    pub settings: usize,
    pub best: Vec<f64>,
    pub best_distance: f64,
    pub low: Vec<f64>,
    pub high: Vec<f64>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct MethodEstimate {
    /// `tolerance`, `rejection`, `patterns` or `surrogate`.
    pub method: String,
    /// The settings it accepted (for the surrogate, predicted points).
    pub settings: usize,
    pub estimates: Vec<ParameterEstimate>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ProfileLine {
    pub parameter: String,
    pub values: Vec<f64>,
    #[serde(with = "nullable::inf")]
    pub distances: Vec<f64>,
    /// The share of the range whose fit is within the tolerance of this line's best.
    pub flat_share: f64,
    /// `flat`, `loose` or `pinned`.
    pub verdict: String,
}

// ---- small numeric helpers ------------------------------------------------------------------

impl Rng {
    /// Standard normal by Box–Muller.
    fn normal(&mut self) -> f64 {
        let u1 = self.next_f64().max(1e-300);
        let u2 = self.next_f64();
        (-2.0 * u1.ln()).sqrt() * (2.0 * std::f64::consts::PI * u2).cos()
    }
}

/// The normal CDF (Abramowitz & Stegun 7.1.26 for erf; error below 1.5e-7).
fn normal_cdf(z: f64) -> f64 {
    let x = z / std::f64::consts::SQRT_2;
    let t = 1.0 / (1.0 + 0.3275911 * x.abs());
    let y = 1.0
        - (((((1.061405429 * t - 1.453152027) * t) + 1.421413741) * t - 0.284496736) * t
            + 0.254829592)
            * t
            * (-x * x).exp();
    0.5 * (1.0 + if x >= 0.0 { y } else { -y })
}

fn normal_pdf(z: f64) -> f64 {
    (-0.5 * z * z).exp() / (2.0 * std::f64::consts::PI).sqrt()
}

/// The `q` quantile of `values` (linear interpolation), ignoring NaN and infinity.
fn quantile(values: &[f64], q: f64) -> f64 {
    let mut v: Vec<f64> = values.iter().copied().filter(|x| x.is_finite()).collect();
    if v.is_empty() {
        return f64::INFINITY;
    }
    v.sort_by(f64::total_cmp);
    let pos = q.clamp(0.0, 1.0) * (v.len() - 1) as f64;
    let i = pos.floor() as usize;
    let f = pos - i as f64;
    if i + 1 < v.len() {
        v[i] * (1.0 - f) + v[i + 1] * f
    } else {
        v[i]
    }
}

/// Weighted mean, sd and 2.5% / 97.5% quantiles of `values`.
fn weighted_stats(values: &[f64], weights: &[f64]) -> (f64, f64, f64, f64) {
    let total: f64 = weights.iter().sum();
    let mean = values.iter().zip(weights).map(|(v, w)| v * w).sum::<f64>() / total;
    let var = values
        .iter()
        .zip(weights)
        .map(|(v, w)| w * (v - mean).powi(2))
        .sum::<f64>()
        / total;
    let mut pairs: Vec<(f64, f64)> = values
        .iter()
        .copied()
        .zip(weights.iter().copied())
        .collect();
    pairs.sort_by(|a, b| a.0.total_cmp(&b.0));
    let at = |q: f64| {
        let mut acc = 0.0;
        for (v, w) in &pairs {
            acc += w / total;
            if acc >= q {
                return *v;
            }
        }
        pairs.last().map_or(mean, |p| p.0)
    };
    (mean, var.sqrt(), at(0.025), at(0.975))
}

impl Calibration {
    pub fn new(spec: Spec) -> Result<Calibration, CalibrationError> {
        if spec.parameters.is_empty() && spec.shares.is_empty() {
            return Err(CalibrationError::NoParameters);
        }
        if let Some(g) = spec.shares.iter().find(|g| g.weights.is_empty()) {
            return Err(CalibrationError::BadMethod(format!(
                "the mix {} needs at least one weight",
                g.label
            )));
        }
        let dims = spec.space().len();
        if spec.targets.iter().all(|t| t.holdout) {
            return Err(CalibrationError::NoTargets);
        }
        for p in &spec.parameters {
            if !(p.min.is_finite() && p.max.is_finite() && p.min < p.max) {
                return Err(CalibrationError::BadRange(p.name.clone()));
            }
        }
        if let Some(r) = &spec.replication {
            if r.replicates == 0 {
                return Err(CalibrationError::BadMethod(
                    "replication needs at least one replicate of each setting".into(),
                ));
            }
            if let Some(a) = &r.adaptive {
                if r.replicates < 2 {
                    return Err(CalibrationError::BadMethod(
                        "adaptive replication needs at least two replicates in its first round"
                            .into(),
                    ));
                }
                if !(a.half_width.is_finite() && a.half_width > 0.0) {
                    return Err(CalibrationError::BadMethod(
                        "the half-width to reach must be a positive number".into(),
                    ));
                }
                if a.max_replicates < r.replicates {
                    return Err(CalibrationError::BadMethod(
                        "the most replicates must be at least those of the first round".into(),
                    ));
                }
            }
        }
        match &spec.method {
            &Method::AbcSmc {
                particles,
                waves,
                quantile,
            } => {
                if particles < 4 || waves == 0 || !(0.05..=0.95).contains(&quantile) {
                    return Err(CalibrationError::BadMethod(
                        "ABC-SMC needs at least 4 particles, 1 wave and a quantile between 0.05 and 0.95".into(),
                    ));
                }
            }
            &Method::Nsga2 {
                population,
                generations,
            } => {
                if population < 4 || generations == 0 {
                    return Err(CalibrationError::BadMethod(
                        "NSGA-II needs a population of at least 4 and 1 generation".into(),
                    ));
                }
            }
            &Method::DifferentialEvolution {
                population,
                f,
                cr,
                generations,
            } => {
                if population < 4
                    || generations == 0
                    || !(0.0..=2.0).contains(&f)
                    || !(0.0..=1.0).contains(&cr)
                {
                    return Err(CalibrationError::BadMethod(
                        "differential evolution needs a population of at least 4, 1 generation, F in 0..=2 and CR in 0..=1".into(),
                    ));
                }
            }
            Method::HybridEvolutionary {
                generations,
                population,
                sigma,
                local_search,
                polish_waves,
                ..
            } => {
                if *generations == 0
                    || population.is_some_and(|p| p < 4)
                    || !(sigma.is_finite() && *sigma > 0.0 && *sigma <= 1.0)
                    || (*local_search != LocalSearch::None && *polish_waves == 0)
                {
                    return Err(CalibrationError::BadMethod(
                        "the hybrid evolutionary method needs 1 or more generations, a population of at least 4, a step size above 0 and at most 1, and polish waves when it polishes".into(),
                    ));
                }
            }
            Method::MorrisFit {
                trajectories,
                levels,
                keep,
                then,
            } => {
                if *trajectories == 0
                    || *levels < 2
                    || !levels.is_multiple_of(2)
                    || !(keep.is_finite() && *keep > 0.0 && *keep <= 1.0)
                {
                    return Err(CalibrationError::BadMethod(
                        "Morris screening needs 1 or more trajectories, an even number of levels (at least 2) and a share to keep above 0 and at most 1".into(),
                    ));
                }
                if !matches!(
                    **then,
                    Method::DifferentialEvolution { .. }
                        | Method::SimulatedAnnealing { .. }
                        | Method::HybridEvolutionary { .. }
                ) {
                    return Err(CalibrationError::BadMethod(
                        "after Morris screening, fit with differential evolution, simulated annealing or the hybrid evolutionary method".into(),
                    ));
                }
                Calibration::new(Spec {
                    method: (**then).clone(),
                    ..spec.clone()
                })?;
            }
            &Method::GpEi {
                initial,
                batch,
                waves,
            } => {
                if initial < dims + 2 || batch == 0 || waves == 0 {
                    return Err(CalibrationError::BadMethod(format!(
                        "GP expected improvement needs at least {} initial runs, and batches of 1 or more",
                        dims + 2
                    )));
                }
            }
            &Method::SimulatedAnnealing {
                iterations,
                initial_temperature,
                cooling_rate,
                step_size,
            } => {
                if iterations == 0
                    || !initial_temperature.is_finite()
                    || initial_temperature <= 0.0
                    || !cooling_rate.is_finite()
                    || !(0.0..1.0).contains(&cooling_rate)
                    || !step_size.is_finite()
                    || step_size <= 0.0
                {
                    return Err(CalibrationError::BadMethod(
                        "simulated annealing needs iterations, a positive temperature and step size, and a cooling rate between 0 and 1".into(),
                    ));
                }
            }
            &Method::Sample { settings } => {
                if settings < (dims + 2).max(10) {
                    return Err(CalibrationError::BadMethod(format!(
                        "a shared sample needs at least {} settings",
                        (dims + 2).max(10)
                    )));
                }
            }
            Method::Profile { center, steps } => {
                let inside = center.len() == dims
                    && center
                        .iter()
                        .zip(&spec.space())
                        .all(|(c, p)| *c >= p.min && *c <= p.max);
                if !inside || *steps < 3 {
                    return Err(CalibrationError::BadMethod(
                        "a profile needs a point inside the ranges and at least 3 values per parameter".into(),
                    ));
                }
            }
        }
        Ok(Calibration {
            rng: spec.seed,
            spec,
            waves: Vec::new(),
            population: Vec::new(),
            pending: None,
            annealing_current: None,
            annealing_distance: None,
            annealing_temperature: None,
            de_batch: None,
            hybrid: None,
            screening: None,
        })
    }

    fn dims(&self) -> usize {
        self.spec.space().len()
    }

    pub fn total_waves(&self) -> usize {
        // Screening's wave comes before the waves of the method that fits the kept parameters.
        self.spec.waves() + usize::from(self.screening.is_some())
    }

    pub fn done(&self) -> bool {
        self.waves.len() >= self.total_waves() || self.hybrid.as_ref().is_some_and(Hybrid::finished)
    }

    /// The scaled error of each target fitted (not held out).
    fn objectives(&self, outputs: &[f64]) -> Vec<f64> {
        self.scaled_errors(outputs, false)
    }

    fn scaled_errors(&self, outputs: &[f64], holdout: bool) -> Vec<f64> {
        self.spec
            .targets
            .iter()
            .zip(outputs)
            .filter(|(t, _)| t.holdout == holdout)
            .map(|(t, o)| {
                if o.is_finite() {
                    ((o - t.observed) / t.scale()).abs()
                } else {
                    f64::INFINITY
                }
            })
            .collect()
    }

    /// The distance between a run's target metrics and the observed values: the root mean
    /// square of the scaled errors, or 1 − the fit index. Infinite when a metric had no number.
    pub fn distance(&self, outputs: &[f64]) -> f64 {
        self.distance_of(outputs, false)
    }

    fn distance_of(&self, outputs: &[f64], holdout: bool) -> f64 {
        match self.spec.fit {
            Fit::Distance => {
                let o = self.scaled_errors(outputs, holdout);
                if o.is_empty() {
                    return f64::NAN;
                }
                (o.iter().map(|e| e * e).sum::<f64>() / o.len() as f64).sqrt()
            }
            Fit::Index => 1.0 - self.fit_index(outputs, holdout),
        }
    }

    /// The fit index, I = 1 − Σ|observed − simulated| / Σ|observed| per series (a metric's
    /// targets), averaged over the series. An observed value of 0 counts by its scale (1 unless
    /// given). Minus infinity when a metric had no number.
    pub fn fit_index(&self, outputs: &[f64], holdout: bool) -> f64 {
        let mut series: Vec<(&str, f64, f64)> = Vec::new();
        for (t, o) in self.spec.targets.iter().zip(outputs) {
            if t.holdout != holdout {
                continue;
            }
            if !o.is_finite() {
                return f64::NEG_INFINITY;
            }
            let i = match series.iter().position(|s| s.0 == t.metric) {
                Some(i) => i,
                None => {
                    series.push((&t.metric, 0.0, 0.0));
                    series.len() - 1
                }
            };
            series[i].1 += (o - t.observed).abs();
            series[i].2 += t.scale();
        }
        if series.is_empty() {
            return f64::NAN;
        }
        series.iter().map(|(_, e, s)| 1.0 - e / s).sum::<f64>() / series.len() as f64
    }

    /// A setting's fit from its runs: per the spec's summary, with each run's own distance.
    fn summarize(&self, runs: &[RunObservation]) -> (Vec<f64>, Vec<f64>, f64) {
        // Runs with held-out seeds aren't part of the fit.
        let fitted: Vec<RunObservation> = runs.iter().filter(|r| !r.holdout).cloned().collect();
        self.summarize_all(&fitted)
    }

    fn summarize_all(&self, runs: &[RunObservation]) -> (Vec<f64>, Vec<f64>, f64) {
        let means: Vec<f64> = (0..self.spec.targets.len())
            .map(|k| {
                let v: Vec<f64> = runs
                    .iter()
                    .filter_map(|r| r.targets.get(k).copied())
                    .filter(|x| x.is_finite())
                    .collect();
                if v.is_empty() {
                    f64::NAN
                } else {
                    v.iter().sum::<f64>() / v.len() as f64
                }
            })
            .collect();
        let own: Vec<f64> = runs.iter().map(|r| self.distance(&r.targets)).collect();
        let fit = match self.spec.summary {
            Summary::MeanValues => self.distance(&means),
            s => summary_of(&own, s),
        };
        (means, own, fit)
    }

    fn unit_to_point(&self, u: &[f64]) -> Vec<f64> {
        self.spec
            .space()
            .iter()
            .zip(u)
            .map(|(p, x)| p.min + x * (p.max - p.min))
            .collect()
    }

    fn space_filling(&mut self, n: usize) -> Vec<Vec<f64>> {
        let seed = self.rng.wrapping_add(self.waves.len() as u64 * 7919);
        lhs_unit(n, self.dims(), seed)
            .iter()
            .map(|u| self.unit_to_point(u))
            .collect()
    }

    /// The parameter sets to run next, or `None` when the calibration is done. Asking again
    /// before `observe` gives the same batch.
    pub fn next_batch(&mut self) -> Option<Vec<Vec<f64>>> {
        if self.done() {
            return None;
        }
        if let Some(p) = &self.pending {
            return Some(p.clone());
        }
        let mut rng = Rng::new(self.rng);
        let batch = match self.spec.method.clone() {
            // Nothing to search: the one setting there is.
            _ if self.dims() == 0 => vec![Vec::new()],
            Method::AbcSmc { particles, .. } => {
                if self.population.is_empty() {
                    self.space_filling(particles)
                } else {
                    self.abc_proposals(particles, &mut rng)
                }
            }
            Method::Nsga2 { population, .. } => {
                if self.population.is_empty() {
                    self.space_filling(population)
                } else {
                    self.nsga_offspring(population, &mut rng)
                }
            }
            Method::DifferentialEvolution { population, .. } => {
                let batch = if self.population.is_empty() {
                    self.space_filling(population)
                } else {
                    self.de_offspring(population, &mut rng)
                };
                self.de_batch = Some(batch.clone());
                batch
            }
            Method::GpEi { initial, batch, .. } => {
                if self.waves.is_empty() {
                    self.space_filling(initial)
                } else {
                    self.ei_batch(batch, &mut rng)
                }
            }
            Method::SimulatedAnnealing {
                initial_temperature,
                step_size,
                ..
            } => {
                let batch = match self.annealing_current.as_ref() {
                    None => self.space_filling(1),
                    Some(current) => {
                        let space = self.spec.space();
                        vec![
                            current
                                .iter()
                                .zip(space.iter())
                                .map(|(x, p)| {
                                    (x + step_size * (p.max - p.min) * rng.normal())
                                        .clamp(p.min, p.max)
                                })
                                .collect(),
                        ]
                    }
                };
                if self.annealing_temperature.is_none() {
                    self.annealing_temperature = Some(initial_temperature);
                }
                batch
            }
            Method::HybridEvolutionary {
                generations,
                restarts,
                population,
                sigma,
                local_search,
                polish_waves,
            } => {
                if self.hybrid.is_none() {
                    let space = self.spec.space();
                    let free: Vec<usize> = (0..space.len())
                        .filter(|&i| space[i].max > space[i].min)
                        .collect();
                    self.hybrid = Some(Hybrid::new(
                        HybridConfig {
                            generations,
                            restarts,
                            population,
                            sigma,
                            local_search,
                            polish_waves,
                        },
                        space.len(),
                        free,
                        self.spec.seed,
                    ));
                }
                let unit = self.hybrid.as_mut().expect("just made").ask();
                unit.iter().map(|u| self.unit_to_point(u)).collect()
            }
            Method::MorrisFit {
                trajectories,
                levels,
                ..
            } => morris_unit(
                trajectories,
                self.dims(),
                levels,
                self.spec.seed ^ 0x0A_0A15,
            )
            .unwrap_or_default()
            .iter()
            .map(|u| self.unit_to_point(u))
            .collect(),
            Method::Sample { settings } => self.space_filling(settings),
            Method::Profile { center, steps } => profile_points(&self.spec.space(), &center, steps),
        };
        self.rng = rng.0;
        self.pending = Some(batch.clone());
        Some(batch)
    }

    /// Records what the runs of a batch produced: one row of target metric values per point.
    pub fn observe(&mut self, points: &[Vec<f64>], outputs: &[Vec<f64>]) {
        let distances: Vec<f64> = outputs.iter().map(|o| self.distance(o)).collect();
        self.record(points, outputs.to_vec(), distances, Vec::new(), Vec::new());
    }

    /// The replicates to add to a replicated wave, after the rounds so far: for each setting
    /// whose runs' own distances have a 95% confidence interval for their mean still as wide as
    /// `adaptive.half_width`, and that has had fewer than `max_replicates` scheduled, the next
    /// `replicates` of them (fewer at the cap). `scheduled[i]` is how many replicates of
    /// setting `i` have been asked for (a run that failed still counts). A setting with fewer
    /// than two finite distances is left as it is: its interval cannot be told. Empty when the
    /// wave is settled, or has no adaptive replication.
    pub fn next_round(&self, runs: &[Vec<RunObservation>], scheduled: &[usize]) -> Vec<Ask> {
        let Some(r) = &self.spec.replication else {
            return Vec::new();
        };
        let Some(a) = &r.adaptive else {
            return Vec::new();
        };
        runs.iter()
            .zip(scheduled)
            .enumerate()
            .filter_map(|(setting, (runs, &n))| {
                if n >= a.max_replicates {
                    return None;
                }
                let distances: Vec<f64> = runs
                    .iter()
                    .map(|run| self.distance(&run.targets))
                    .filter(|d| d.is_finite())
                    .collect();
                let settled = match crate::replication::half_width(&distances) {
                    Ok(h) => h < a.half_width,
                    Err(_) => true,
                };
                (!settled).then(|| Ask {
                    setting,
                    first: n,
                    count: r.replicates.min(a.max_replicates - n),
                })
            })
            .collect()
    }

    /// Records what each run of a batch produced: the runs of each point in turn.
    pub fn observe_runs(&mut self, points: &[Vec<f64>], runs: Vec<Vec<RunObservation>>) {
        let mut outputs = Vec::with_capacity(points.len());
        let mut distances = Vec::with_capacity(points.len());
        let mut own = Vec::with_capacity(points.len());
        for r in &runs {
            let (means, d, fit) = self.summarize(r);
            outputs.push(means);
            own.push(d);
            distances.push(fit);
        }
        self.record(points, outputs, distances, runs, own);
    }

    fn record(
        &mut self,
        points: &[Vec<f64>],
        outputs: Vec<Vec<f64>>,
        distances: Vec<f64>,
        runs: Vec<Vec<RunObservation>>,
        run_distances: Vec<Vec<f64>>,
    ) {
        self.pending = None;
        let outputs = &outputs;
        let mut wave = Wave {
            points: points.to_vec(),
            outputs: outputs.clone(),
            distances: distances.clone(),
            epsilon: None,
            runs,
            run_distances,
        };
        match self.spec.method.clone() {
            Method::AbcSmc { quantile: q, .. } => {
                // The first wave's tolerance is a quantile of its own distances; later ones are a
                // quantile of the current population's distances, which are all within the
                // previous tolerance, so it shrinks every wave (Drovandi & Pettitt 2011).
                let eps = if self.population.is_empty() {
                    quantile(&distances, q)
                } else {
                    let pop: Vec<f64> = self.population.iter().map(|m| m.distance).collect();
                    quantile(&pop, q)
                };
                wave.epsilon = Some(eps);
                let accepted: Vec<usize> =
                    (0..points.len()).filter(|&i| distances[i] <= eps).collect();
                // Too few accepted runs can't carry the population; keep it for another wave.
                if accepted.len() >= 2 {
                    let new: Vec<Member> = if self.population.is_empty() {
                        accepted
                            .iter()
                            .map(|&i| Member {
                                point: points[i].clone(),
                                weight: 1.0,
                                distance: distances[i],
                                objectives: Vec::new(),
                            })
                            .collect()
                    } else {
                        let sd = self.kernel_sd();
                        accepted
                            .iter()
                            .map(|&i| {
                                // Uniform prior: weight ∝ 1 / Σ_j w_j K(θ_i | θ_j).
                                let denom: f64 = self
                                    .population
                                    .iter()
                                    .map(|m| m.weight * kernel_density(&points[i], &m.point, &sd))
                                    .sum();
                                Member {
                                    point: points[i].clone(),
                                    weight: if denom > 0.0 { 1.0 / denom } else { 0.0 },
                                    distance: distances[i],
                                    objectives: Vec::new(),
                                }
                            })
                            .collect()
                    };
                    let total: f64 = new.iter().map(|m| m.weight).sum();
                    self.population = new
                        .into_iter()
                        .map(|mut m| {
                            m.weight /= total;
                            m
                        })
                        .collect();
                }
            }
            Method::Nsga2 { population, .. } => {
                let mut pool = std::mem::take(&mut self.population);
                pool.extend(
                    points
                        .iter()
                        .zip(outputs)
                        .zip(&distances)
                        .map(|((p, o), d)| Member {
                            point: p.clone(),
                            weight: 1.0,
                            distance: *d,
                            objectives: self.objectives(o),
                        }),
                );
                self.population = nsga_select(pool, population);
            }
            Method::DifferentialEvolution { .. } => {
                if self.population.is_empty() {
                    // The first batch is the starting population; fewer than four members
                    // cannot form a mutant, so such a batch is not kept.
                    if points.len() >= 4 {
                        self.population = points
                            .iter()
                            .zip(&distances)
                            .map(|(point, distance)| Member {
                                point: point.clone(),
                                weight: 1.0,
                                distance: *distance,
                                objectives: Vec::new(),
                            })
                            .collect();
                    }
                } else {
                    // Selection: trial i competes with member i of the batch it came from. A
                    // result is matched to its trial by the point itself, so a batch returned
                    // in another order, or cut short, never shrinks or mis-pairs the population.
                    let batch = self.de_batch.take().unwrap_or_default();
                    let mut taken = vec![false; batch.len()];
                    for (point, &distance) in points.iter().zip(&distances) {
                        let Some(index) =
                            (0..batch.len()).find(|&i| !taken[i] && &batch[i] == point)
                        else {
                            continue;
                        };
                        taken[index] = true;
                        let parent = index % self.population.len();
                        let current = self.population[parent].distance;
                        // A finite trial replaces a parent whose distance is NaN; NaN never
                        // replaces anything.
                        if distance <= current || (current.is_nan() && !distance.is_nan()) {
                            self.population[parent] = Member {
                                point: point.clone(),
                                weight: 1.0,
                                distance,
                                objectives: Vec::new(),
                            };
                        }
                    }
                }
            }
            Method::GpEi { .. } | Method::Sample { .. } | Method::Profile { .. } => {}
            Method::SimulatedAnnealing { cooling_rate, .. } => {
                // `next_batch` stored the generator state after the proposal draws, so the
                // acceptance draw below continues that stream rather than repeating it.
                let point = points.first().filter(|p| !p.is_empty()).cloned();
                let mut rng = Rng::new(self.rng);
                // A distance that cannot be computed counts as infinitely bad, so a first
                // observation of NaN cannot freeze the chain at its start.
                let distance = distances
                    .first()
                    .copied()
                    .filter(|d| !d.is_nan())
                    .unwrap_or(f64::INFINITY);
                let accept = match self.annealing_distance {
                    None => true,
                    Some(previous) if distance <= previous => true,
                    Some(previous) if previous.is_finite() && distance.is_finite() => {
                        rng.next_f64()
                            < ((previous - distance) / self.annealing_temperature.unwrap_or(1.0))
                                .exp()
                    }
                    _ => false,
                };
                if let Some(point) = point.filter(|_| accept) {
                    self.annealing_current = Some(point);
                    self.annealing_distance = Some(distance);
                }
                if let Some(temperature) = self.annealing_temperature.as_mut() {
                    *temperature *= cooling_rate;
                }
                self.rng = rng.0;
            }
            Method::HybridEvolutionary { .. } => {
                if let Some(h) = self.hybrid.as_mut() {
                    h.tell(&distances);
                }
            }
            Method::MorrisFit {
                trajectories,
                levels,
                keep,
                then,
            } => self.screen(points, &distances, trajectories, levels, keep, *then),
        }
        self.waves.push(wave);
    }

    // ---- Morris screening ---------------------------------------------------------------------

    /// Reads the screening wave: the elementary effects of each parameter on the distance, the
    /// parameters that matter, and the switch to the method that fits them. A parameter left
    /// out is held at its value in the best screening run (its range collapses to that
    /// value, so every point still has every parameter); the shares of a mix are always kept.
    fn screen(
        &mut self,
        points: &[Vec<f64>],
        distances: &[f64],
        trajectories: usize,
        levels: usize,
        keep: f64,
        then: Method,
    ) {
        let space = self.spec.space();
        let d = space.len();
        // Two trajectories can share a point; a wave's runs are matched to the first of the
        // identical settings, so the later one has none. It takes the first one's distance.
        let shared: Vec<f64> = (0..points.len())
            .map(|i| match points[..i].iter().position(|q| *q == points[i]) {
                Some(j) if !distances[i].is_finite() => distances[j],
                _ => distances[i],
            })
            .collect();
        let distances = &shared[..];
        let mut effects: Vec<Vec<f64>> = vec![Vec::new(); d];
        for (rows, values) in points.chunks(d + 1).zip(distances.chunks(d + 1)) {
            if rows.len() != d + 1 {
                continue;
            }
            for k in 0..d {
                let (a, b) = (&rows[k], &rows[k + 1]);
                // Consecutive rows differ in exactly one coordinate: the one that moved.
                let Some(i) = (0..d).find(|&i| a[i] != b[i]) else {
                    continue;
                };
                let step = (b[i] - a[i]) / (space[i].max - space[i].min);
                if values[k].is_finite() && values[k + 1].is_finite() && step != 0.0 {
                    effects[i].push((values[k + 1] - values[k]) / step);
                }
            }
        }
        let stat = |e: &[f64]| -> (f64, f64, f64) {
            if e.is_empty() {
                return (0.0, 0.0, 0.0);
            }
            let n = e.len() as f64;
            let mu = e.iter().sum::<f64>() / n;
            let mu_star = e.iter().map(|v| v.abs()).sum::<f64>() / n;
            let sd = if e.len() > 1 {
                (e.iter().map(|v| (v - mu) * (v - mu)).sum::<f64>() / (n - 1.0)).sqrt()
            } else {
                0.0
            };
            (mu, mu_star, sd)
        };
        let stats: Vec<(f64, f64, f64)> = effects.iter().map(|e| stat(e)).collect();
        let largest = stats.iter().map(|s| s.1).fold(0.0, f64::max);
        let n_parameters = self.spec.parameters.len();
        // The best finite screening run.
        let best = points
            .iter()
            .zip(distances)
            .filter(|(_, d)| d.is_finite())
            .min_by(|a, b| a.1.total_cmp(b.1))
            .map(|(p, _)| p.clone());
        let kept: Vec<bool> = (0..d)
            .map(|i| i >= n_parameters || largest == 0.0 || stats[i].1 >= keep * largest)
            .collect();
        let original = self.spec.parameters.clone();
        let mut fixed = vec![None; d];
        if let Some(best) = &best {
            for i in 0..n_parameters {
                if !kept[i] {
                    fixed[i] = Some(best[i]);
                    self.spec.parameters[i].min = best[i];
                    self.spec.parameters[i].max = best[i];
                }
            }
        }
        let mut names: Vec<String> = original.iter().map(|p| p.name.clone()).collect();
        names.extend(self.spec.variables().into_iter().skip(n_parameters));
        self.screening = Some(Screening {
            names,
            mu: stats.iter().map(|s| s.0).collect(),
            mu_star: stats.iter().map(|s| s.1).collect(),
            sigma: stats.iter().map(|s| s.2).collect(),
            kept: if best.is_some() { kept } else { vec![true; d] },
            fixed,
            original,
            trajectories,
            levels,
            keep,
            then: then.as_str().to_owned(),
        });
        self.spec.method = then;
    }

    // ---- ABC-SMC ------------------------------------------------------------------------------

    /// The perturbation kernel's standard deviation per parameter: √2 times the population's
    /// weighted standard deviation (Beaumont et al. 2009), at least 0.1% of the range.
    fn kernel_sd(&self) -> Vec<f64> {
        let w: Vec<f64> = self.population.iter().map(|m| m.weight).collect();
        let space = self.spec.space();
        (0..self.dims())
            .map(|j| {
                let v: Vec<f64> = self.population.iter().map(|m| m.point[j]).collect();
                let (_, sd, _, _) = weighted_stats(&v, &w);
                let range = space[j].max - space[j].min;
                (2f64.sqrt() * sd).max(1e-3 * range)
            })
            .collect()
    }

    fn abc_proposals(&self, n: usize, rng: &mut Rng) -> Vec<Vec<f64>> {
        let sd = self.kernel_sd();
        let cumulative: Vec<f64> = self
            .population
            .iter()
            .scan(0.0, |acc, m| {
                *acc += m.weight;
                Some(*acc)
            })
            .collect();
        (0..n)
            .map(|_| {
                let u = rng.next_f64() * cumulative.last().copied().unwrap_or(1.0);
                let j = cumulative.iter().position(|c| *c >= u).unwrap_or(0);
                let base = &self.population[j].point;
                // Propose until the point is inside the prior's box (at most 100 tries).
                for _ in 0..100 {
                    let p: Vec<f64> = base
                        .iter()
                        .zip(&sd)
                        .map(|(b, s)| b + s * rng.normal())
                        .collect();
                    if p.iter()
                        .zip(&self.spec.space())
                        .all(|(x, r)| *x >= r.min && *x <= r.max)
                    {
                        return p;
                    }
                }
                base.clone()
            })
            .collect()
    }

    // ---- NSGA-II ------------------------------------------------------------------------------

    fn nsga_offspring(&self, n: usize, rng: &mut Rng) -> Vec<Vec<f64>> {
        let ranked = nsga_ranks(&self.population);
        let pick = |rng: &mut Rng| -> usize {
            let a = rng.usize_below(self.population.len());
            let b = rng.usize_below(self.population.len());
            // Lower front wins; then the larger crowding distance.
            if (ranked[a].0, -ranked[a].1) <= (ranked[b].0, -ranked[b].1) {
                a
            } else {
                b
            }
        };
        let d = self.dims();
        let mut out = Vec::with_capacity(n);
        while out.len() < n {
            let p1 = self.population[pick(rng)].point.clone();
            let p2 = self.population[pick(rng)].point.clone();
            let (mut c1, mut c2) = (p1.clone(), p2.clone());
            // Simulated binary crossover (η = 15) with probability 0.9.
            if rng.next_f64() < 0.9 {
                for j in 0..d {
                    if rng.next_f64() < 0.5 {
                        continue;
                    }
                    let u = rng.next_f64();
                    let beta = if u <= 0.5 {
                        (2.0 * u).powf(1.0 / 16.0)
                    } else {
                        (1.0 / (2.0 * (1.0 - u))).powf(1.0 / 16.0)
                    };
                    c1[j] = 0.5 * ((1.0 + beta) * p1[j] + (1.0 - beta) * p2[j]);
                    c2[j] = 0.5 * ((1.0 - beta) * p1[j] + (1.0 + beta) * p2[j]);
                }
            }
            for c in [&mut c1, &mut c2] {
                // Polynomial mutation (η = 20) with probability 1 / d per parameter.
                for (j, r) in self.spec.space().iter().enumerate() {
                    if rng.next_f64() < 1.0 / d as f64 {
                        let u = rng.next_f64();
                        let delta = if u < 0.5 {
                            (2.0 * u).powf(1.0 / 21.0) - 1.0
                        } else {
                            1.0 - (2.0 * (1.0 - u)).powf(1.0 / 21.0)
                        };
                        c[j] += delta * (r.max - r.min);
                    }
                    c[j] = c[j].clamp(r.min, r.max);
                }
            }
            out.push(c1);
            if out.len() < n {
                out.push(c2);
            }
        }
        out
    }

    // ---- DE/rand/1/bin ------------------------------------------------------------------------

    fn de_offspring(&self, n: usize, rng: &mut Rng) -> Vec<Vec<f64>> {
        let Method::DifferentialEvolution { f, cr, .. } = &self.spec.method else {
            unreachable!("DE offspring requested for another method");
        };
        let space = self.spec.space();
        let mut out = Vec::with_capacity(n);
        for i in 0..n {
            let target_index = i % self.population.len();
            let target = &self.population[target_index].point;
            let mut r1 = rng.usize_below(self.population.len());
            while r1 == target_index {
                r1 = rng.usize_below(self.population.len());
            }
            let mut r2 = rng.usize_below(self.population.len());
            while r2 == target_index || r2 == r1 {
                r2 = rng.usize_below(self.population.len());
            }
            let mut r3 = rng.usize_below(self.population.len());
            while r3 == target_index || r3 == r1 || r3 == r2 {
                r3 = rng.usize_below(self.population.len());
            }
            let forced = rng.usize_below(self.dims());
            let trial = (0..self.dims())
                .map(|j| {
                    let mutant = self.population[r1].point[j]
                        + f * (self.population[r2].point[j] - self.population[r3].point[j]);
                    let value = if j == forced || rng.next_f64() < *cr {
                        mutant
                    } else {
                        target[j]
                    };
                    value.clamp(space[j].min, space[j].max)
                })
                .collect();
            out.push(trial);
        }
        out
    }

    // ---- GP expected improvement ---------------------------------------------------------------

    fn ei_batch(&self, batch: usize, rng: &mut Rng) -> Vec<Vec<f64>> {
        let names: Vec<String> = self
            .spec
            .parameters
            .iter()
            .map(|p| p.name.clone())
            .collect();
        let (mut x, mut y) = (Vec::new(), Vec::new());
        for w in &self.waves {
            for (p, d) in w.points.iter().zip(&w.distances) {
                if d.is_finite() {
                    x.push(p.clone());
                    y.push((d + 1e-9).ln());
                }
            }
        }
        let Ok(gp) = Gp::fit(Kernel::Matern52, &x, &y, &names) else {
            return self.clone_space_filling(batch, rng);
        };
        let best = y.iter().copied().fold(f64::INFINITY, f64::min);
        let best_point = x[y.iter().position(|v| *v == best).unwrap_or(0)].clone();
        let d = self.dims();
        // Candidates: uniform over the box, and near the best point so far.
        let mut candidates: Vec<Vec<f64>> = (0..2000)
            .map(|_| self.unit_to_point(&(0..d).map(|_| rng.next_f64()).collect::<Vec<_>>()))
            .collect();
        for _ in 0..500 {
            candidates.push(
                best_point
                    .iter()
                    .zip(&self.spec.space())
                    .map(|(b, r)| (b + 0.05 * (r.max - r.min) * rng.normal()).clamp(r.min, r.max))
                    .collect(),
            );
        }
        let ei: Vec<f64> = candidates
            .iter()
            .map(|c| {
                let p = gp.predict(c);
                if p.sd <= 1e-12 {
                    return (best - p.mean).max(0.0);
                }
                let z = (best - p.mean) / p.sd;
                (best - p.mean) * normal_cdf(z) + p.sd * normal_pdf(z)
            })
            .collect();
        let lengths = gp.summary(&y).length_scales;
        let mut chosen: Vec<Vec<f64>> = Vec::new();
        let mut score = ei.clone();
        for _ in 0..batch {
            let Some((i, _)) = score.iter().enumerate().max_by(|a, b| a.1.total_cmp(b.1)) else {
                break;
            };
            let c = candidates[i].clone();
            // Local penalization: candidates near a chosen point lose most of their value.
            for (k, s) in score.iter_mut().enumerate() {
                let r2: f64 = candidates[k]
                    .iter()
                    .zip(&c)
                    .zip(&lengths)
                    .map(|((a, b), l)| ((a - b) / (0.5 * l).max(1e-12)).powi(2))
                    .sum();
                *s *= 1.0 - (-0.5 * r2).exp();
            }
            chosen.push(c);
        }
        chosen
    }

    fn clone_space_filling(&self, n: usize, rng: &mut Rng) -> Vec<Vec<f64>> {
        let seed = rng.next_u64();
        lhs_unit(n, self.dims(), seed)
            .iter()
            .map(|u| self.unit_to_point(u))
            .collect()
    }

    // ---- results ------------------------------------------------------------------------------

    pub fn result(&self) -> CalibrationResult {
        let all: Vec<(&Vec<f64>, f64)> = self
            .waves
            .iter()
            .flat_map(|w| w.points.iter().zip(w.distances.iter().copied()))
            .collect();
        let best_at = all
            .iter()
            .enumerate()
            .filter(|(_, (_, d))| d.is_finite())
            .min_by(|a, b| a.1.1.total_cmp(&b.1.1))
            .map(|(i, _)| i);
        let (best, best_distance) = best_at
            .map(|i| (all[i].0.clone(), all[i].1))
            .unwrap_or((Vec::new(), f64::INFINITY));
        // The members the estimates come from: the ABC population, the NSGA-II front, or the
        // best 10% of the runs for expected improvement and a shared sample.
        let (members, weights): (Vec<Vec<f64>>, Vec<f64>) = match self.spec.method {
            Method::AbcSmc { .. } => self
                .population
                .iter()
                .map(|m| (m.point.clone(), m.weight))
                .unzip(),
            Method::Nsga2 { .. } => {
                let ranks = nsga_ranks(&self.population);
                self.population
                    .iter()
                    .zip(&ranks)
                    .filter(|(_, r)| r.0 == 0)
                    .map(|(m, _)| (m.point.clone(), 1.0))
                    .unzip()
            }
            Method::DifferentialEvolution { .. } => self
                .population
                .iter()
                .map(|m| (m.point.clone(), 1.0))
                .unzip(),
            Method::GpEi { .. }
            | Method::Sample { .. }
            | Method::SimulatedAnnealing { .. }
            | Method::HybridEvolutionary { .. }
            | Method::MorrisFit { .. } => {
                let cut = quantile(&all.iter().map(|a| a.1).collect::<Vec<_>>(), 0.1);
                all.iter()
                    .filter(|a| a.1 <= cut)
                    .map(|a| (a.0.clone(), 1.0))
                    .unzip()
            }
            Method::Profile { .. } => (Vec::new(), Vec::new()),
        };
        let estimates = self.estimates(&members, &weights);
        let ess = matches!(self.spec.method, Method::AbcSmc { .. }).then(|| {
            let s: f64 = weights.iter().map(|w| w * w).sum();
            if s > 0.0 {
                weights.iter().sum::<f64>().powi(2) / s
            } else {
                0.0
            }
        });
        let pareto = if matches!(self.spec.method, Method::Nsga2 { .. }) {
            let ranks = nsga_ranks(&self.population);
            self.population
                .iter()
                .zip(&ranks)
                .filter(|(_, r)| r.0 == 0)
                .map(|(m, _)| m.clone())
                .collect()
        } else {
            Vec::new()
        };

        // The best setting's runs, outputs and fit under each condition.
        let place = best_at.map(|i| self.place(i));
        let runs_of = |(w, p): (usize, usize)| -> &[RunObservation] {
            self.waves[w].runs.get(p).map_or(&[], |r| r.as_slice())
        };
        let best_runs: Vec<f64> = place
            .and_then(|(w, p)| self.waves[w].run_distances.get(p).cloned())
            .unwrap_or_default();
        let tolerance = tolerance_of(best_distance, &best_runs);
        let best_outputs = place.map(|(w, p)| self.waves[w].outputs[p].clone());
        let conditions = place.map_or(Vec::new(), |at| self.condition_fits(runs_of(at)));
        let condition_best = self.condition_best();
        let patterns = place.map_or(Vec::new(), |at| self.pattern_checks(runs_of(at)));
        let holdout_distance = best_outputs
            .as_ref()
            .filter(|_| self.spec.targets.iter().any(|t| t.holdout))
            .map(|o| self.distance_of(o, true));
        let observations = self.spec.targets.iter().filter(|t| !t.holdout).count();
        let k = self.dims();
        let (aic, bic) = match &best_outputs {
            Some(o) if observations > k + 1 => {
                let sse: f64 = self.objectives(o).iter().map(|e| e * e).sum();
                if sse.is_finite() && sse > 0.0 {
                    let n = observations as f64;
                    let base = n * (sse / n).ln();
                    (Some(base + 2.0 * k as f64), Some(base + k as f64 * n.ln()))
                } else {
                    (None, None)
                }
            }
            _ => (None, None),
        };
        let clusters = if matches!(self.spec.method, Method::Profile { .. }) {
            Vec::new()
        } else {
            self.clusters(best_distance + tolerance)
        };
        let comparison = if matches!(self.spec.method, Method::Sample { .. }) {
            self.comparison(best_distance + tolerance)
        } else {
            Vec::new()
        };
        let profiles = match &self.spec.method {
            Method::Profile { steps, .. } => self.profiles(*steps, tolerance),
            _ => Vec::new(),
        };
        CalibrationResult {
            method: self.spec.method.as_str().into(),
            runs: all.len(),
            waves: self.waves.len(),
            done: self.done(),
            best_distance,
            screening: self.screening.clone(),
            hybrid: self.hybrid.as_ref().map(|h| HybridReport {
                phase: h.phase_name().into(),
                restarts: h.restarts_used(),
                stops: h.stops.clone(),
            }),
            estimates,
            effective_sample_size: ess,
            pareto,
            fit: self.spec.fit,
            summary: self.spec.summary,
            tolerance,
            best_runs,
            conditions,
            condition_best,
            patterns,
            holdout_distance,
            observations,
            aic,
            bic,
            clusters,
            comparison,
            bootstrap: self.bootstrap(),
            profiles,
            acceptance: place.map_or(Vec::new(), |at| self.acceptance(runs_of(at))),
            series_fits: place.map_or(Vec::new(), |at| self.series_fits(runs_of(at))),
            holdout_seed_distance: place.and_then(|at| {
                let held: Vec<RunObservation> =
                    runs_of(at).iter().filter(|r| r.holdout).cloned().collect();
                (!held.is_empty()).then(|| self.summarize_all(&held).2)
            }),
            variables: self.spec.reported(),
            best_values: if best.is_empty() && best_distance.is_infinite() {
                Vec::new()
            } else {
                self.spec.reported_values(&best)
            },
            best,
        }
    }

    /// Weighted mean, sd and 95% interval of each reported variable (the parameters and the
    /// mixes' weights) over `members`.
    fn estimates(&self, members: &[Vec<f64>], weights: &[f64]) -> Vec<ParameterEstimate> {
        if members.is_empty() {
            return Vec::new();
        }
        let values: Vec<Vec<f64>> = members
            .iter()
            .map(|m| self.spec.reported_values(m))
            .collect();
        self.spec
            .reported()
            .into_iter()
            .enumerate()
            .map(|(j, name)| {
                let v: Vec<f64> = values.iter().map(|m| m[j]).collect();
                let (mean, sd, low, high) = weighted_stats(&v, weights);
                ParameterEstimate {
                    name,
                    mean,
                    sd,
                    low,
                    high,
                }
            })
            .collect()
    }

    /// The wave and the place in it of the `i`th point over all waves.
    fn place(&self, mut i: usize) -> (usize, usize) {
        for (w, wave) in self.waves.iter().enumerate() {
            if i < wave.points.len() {
                return (w, i);
            }
            i -= wave.points.len();
        }
        (0, 0)
    }

    /// The conditions the runs ran under, in the order they first appear.
    fn condition_names(&self) -> Vec<String> {
        let mut out: Vec<String> = Vec::new();
        for r in self.waves.iter().flat_map(|w| w.runs.iter().flatten()) {
            if !out.contains(&r.condition) {
                out.push(r.condition.clone());
            }
        }
        out
    }

    /// A setting's fit under each condition, when its runs ran under more than one.
    fn condition_fits(&self, runs: &[RunObservation]) -> Vec<ConditionFit> {
        let names = self.condition_names();
        if names.len() < 2 {
            return Vec::new();
        }
        names
            .into_iter()
            .filter_map(|c| {
                let mine: Vec<RunObservation> =
                    runs.iter().filter(|r| r.condition == c).cloned().collect();
                (!mine.is_empty()).then(|| ConditionFit {
                    distance: self.summarize(&mine).2,
                    runs: mine.len(),
                    condition: c,
                    point: Vec::new(),
                    near_best: false,
                })
            })
            .collect()
    }

    /// Each condition's own best setting over every wave, and which fit about as well as the
    /// best condition's.
    fn condition_best(&self) -> Vec<ConditionFit> {
        let names = self.condition_names();
        if names.len() < 2 {
            return Vec::new();
        }
        let mut out: Vec<(ConditionFit, Vec<f64>)> = names
            .iter()
            .filter_map(|c| {
                let mut best: Option<(ConditionFit, Vec<f64>)> = None;
                for w in &self.waves {
                    for (p, runs) in w.points.iter().zip(&w.runs) {
                        let mine: Vec<RunObservation> =
                            runs.iter().filter(|r| &r.condition == c).cloned().collect();
                        if mine.is_empty() {
                            continue;
                        }
                        let (_, own, d) = self.summarize(&mine);
                        if d.is_finite() && best.as_ref().is_none_or(|b| d < b.0.distance) {
                            best = Some((
                                ConditionFit {
                                    condition: c.clone(),
                                    distance: d,
                                    runs: mine.len(),
                                    point: p.clone(),
                                    near_best: false,
                                },
                                own,
                            ));
                        }
                    }
                }
                best
            })
            .collect();
        if let Some((top, own)) = out
            .iter()
            .min_by(|a, b| a.0.distance.total_cmp(&b.0.distance))
            .cloned()
        {
            let limit = top.distance + tolerance_of(top.distance, &own);
            for (c, _) in &mut out {
                c.near_best = c.distance <= limit;
            }
        }
        out.sort_by(|a, b| a.0.distance.total_cmp(&b.0.distance));
        out.into_iter().map(|(c, _)| c).collect()
    }

    fn pattern_checks(&self, runs: &[RunObservation]) -> Vec<PatternCheck> {
        if runs.is_empty() {
            return Vec::new();
        }
        let names = self.condition_names();
        self.spec
            .patterns
            .iter()
            .enumerate()
            .map(|(k, p)| PatternCheck {
                label: p.label(),
                conditions: names
                    .iter()
                    .filter_map(|c| {
                        let mine: Vec<&RunObservation> =
                            runs.iter().filter(|r| &r.condition == c).collect();
                        let passed = mine
                            .iter()
                            .filter(|r| r.patterns.get(k).is_some_and(|v| p.passes(*v)))
                            .count();
                        (!mine.is_empty()).then(|| (c.clone(), passed, mine.len()))
                    })
                    .collect(),
            })
            .collect()
    }

    /// Whether every run of a setting passes every pattern (pattern-oriented acceptance).
    fn passes_patterns(&self, runs: &[RunObservation]) -> bool {
        !runs.is_empty()
            && runs.iter().all(|r| {
                self.spec
                    .patterns
                    .iter()
                    .enumerate()
                    .all(|(k, p)| r.patterns.get(k).is_some_and(|v| p.passes(*v)))
            })
            && self.acceptance(runs).iter().all(|c| c.passed)
    }

    /// A condition's mean series of recorded series `k` at its points, the steps, the recorded
    /// values, and the share of its runs that went extinct.
    fn condition_series(
        &self,
        runs: &[&RunObservation],
        k: usize,
        condition: &str,
    ) -> (Vec<u64>, Vec<f64>, Vec<f64>, f64) {
        let s = &self.spec.series[k];
        let points = s.points_for(condition);
        let steps: Vec<u64> = points.iter().map(|p| p.step).collect();
        let recorded: Vec<f64> = points.iter().map(|p| p.value).collect();
        let model: Vec<f64> = (0..points.len())
            .map(|i| {
                let v: Vec<f64> = runs
                    .iter()
                    .filter_map(|r| r.series.get(k).and_then(|x| x.get(i)).copied())
                    .filter(|x| x.is_finite())
                    .collect();
                if v.is_empty() {
                    f64::NAN
                } else {
                    v.iter().sum::<f64>() / v.len() as f64
                }
            })
            .collect();
        let extinct = if runs.is_empty() {
            f64::NAN
        } else {
            runs.iter()
                .filter(|r| r.extinct.get(k).copied().unwrap_or(false))
                .count() as f64
                / runs.len() as f64
        };
        (steps, recorded, model, extinct)
    }

    /// A rule's value on the given runs, over the fitted steps (`held_out` false) or the
    /// held-out ones.
    fn rule_value(
        &self,
        rule: &AcceptRule,
        runs: &[&RunObservation],
        condition: &str,
        held_out: bool,
    ) -> Option<f64> {
        let s = self.spec.series.get(rule.series)?;
        let (steps, recorded, model, extinct) = self.condition_series(runs, rule.series, condition);
        let keep = |st: u64| s.holdout_from.is_none_or(|h| (st >= h) == held_out);
        if held_out && s.holdout_from.is_none() {
            return None;
        }
        let (mut st, mut r, mut m) = (Vec::new(), Vec::new(), Vec::new());
        for i in 0..steps.len() {
            if keep(steps[i]) {
                st.push(steps[i]);
                r.push(recorded[i]);
                m.push(model[i]);
            }
        }
        Some(measure(rule.measure, &st, &m, &r, extinct))
    }

    /// The acceptance rule on a setting's runs, per condition: on the fitted runs and steps,
    /// and reported on the held-out steps and seeds.
    fn acceptance(&self, runs: &[RunObservation]) -> Vec<AcceptanceCheck> {
        if self.spec.rules.is_empty() || runs.is_empty() {
            return Vec::new();
        }
        let mut conditions: Vec<&str> = Vec::new();
        for r in runs {
            if !conditions.contains(&r.condition.as_str()) {
                conditions.push(&r.condition);
            }
        }
        conditions
            .into_iter()
            .map(|c| {
                let fitted: Vec<&RunObservation> = runs
                    .iter()
                    .filter(|r| r.condition == c && !r.holdout)
                    .collect();
                let held: Vec<&RunObservation> = runs
                    .iter()
                    .filter(|r| r.condition == c && r.holdout)
                    .collect();
                let rules: Vec<RuleCheck> = self
                    .spec
                    .rules
                    .iter()
                    .map(|rule| {
                        let value = self.rule_value(rule, &fitted, c, false).unwrap_or(f64::NAN);
                        let steps = self.rule_value(rule, &fitted, c, true);
                        let seeds = (!held.is_empty())
                            .then(|| self.rule_value(rule, &held, c, false))
                            .flatten();
                        RuleCheck {
                            label: rule.label(&self.spec),
                            value,
                            passed: rule.passes(value),
                            holdout_steps: steps,
                            holdout_steps_passed: steps.map(|v| rule.passes(v)),
                            holdout_seeds: seeds,
                            holdout_seeds_passed: seeds.map(|v| rule.passes(v)),
                        }
                    })
                    .collect();
                AcceptanceCheck {
                    condition: c.to_owned(),
                    passed: rules.iter().all(|r| r.passed),
                    rules,
                }
            })
            .collect()
    }

    /// The best setting's mean series against each recorded one, per condition.
    fn series_fits(&self, runs: &[RunObservation]) -> Vec<SeriesFit> {
        let mut conditions: Vec<&str> = Vec::new();
        for r in runs {
            if !conditions.contains(&r.condition.as_str()) {
                conditions.push(&r.condition);
            }
        }
        let mut out = Vec::new();
        for (k, s) in self.spec.series.iter().enumerate() {
            for c in &conditions {
                let fitted: Vec<&RunObservation> = runs
                    .iter()
                    .filter(|r| r.condition == *c && !r.holdout)
                    .collect();
                let (steps, recorded, model, _) = self.condition_series(&fitted, k, c);
                if !steps.is_empty() {
                    out.push(SeriesFit {
                        condition: c.to_string(),
                        metric: s.metric.clone(),
                        steps,
                        recorded,
                        model,
                        holdout_from: s.holdout_from,
                    });
                }
            }
        }
        out
    }

    /// The settings within `limit`, grouped by single linkage in the unit cube: two settings
    /// are in one group when a chain of settings less than a fifth of the ranges apart joins
    /// them, or more where the settings run are sparse (one and a half times their typical
    /// spacing), so a thin sample doesn't split one region into lone settings.
    fn clusters(&self, limit: f64) -> Vec<Cluster> {
        let mut good: Vec<(Vec<f64>, f64)> = self
            .waves
            .iter()
            .flat_map(|w| w.points.iter().zip(&w.distances))
            .filter(|(_, d)| d.is_finite() && **d <= limit)
            .map(|(p, d)| (p.clone(), *d))
            .collect();
        if good.is_empty() {
            return Vec::new();
        }
        // The best 1,000 are enough to see the groups.
        good.sort_by(|a, b| a.1.total_cmp(&b.1));
        good.truncate(1000);
        let unit: Vec<Vec<f64>> = good
            .iter()
            .map(|(p, _)| {
                p.iter()
                    .zip(&self.spec.space())
                    .map(|(x, r)| (x - r.min) / (r.max - r.min))
                    .collect()
            })
            .collect();
        let d = self.dims() as f64;
        let n: usize = self.waves.iter().map(|w| w.points.len()).sum();
        let link = (1.5 * (n.max(1) as f64).powf(-1.0 / d)).max(0.2);
        let near = |a: &[f64], b: &[f64]| {
            let s: f64 = a.iter().zip(b).map(|(x, y)| (x - y).powi(2)).sum();
            (s / d).sqrt() < link
        };
        let mut group = vec![usize::MAX; good.len()];
        let mut groups = 0;
        for start in 0..good.len() {
            if group[start] != usize::MAX {
                continue;
            }
            group[start] = groups;
            let mut stack = vec![start];
            while let Some(i) = stack.pop() {
                for j in 0..good.len() {
                    if group[j] == usize::MAX && near(&unit[i], &unit[j]) {
                        group[j] = groups;
                        stack.push(j);
                    }
                }
            }
            groups += 1;
        }
        // Groups come out in the order of their best setting, as `good` is sorted.
        (0..groups)
            .map(|g| {
                let members: Vec<&(Vec<f64>, f64)> = good
                    .iter()
                    .zip(&group)
                    .filter(|(_, k)| **k == g)
                    .map(|(m, _)| m)
                    .collect();
                let values: Vec<Vec<f64>> = members
                    .iter()
                    .map(|m| self.spec.reported_values(&m.0))
                    .collect();
                let reported = self.spec.reported().len();
                let col = |j: usize| values.iter().map(move |m| m[j]);
                Cluster {
                    settings: members.len(),
                    best: self.spec.reported_values(&members[0].0),
                    best_distance: members[0].1,
                    low: (0..reported)
                        .map(|j| col(j).fold(f64::INFINITY, f64::min))
                        .collect(),
                    high: (0..reported)
                        .map(|j| col(j).fold(f64::NEG_INFINITY, f64::max))
                        .collect(),
                }
            })
            .collect()
    }

    /// A shared sample read by each method that can share it.
    fn comparison(&self, limit: f64) -> Vec<MethodEstimate> {
        let mut out = Vec::new();
        let settings: Vec<(&Vec<f64>, f64, &[RunObservation])> = self
            .waves
            .iter()
            .flat_map(|w| {
                w.points.iter().enumerate().map(move |(i, p)| {
                    (
                        p,
                        w.distances[i],
                        w.runs.get(i).map_or(&[][..], |r| r.as_slice()),
                    )
                })
            })
            .collect();
        let take = |method: &str, chosen: Vec<Vec<f64>>| MethodEstimate {
            method: method.into(),
            settings: chosen.len(),
            estimates: self.estimates(&chosen, &vec![1.0; chosen.len()]),
        };
        // Calibration as Janssen's genetic algorithm reports it: the best, with the settings
        // that fit about as well.
        out.push(take(
            "tolerance",
            settings
                .iter()
                .filter(|s| s.1 <= limit)
                .map(|s| s.0.clone())
                .collect(),
        ));
        // Rejection ABC: the best tenth.
        let cut = quantile(&settings.iter().map(|s| s.1).collect::<Vec<_>>(), 0.1);
        out.push(take(
            "rejection",
            settings
                .iter()
                .filter(|s| s.1 <= cut)
                .map(|s| s.0.clone())
                .collect(),
        ));
        // Pattern-oriented modeling: the settings whose every run passes every pattern.
        if !self.spec.patterns.is_empty() || !self.spec.rules.is_empty() {
            out.push(take(
                "patterns",
                settings
                    .iter()
                    .filter(|s| self.passes_patterns(s.2))
                    .map(|s| s.0.clone())
                    .collect(),
            ));
        }
        // A surrogate of the log distance over the sample: the tenth of the box it predicts
        // fits best.
        let names: Vec<String> = self
            .spec
            .parameters
            .iter()
            .map(|p| p.name.clone())
            .collect();
        // A Gaussian process costs the cube of its points: past 150, the best 75 and 75 spread
        // over the rest keep the landscape.
        let mut finite: Vec<&(&Vec<f64>, f64, &[RunObservation])> =
            settings.iter().filter(|s| s.1.is_finite()).collect();
        finite.sort_by(|a, b| a.1.total_cmp(&b.1));
        if finite.len() > 150 {
            let rest = finite.split_off(75);
            let step = rest.len() as f64 / 75.0;
            finite.extend((0..75).map(|k| rest[(k as f64 * step) as usize]));
        }
        let (x, y): (Vec<Vec<f64>>, Vec<f64>) = finite
            .iter()
            .map(|s| (s.0.clone(), (s.1 + 1e-9).ln()))
            .unzip();
        if let Ok(gp) = Gp::fit(Kernel::Matern52, &x, &y, &names) {
            let candidates: Vec<Vec<f64>> = lhs_unit(2000, self.dims(), self.spec.seed ^ 0x5eed)
                .iter()
                .map(|u| self.unit_to_point(u))
                .collect();
            let predicted: Vec<f64> = candidates.iter().map(|c| gp.predict(c).mean).collect();
            let cut = quantile(&predicted, 0.1);
            out.push(take(
                "surrogate",
                candidates
                    .into_iter()
                    .zip(&predicted)
                    .filter(|(_, p)| **p <= cut)
                    .map(|(c, _)| c)
                    .collect(),
            ));
        }
        out
    }

    /// Where the best setting falls when each setting's runs are resampled with replacement,
    /// over 100 resamples of the 50 best settings that have two runs or more.
    fn bootstrap(&self) -> Vec<ParameterEstimate> {
        let mut settings: Vec<(&Vec<f64>, &Vec<RunObservation>, f64)> = self
            .waves
            .iter()
            .flat_map(|w| {
                w.points
                    .iter()
                    .zip(&w.runs)
                    .zip(&w.distances)
                    .map(|((p, r), d)| (p, r, *d))
            })
            .filter(|s| s.1.len() >= 2 && s.2.is_finite())
            .collect();
        if settings.len() < 2 {
            return Vec::new();
        }
        settings.sort_by(|a, b| a.2.total_cmp(&b.2));
        settings.truncate(50);
        let mut rng = Rng::new(self.spec.seed ^ 0xb0075);
        let mut picks = Vec::with_capacity(100);
        for _ in 0..100 {
            let mut best: Option<(f64, &Vec<f64>)> = None;
            for (p, runs, _) in &settings {
                let sample: Vec<RunObservation> = (0..runs.len())
                    .map(|_| runs[rng.usize_below(runs.len())].clone())
                    .collect();
                let d = self.summarize(&sample).2;
                if d.is_finite() && best.is_none_or(|b| d < b.0) {
                    best = Some((d, p));
                }
            }
            if let Some((_, p)) = best {
                picks.push(p.clone());
            }
        }
        self.estimates(&picks, &vec![1.0; picks.len()])
    }

    /// A profile's lines: the center's fit, then each parameter's values in turn.
    fn profiles(&self, steps: usize, tolerance: f64) -> Vec<ProfileLine> {
        let Some(w) = self.waves.first() else {
            return Vec::new();
        };
        self.spec
            .parameters
            .iter()
            .enumerate()
            .map(|(j, p)| {
                let at = 1 + j * steps..1 + (j + 1) * steps;
                let values: Vec<f64> = w.points[at.clone()].iter().map(|x| x[j]).collect();
                let distances: Vec<f64> = w.distances[at].to_vec();
                let low = distances.iter().copied().fold(f64::INFINITY, f64::min);
                let within = distances.iter().filter(|d| **d <= low + tolerance).count();
                // The share of the range: the values are evenly spaced over it.
                let flat_share = (within.saturating_sub(1)) as f64 / (steps - 1) as f64;
                let verdict = if flat_share >= 0.6 {
                    "flat"
                } else if flat_share <= 0.25 {
                    "pinned"
                } else {
                    "loose"
                };
                ProfileLine {
                    parameter: p.name.clone(),
                    values,
                    distances,
                    flat_share,
                    verdict: verdict.into(),
                }
            })
            .collect()
    }
}

/// How much worse than `best` still counts as about as good: a tenth of it, twice the standard
/// error of its runs' own distances, or 0.02, whichever is largest.
fn tolerance_of(best: f64, runs: &[f64]) -> f64 {
    if !best.is_finite() {
        return 0.0;
    }
    let finite: Vec<f64> = runs.iter().copied().filter(|d| d.is_finite()).collect();
    let se = if finite.len() >= 2 {
        let n = finite.len() as f64;
        let mean = finite.iter().sum::<f64>() / n;
        let var = finite.iter().map(|d| (d - mean).powi(2)).sum::<f64>() / (n - 1.0);
        (var / n).sqrt()
    } else {
        0.0
    };
    (0.1 * best.abs()).max(2.0 * se).max(0.02)
}

/// A setting's fit from its runs' own distances: their median, mean or trimmed mean. A run
/// without a number counts as the worst.
fn summary_of(own: &[f64], s: Summary) -> f64 {
    if own.is_empty() {
        return f64::INFINITY;
    }
    let mut v = own.to_vec();
    v.sort_by(f64::total_cmp);
    let n = v.len();
    let mean = |x: &[f64]| x.iter().sum::<f64>() / x.len() as f64;
    match s {
        Summary::Median => {
            if n % 2 == 1 {
                v[n / 2]
            } else {
                0.5 * (v[n / 2 - 1] + v[n / 2])
            }
        }
        Summary::Mean | Summary::MeanValues => mean(&v),
        Summary::TrimmedMean => {
            let cut = n / 10;
            mean(&v[cut..n - cut])
        }
    }
}

/// The points of a profile: `center`, then each parameter at `steps` evenly spaced values over
/// its range with the others at `center`.
fn profile_points(parameters: &[Parameter], center: &[f64], steps: usize) -> Vec<Vec<f64>> {
    let mut out = vec![center.to_vec()];
    for (j, p) in parameters.iter().enumerate() {
        for k in 0..steps {
            let mut x = center.to_vec();
            x[j] = p.min + (p.max - p.min) * k as f64 / (steps - 1) as f64;
            out.push(x);
        }
    }
    out
}

/// The density of a diagonal Gaussian with standard deviations `sd` centered on `mean`, up to a
/// constant factor (the factor cancels in the weights).
fn kernel_density(x: &[f64], mean: &[f64], sd: &[f64]) -> f64 {
    let e: f64 = x
        .iter()
        .zip(mean)
        .zip(sd)
        .map(|((a, m), s)| ((a - m) / s).powi(2))
        .sum();
    (-0.5 * e).exp()
}

/// For each member: its front (0 is non-dominated) and crowding distance.
fn nsga_ranks(pop: &[Member]) -> Vec<(usize, f64)> {
    let n = pop.len();
    let dominates = |a: &Member, b: &Member| {
        a.objectives.iter().zip(&b.objectives).all(|(x, y)| x <= y)
            && a.objectives.iter().zip(&b.objectives).any(|(x, y)| x < y)
    };
    let mut front = vec![usize::MAX; n];
    let mut remaining: Vec<usize> = (0..n).collect();
    let mut level = 0;
    while !remaining.is_empty() {
        let current: Vec<usize> = remaining
            .iter()
            .copied()
            .filter(|&i| {
                !remaining
                    .iter()
                    .any(|&j| j != i && dominates(&pop[j], &pop[i]))
            })
            .collect();
        for &i in &current {
            front[i] = level;
        }
        remaining.retain(|i| !current.contains(i));
        level += 1;
    }
    let mut crowd = vec![0.0; n];
    let m = pop.first().map_or(0, |p| p.objectives.len());
    for f in 0..level {
        let members: Vec<usize> = (0..n).filter(|&i| front[i] == f).collect();
        for k in 0..m {
            let mut sorted = members.clone();
            sorted.sort_by(|&a, &b| pop[a].objectives[k].total_cmp(&pop[b].objectives[k]));
            let lo = pop[sorted[0]].objectives[k];
            let hi = pop[*sorted.last().unwrap()].objectives[k];
            crowd[sorted[0]] = f64::INFINITY;
            crowd[*sorted.last().unwrap()] = f64::INFINITY;
            if hi > lo && hi.is_finite() {
                for w in 1..sorted.len().saturating_sub(1) {
                    crowd[sorted[w]] += (pop[sorted[w + 1]].objectives[k]
                        - pop[sorted[w - 1]].objectives[k])
                        / (hi - lo);
                }
            }
        }
    }
    front.into_iter().zip(crowd).collect()
}

/// The `n` best members by front, then crowding distance (NSGA-II's environmental selection).
fn nsga_select(pool: Vec<Member>, n: usize) -> Vec<Member> {
    let ranks = nsga_ranks(&pool);
    let mut idx: Vec<usize> = (0..pool.len()).collect();
    idx.sort_by(|&a, &b| {
        ranks[a]
            .0
            .cmp(&ranks[b].0)
            .then(ranks[b].1.total_cmp(&ranks[a].1))
    });
    idx.into_iter().take(n).map(|i| pool[i].clone()).collect()
}

/// A variable that numbers replicates rather than a condition.
fn is_replicate(name: &str) -> bool {
    let n = name.to_ascii_lowercase();
    n.contains("seed") || n.contains("replicate") || n.contains("repetition") || n == "rep"
}

/// Each batch row's runs: the condition each ran under (the experiment's other swept
/// variables, replicate numbers and seeds aside), and its targets' and patterns' values. Only
/// completed runs count.
pub fn wave_runs(
    out_dir: &Path,
    design: &Design,
    spec: &Spec,
    batch: &[Vec<f64>],
    repetitions: u64,
    sequential: bool,
) -> Result<Vec<Vec<RunObservation>>, String> {
    let r = ResultsDir::open(out_dir).map_err(|e| e.to_string())?;
    let runs: Vec<_> = r
        .saved_runs()
        .map_err(|e| e.to_string())?
        .into_iter()
        .filter(|run| run.reason == logos_bridge_client::protocol::LabRunEnd::Completed)
        .collect();
    // The variables a run of a point sets, mixes' weights among them, and each point's values.
    let names: Vec<String> = spec.variables();
    let table: Vec<Vec<f64>> = batch.iter().map(|p| spec.expand(p)).collect();
    let index = |metric: &str| r.meta.metrics.iter().position(|m| m == metric);
    let targets: Vec<(Option<usize>, Option<u64>)> = spec
        .targets
        .iter()
        .map(|t| (index(&t.metric), t.step))
        .collect();
    let patterns: Vec<(Option<usize>, Option<u64>)> = spec
        .patterns
        .iter()
        .map(|p| (index(&p.metric), p.step))
        .collect();
    // The variables that make conditions: the ones with more than one value over the runs.
    let mut values: Vec<(String, Vec<String>)> = Vec::new();
    for run in &runs {
        for st in &run.settings {
            if names.iter().any(|n| n.eq_ignore_ascii_case(&st.name)) || is_replicate(&st.name) {
                continue;
            }
            match values.iter_mut().find(|v| v.0 == st.name) {
                Some(v) if !v.1.contains(&st.cell.text) => v.1.push(st.cell.text.clone()),
                Some(_) => {}
                None => values.push((st.name.clone(), vec![st.cell.text.clone()])),
            }
        }
    }
    let varied: Vec<&String> = values
        .iter()
        .filter(|v| v.1.len() > 1)
        .map(|v| &v.0)
        .collect();
    let read = |run: &logos_bridge_client::protocol::LabRunResult,
                which: &[(Option<usize>, Option<u64>)]| {
        which
            .iter()
            .map(|(m, step)| m.and_then(|m| metric_at(run, m, *step)).unwrap_or(f64::NAN))
            .collect::<Vec<f64>>()
    };
    let mut out = vec![Vec::new(); batch.len()];
    for run in &runs {
        // A run without its settings recorded falls back to its place in the run order.
        let settings = run
            .settings
            .iter()
            .map(|s| (s.name.as_str(), s.cell.text.as_str()));
        let row = row_of_settings(&names, &table, settings)
            .unwrap_or_else(|| design.design_row_of(run.run_number, repetitions, sequential))
            as usize;
        if row == 0 || row > batch.len() {
            continue;
        }
        let condition = varied
            .iter()
            .filter_map(|v| {
                run.settings
                    .iter()
                    .find(|s| s.name == **v)
                    .map(|s| format!("{v} = {}", s.cell.text.trim_matches('"')))
            })
            .collect::<Vec<_>>()
            .join(", ");
        let mut series = Vec::new();
        let mut extinct = Vec::new();
        for s in &spec.series {
            let m = index(&s.metric);
            series.push(
                s.points_for(&condition)
                    .iter()
                    .map(|p| {
                        m.and_then(|m| metric_at(run, m, Some(p.step)))
                            .unwrap_or(f64::NAN)
                    })
                    .collect(),
            );
            extinct.push(m.is_some_and(|m| {
                run.measurements.iter().any(|ms| {
                    ms.values
                        .get(m)
                        .and_then(|c| c.value.as_ref().ok())
                        .is_some_and(|v| matches!(v, logos_bridge_client::protocol::NlValue::Number(n) if *n <= 0.0))
                })
            }));
        }
        let holdout = !spec.holdout_seeds.is_empty()
            && run.settings.iter().any(|st| {
                is_replicate(&st.name)
                    && spec
                        .holdout_seeds
                        .iter()
                        .any(|h| h.trim().trim_matches('"') == st.cell.text.trim_matches('"'))
            });
        out[row - 1].push(RunObservation {
            condition,
            targets: read(run, &targets),
            patterns: read(run, &patterns),
            series,
            extinct,
            holdout,
        });
    }
    Ok(out)
}

/// Reads the runs of every round of a replicated wave into one list of runs for each setting
/// of `batch`. Each round is its results folder and the replicates it asked for.
pub fn collect_rounds(
    spec: &Spec,
    batch: &[Vec<f64>],
    wave: usize,
    rounds: &[(&Path, &[Ask])],
) -> Result<Vec<Vec<RunObservation>>, String> {
    let mut merged: Vec<Vec<RunObservation>> = vec![Vec::new(); batch.len()];
    for (dir, asks) in rounds {
        let design = spec.replicated_design(batch, wave, asks);
        let points: Vec<Vec<f64>> = asks.iter().map(|a| batch[a.setting].clone()).collect();
        let runs = wave_runs(dir, &design, spec, &points, 1, true)?;
        for (ask, runs) in asks.iter().zip(runs) {
            merged[ask.setting].extend(runs);
        }
    }
    Ok(merged)
}

#[cfg(test)]
mod tests;

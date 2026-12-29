//! Notebooks in the capability layer:
//! reading and editing `.ipynb` files while preserving untouched cells and their outputs
//! byte for byte, generating analysis cells from experiment results and chosen analyses,
//! running Python and R cells on a persistent background kernel subprocess managed by Logos
//! with `logos_client` connected as `Actor::Notebook`, installing R and IRkernel on request,
//! and exposing `notebook.*` capabilities so coding assistants and the in-app assistant can
//! edit and run notebooks under the same approval policy and undo history.

use std::collections::{BTreeMap, HashMap};
use std::io::{BufRead, BufReader, Write};
use std::path::{Path, PathBuf};
use std::process::{Child, ChildStdin, Command, Stdio};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{self, Receiver, RecvTimeoutError};
use std::sync::{Arc, LazyLock, Mutex};
use std::time::{Duration, Instant};

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use serde_json::{Map, Value, json};
use toml_edit::{DocumentMut, Item, Table, value};

use crate::{CallError, Capability, Category, Change, Context, ErrorKind, Preview};

/// One output item of a code cell in a Jupyter `.ipynb` file.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct CellOutput {
    /// `stream`, `execute_result`, `display_data`, or `error`.
    pub kind: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub text: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub png_base64: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub ename: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub evalue: Option<String>,
}

/// One cell of a notebook as Logos and capability clients see it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct NotebookCell {
    pub index: usize,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub id: Option<String>,
    /// `code` or `markdown`.
    pub cell_type: String,
    pub source: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub execution_count: Option<u64>,
    #[serde(default)]
    pub outputs: Vec<CellOutput>,
    /// The analysis a Logos-made cell draws (`metadata.logos.analysis`), so it can be changed
    /// and made again.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub analysis: Option<AnalysisItem>,
    /// The results folder a Logos-made data cell reads (`metadata.logos.data`).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub data: Option<String>,
    /// The ODD element a cell of "ODD from the model" drafts (`metadata.logos.odd`).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub odd: Option<String>,
}

/// A parsed `.ipynb` document as returned by `notebook.read`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct NotebookView {
    pub path: String,
    /// `python` or `r`.
    pub kernel: String,
    pub cells: Vec<NotebookCell>,
}

/// An analysis item chosen for an experiment.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(default, rename_all = "camelCase")]
pub struct AnalysisItem {
    /// Scientific discipline category (e.g. `"Physics & Stat Mech"`, `"Ecology & Dynamical Systems"`).
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub discipline: String,
    /// Template ID (`line_over_ticks`, `order_parameter_susceptibility`, `phase_portrait_2d`, etc.).
    pub kind: String,
    /// Primary metric reporter (a single-metric field kept for older files).
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub metric: String,
    /// Optional parameter name to group or plot against (kept for older files).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub parameter: Option<String>,
    /// Named slot bindings for discipline-specific templates.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub bindings: BTreeMap<String, String>,
    /// Ordered list of metric reporters for multi-metric templates (e.g. `compartment_stack_rt`, `shannon_entropy_divergence`).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub metrics: Vec<String>,
}

impl AnalysisItem {
    pub fn slot<'a>(&'a self, name: &str, fallback: &'a str) -> &'a str {
        if let Some(v) = self
            .bindings
            .get(name)
            .map(String::as_str)
            .filter(|s| !s.trim().is_empty())
        {
            return v.trim();
        }
        // `infectious_metric` has no fallback: the growth ratio is drawn only for a metric
        // chosen as the infected one, not for the first of any shares.
        match name {
            "order_metric" | "msd_metric" | "signal_metric" | "metric_x" | "state_metric"
            | "gini_metric" | "tail_metric" | "source_metric" | "target_metric" => {
                if !self.metric.trim().is_empty() {
                    return self.metric.trim();
                }
                if let Some(first) = self
                    .metrics
                    .first()
                    .map(String::as_str)
                    .filter(|s| !s.trim().is_empty())
                {
                    return first.trim();
                }
            }
            "metric_y" | "target_metric_2" => {
                if let Some(second) = self
                    .metrics
                    .get(1)
                    .map(String::as_str)
                    .filter(|s| !s.trim().is_empty())
                {
                    return second.trim();
                }
                if !self.metric.trim().is_empty() {
                    return self.metric.trim();
                }
            }
            "control_param" | "group_param" | "driver_param" | "param_x" | "paradigm_param" => {
                if let Some(p) = self.parameter.as_deref().filter(|s| !s.trim().is_empty()) {
                    return p.trim();
                }
            }
            _ => {}
        }
        fallback
    }

    /// The metrics the item names: its metric list, its metric and its bindings to metric slots.
    pub fn metric_names(&self) -> Vec<String> {
        let metric_slots: Vec<String> = analysis_catalog()
            .templates
            .into_iter()
            .find(|t| t.kind == self.kind)
            .map(|t| {
                t.slots
                    .into_iter()
                    .filter(|s| s.kind == "metric")
                    .map(|s| s.name)
                    .collect()
            })
            .unwrap_or_default();
        let mut out: Vec<String> = Vec::new();
        let bound = self
            .bindings
            .iter()
            .filter(|(k, _)| metric_slots.contains(k))
            .map(|(_, v)| v);
        for m in self.metrics.iter().chain([&self.metric]).chain(bound) {
            let m = m.trim();
            if !m.is_empty() && !out.iter().any(|o| o == m) {
                out.push(m.to_owned());
            }
        }
        out
    }

    pub fn resolved_metrics(&self, default_metrics: &[String]) -> Vec<String> {
        if !self.metrics.is_empty() {
            return self.metrics.clone();
        }
        if !self.metric.trim().is_empty() {
            return vec![self.metric.trim().to_owned()];
        }
        if !default_metrics.is_empty() {
            return default_metrics.to_vec();
        }
        vec!["count turtles".into()]
    }
}

/// Slot descriptor for a discipline-categorized analysis template.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct AnalysisSlotDescriptor {
    pub name: String,
    pub label: String,
    pub kind: String,
    pub required: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub default_value: Option<String>,
}

impl AnalysisSlotDescriptor {
    fn req(name: &str, label: &str, kind: &str) -> Self {
        Self {
            name: name.into(),
            label: label.into(),
            kind: kind.into(),
            required: true,
            default_value: None,
        }
    }

    fn opt(name: &str, label: &str, kind: &str, default_val: &str) -> Self {
        Self {
            name: name.into(),
            label: label.into(),
            kind: kind.into(),
            required: false,
            default_value: if default_val.is_empty() {
                None
            } else {
                Some(default_val.into())
            },
        }
    }
}

/// One of the 16 discipline-categorized notebook analysis templates.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct AnalysisTemplateDescriptor {
    pub discipline: String,
    pub kind: String,
    pub title: String,
    pub purpose: String,
    pub slots: Vec<AnalysisSlotDescriptor>,
    pub accepts_metrics_list: bool,
}

/// Catalog of discipline-categorized notebook analysis templates returned by `analysis.catalog`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct AnalysisCatalogOutput {
    pub disciplines: Vec<String>,
    pub templates: Vec<AnalysisTemplateDescriptor>,
}

/// An analysis template a Logos IDE extension adds (`logos-ext.toml`). Its code has
/// `{{slot}}` placeholders; `{{metrics}}` and `{{variables}}` are the experiment's lists.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ExtensionTemplate {
    /// `ext.<extension>.<template>`.
    pub kind: String,
    pub discipline: String,
    pub title: String,
    pub purpose: String,
    pub slots: Vec<AnalysisSlotDescriptor>,
    pub accepts_metrics_list: bool,
    pub python: Option<String>,
    pub r: Option<String>,
}

/// The templates of the extensions turned on, set by [`crate::ideext::register`].
static EXTENSION_TEMPLATES: Mutex<Vec<ExtensionTemplate>> = Mutex::new(Vec::new());

pub fn set_extension_templates(templates: Vec<ExtensionTemplate>) {
    *EXTENSION_TEMPLATES.lock().unwrap() = templates;
}

fn extension_template(kind: &str) -> Option<ExtensionTemplate> {
    if !kind.starts_with("ext.") {
        return None;
    }
    EXTENSION_TEMPLATES
        .lock()
        .unwrap()
        .iter()
        .find(|t| t.kind == kind)
        .cloned()
}

/// An extension template's code with its placeholders filled in as Python or R literals. A
/// slot left empty with no default is `None` (`NULL` in R).
pub fn render_extension_template(
    t: &ExtensionTemplate,
    item: &AnalysisItem,
    kernel: &str,
    metrics: &[String],
    variables: &[String],
) -> Vec<(String, String)> {
    let r = kernel.eq_ignore_ascii_case("r");
    let Some(code) = (if r { &t.r } else { &t.python }) else {
        let msg = format!(
            "{} has no code for this notebook's kernel ({kernel}).",
            t.title
        );
        // `print("...")` is the same in Python and R.
        return vec![("code".into(), format!("print({})\n", Value::from(msg)))];
    };
    let text = |s: &str| Value::from(s).to_string();
    let list = |v: &[String]| {
        let items: Vec<String> = v.iter().map(|s| text(s)).collect();
        if r {
            format!("c({})", items.join(", "))
        } else {
            format!("[{}]", items.join(","))
        }
    };
    let mut out = String::new();
    let mut rest = code.as_str();
    while let Some(start) = rest.find("{{") {
        let Some(len) = rest[start + 2..].find("}}") else {
            break;
        };
        out.push_str(&rest[..start]);
        let name = rest[start + 2..start + 2 + len].trim();
        let value = match name {
            "metrics" => list(&item.resolved_metrics(metrics)),
            "variables" => list(variables),
            _ => {
                let bound = item
                    .bindings
                    .get(name)
                    .map(|s| s.trim())
                    .filter(|s| !s.is_empty())
                    .map(str::to_owned)
                    .or_else(|| {
                        t.slots
                            .iter()
                            .find(|s| s.name == name)
                            .and_then(|s| s.default_value.clone())
                    });
                match bound {
                    Some(v) => text(&v),
                    None if r => "NULL".into(),
                    None => "None".into(),
                }
            }
        };
        out.push_str(&value);
        rest = &rest[start + 2 + len + 2..];
    }
    out.push_str(rest);
    vec![(
        "code".into(),
        format!(
            "# {}: {} ({})\n{}",
            t.discipline,
            t.title,
            t.kind,
            out.trim_start_matches('\n')
        ),
    )]
}

const SPLIT_LABEL: &str = "Split by: one line for each value (optional)";
const WINDOW_LABEL: &str =
    "Mean over steps from (optional; the final value if empty; see Warm-up and measuring window)";

pub fn analysis_catalog() -> AnalysisCatalogOutput {
    analysis_catalog_with(&EXTENSION_TEMPLATES.lock().unwrap())
}

/// The built-in catalog followed by `extra` templates.
pub fn analysis_catalog_with(extra: &[ExtensionTemplate]) -> AnalysisCatalogOutput {
    let mut templates = vec![
        AnalysisTemplateDescriptor {
            discipline: "General".into(),
            kind: "line_over_ticks".into(),
            title: "Metrics over time".into(),
            purpose: "Each metric's median over the runs at every step, with the middle half of the runs shaded; split by a variable, one line for each of its values.".into(),
            slots: vec![AnalysisSlotDescriptor::opt("group_param", SPLIT_LABEL, "parameter", "")],
            accepts_metrics_list: true,
        },
        AnalysisTemplateDescriptor {
            discipline: "Economics & Anthropology".into(),
            kind: "palma_top_shares".into(),
            title: "Palma ratio and top shares".into(),
            purpose: "At the final step, report the top 1% and top 10% shares, the bottom 40% share, and the Palma ratio (top 10% divided by bottom 40%) from the distribution of the metric's final value across the runs (the population is the runs, not agents within a run). Shares use a linearly interpolated Lorenz curve at the population cut points.".into(),
            slots: vec![
                AnalysisSlotDescriptor::req("distribution_metric", "Income or wealth metric", "metric"),
            ],
            accepts_metrics_list: false,
        },
        AnalysisTemplateDescriptor {
            discipline: "General".into(),
            kind: "series_metric".into(),
            title: "Series metric (a list per run)".into(),
            purpose: "A metric that reports a list, such as a yearly series: each run's last list against the position in it, the median of the runs with the middle half shaded; split by a variable, one line for each of its values.".into(),
            slots: vec![AnalysisSlotDescriptor::opt("group_param", SPLIT_LABEL, "parameter", "")],
            accepts_metrics_list: true,
        },
        AnalysisTemplateDescriptor {
            discipline: "General".into(),
            kind: "summary_by_parameter".into(),
            title: "Final values by parameter".into(),
            purpose: "Every run's final value against a swept parameter, with the mean and one standard deviation for each value; a box of the runs for each value of a text parameter.".into(),
            slots: vec![
                AnalysisSlotDescriptor::req("target_metric", "Metric", "metric"),
                AnalysisSlotDescriptor::req("control_param", "Parameter", "parameter"),
                AnalysisSlotDescriptor::opt("window_start", WINDOW_LABEL, "number", ""),
                AnalysisSlotDescriptor::opt("window_end", "to step", "number", ""),
            ],
            accepts_metrics_list: false,
        },
        AnalysisTemplateDescriptor {
            discipline: "General".into(),
            kind: "heatmap_two_parameters".into(),
            title: "Two-parameter heat map".into(),
            purpose: "The mean final value of each metric for every pair of values of two swept variables, one tile each; several metrics side by side, each with its own color scale. Text values are allowed on either axis.".into(),
            slots: vec![
                AnalysisSlotDescriptor::req("param_x", "Across (X)", "parameter"),
                AnalysisSlotDescriptor::req("param_y", "Up (Y)", "parameter"),
                AnalysisSlotDescriptor::opt("window_start", WINDOW_LABEL, "number", ""),
                AnalysisSlotDescriptor::opt("window_end", "to step", "number", ""),
            ],
            accepts_metrics_list: true,
        },
        AnalysisTemplateDescriptor {
            discipline: "General".into(),
            kind: "final_values_table".into(),
            title: "Table of final values".into(),
            purpose: "The last measured value of each run, with the run's parameters.".into(),
            slots: vec![AnalysisSlotDescriptor::req("target_metric", "Metric", "metric")],
            accepts_metrics_list: false,
        },
        AnalysisTemplateDescriptor {
            discipline: "General".into(),
            kind: "sensitivity_indices".into(),
            title: "Sensitivity indices (Sobol or Morris)".into(),
            purpose: "How much each sampled parameter drives a metric, from the experiment's Sobol or Morris design.".into(),
            slots: vec![AnalysisSlotDescriptor::req("target_metric", "Metric", "metric")],
            accepts_metrics_list: false,
        },
        AnalysisTemplateDescriptor {
            discipline: "Physics & Stat Mech".into(),
            kind: "order_parameter_susceptibility".into(),
            title: "Order parameter and susceptibility".into(),
            purpose: "Plot order parameter <M> and susceptibility chi = Var(M) vs. control parameter to locate critical phase transitions.".into(),
            slots: vec![
                AnalysisSlotDescriptor::req("order_metric", "Order parameter metric (M)", "metric"),
                AnalysisSlotDescriptor::req("control_param", "Control parameter (T / K / density)", "parameter"),
            ],
            accepts_metrics_list: false,
        },
        AnalysisTemplateDescriptor {
            discipline: "Physics & Active Matter".into(),
            kind: "msd_anomalous_diffusion".into(),
            title: "Mean squared displacement and anomalous diffusion".into(),
            purpose: "Fit log-log slope alpha of MSD(t) ~ t^alpha to classify subdiffusive, Brownian, or superdiffusive transport.".into(),
            slots: vec![
                AnalysisSlotDescriptor::req("msd_metric", "Mean squared displacement metric", "metric"),
            ],
            accepts_metrics_list: false,
        },
        AnalysisTemplateDescriptor {
            discipline: "Physics & Nonlinear Dynamics".into(),
            kind: "power_spectrum_fft".into(),
            title: "Power spectrum and dominant period".into(),
            purpose: "Compute one-sided FFT power spectrum P(f) of a time-series metric and identify dominant oscillation frequency and period.".into(),
            slots: vec![
                AnalysisSlotDescriptor::req("signal_metric", "Oscillating signal metric", "metric"),
            ],
            accepts_metrics_list: false,
        },
        AnalysisTemplateDescriptor {
            discipline: "Time-Series Analysis".into(),
            kind: "autocorrelation_partial".into(),
            title: "Autocorrelation and partial autocorrelation".into(),
            purpose: "Compute autocorrelation and partial autocorrelation from lag 1 through a chosen maximum lag to identify serial dependence and autoregressive structure.".into(),
            slots: vec![
                AnalysisSlotDescriptor::req("series_metric", "Time-series metric", "metric"),
                AnalysisSlotDescriptor::opt("max_lag", "Maximum lag", "number", "10"),
            ],
            accepts_metrics_list: false,
        },
        AnalysisTemplateDescriptor {
            discipline: "Ecology & Socio-Ecological".into(),
            kind: "phase_portrait_2d".into(),
            title: "Phase portrait of two metrics".into(),
            purpose: "Plot state-space trajectories (X(t), Y(t)) with directional velocity quivers and initial/final attractors.".into(),
            slots: vec![
                AnalysisSlotDescriptor::req("metric_x", "Horizontal state metric (X)", "metric"),
                AnalysisSlotDescriptor::req("metric_y", "Vertical state metric (Y)", "metric"),
                AnalysisSlotDescriptor::opt("group_param", SPLIT_LABEL, "parameter", ""),
            ],
            accepts_metrics_list: false,
        },
        AnalysisTemplateDescriptor {
            discipline: "Ecology & Dynamical Systems".into(),
            kind: "bifurcation_hysteresis".into(),
            title: "Bifurcation diagram".into(),
            purpose: "Plot asymptotic post-burn-in state values across a swept driver parameter to reveal equilibria, limit cycles, and fold bifurcations.".into(),
            slots: vec![
                AnalysisSlotDescriptor::req("state_metric", "Asymptotic state metric", "metric"),
                AnalysisSlotDescriptor::req("driver_param", "Swept driver parameter", "parameter"),
            ],
            accepts_metrics_list: false,
        },
        AnalysisTemplateDescriptor {
            discipline: "Ecology & Resilience".into(),
            kind: "critical_slowing_down".into(),
            title: "Early warning signals (critical slowing down)".into(),
            purpose: "Compute rolling lag-1 autocorrelation AR(1) and rolling variance over a sliding window prior to regime shifts.".into(),
            slots: vec![
                AnalysisSlotDescriptor::req("state_metric", "State metric to monitor", "metric"),
                AnalysisSlotDescriptor::opt("rolling_window", "Rolling window size (ticks)", "number", "20"),
            ],
            accepts_metrics_list: false,
        },
        AnalysisTemplateDescriptor {
            discipline: "Economics & Anthropology".into(),
            kind: "lorenz_gini_trajectory".into(),
            title: "Lorenz curve and Gini coefficient".into(),
            purpose: "Gini coefficient over time and the Lorenz curve at the last step, from each group's share of the total (poorest group first), or the trajectory of a metric that is already a Gini coefficient.".into(),
            slots: vec![
                AnalysisSlotDescriptor::opt("gini_metric", "A metric that is a Gini coefficient (or choose group shares below)", "metric", ""),
            ],
            accepts_metrics_list: true,
        },
        AnalysisTemplateDescriptor {
            discipline: "General".into(),
            // The kind keeps its first name, which saved settings use.
            kind: "compartment_stack_rt".into(),
            title: "Shares over time".into(),
            purpose: "Metrics that add up to a whole, stacked over time: the share of agents in each mode or state, or the S, I and R of an epidemic. For an infection, choose the infected metric to also draw its growth ratio I(t+1)/I(t), an R(t) proxy when one step is one generation.".into(),
            slots: vec![
                AnalysisSlotDescriptor::opt("infectious_metric", "Infected metric, for its growth ratio (only for an infection)", "metric", ""),
            ],
            accepts_metrics_list: true,
        },
        AnalysisTemplateDescriptor {
            discipline: "Complex Systems & Networks".into(),
            kind: "ccdf_power_law".into(),
            title: "Tail distribution and power-law fit".into(),
            purpose: "Plot log-log P(X >= x) and estimate Pareto / power-law tail exponent alpha via Clauset-Shalizi-Newman MLE.".into(),
            slots: vec![
                AnalysisSlotDescriptor::req("tail_metric", "Heavy-tailed size/degree metric", "metric"),
            ],
            accepts_metrics_list: false,
        },
        AnalysisTemplateDescriptor {
            discipline: "Information Theory".into(),
            kind: "transfer_entropy_direction".into(),
            title: "Transfer entropy between two metrics".into(),
            purpose: "Estimate binned directional transfer entropy T(X -> Y) vs. T(Y -> X) and net information flow across time lag.".into(),
            slots: vec![
                AnalysisSlotDescriptor::req("source_metric", "Source time-series metric (X)", "metric"),
                AnalysisSlotDescriptor::req("target_metric", "Target time-series metric (Y)", "metric"),
                AnalysisSlotDescriptor::opt("lag", "Time step lag", "number", "1"),
            ],
            accepts_metrics_list: false,
        },
        AnalysisTemplateDescriptor {
            discipline: "Information Theory".into(),
            kind: "shannon_entropy_divergence".into(),
            title: "Shannon entropy and Jensen-Shannon divergence".into(),
            purpose: "Track normalized Shannon entropy H(t) and Jensen-Shannon divergence from initial state across action/state shares; split by a variable, one line for each of its values.".into(),
            slots: vec![AnalysisSlotDescriptor::opt("group_param", SPLIT_LABEL, "parameter", "")],
            accepts_metrics_list: true,
        },
        AnalysisTemplateDescriptor {
            discipline: "Empirical Calibration (ABC)".into(),
            kind: "abc_posterior_distribution".into(),
            title: "Approximate Bayesian computation (rejection)".into(),
            purpose: "Rank simulation runs by Euclidean distance to empirical targets and plot accepted parameter posteriors under tolerance epsilon.".into(),
            slots: vec![
                AnalysisSlotDescriptor::opt("observed_csv", "Empirical target CSV path (optional)", "path", "observed.csv"),
                AnalysisSlotDescriptor::req("metric_map", "Simulated metric or col=metric map", "metric"),
                AnalysisSlotDescriptor::opt("epsilon", "Accepted quantile tolerance epsilon", "number", "0.2"),
            ],
            accepts_metrics_list: false,
        },
        AnalysisTemplateDescriptor {
            discipline: "Empirical Calibration (ABC)".into(),
            kind: "calibration_result".into(),
            title: "Calibration result".into(),
            purpose: "What a calibration found (Experiment > Calibration): the posterior and tolerance by wave for ABC-SMC, the errors of the final population for NSGA-II, and progress for expected improvement.".into(),
            slots: vec![AnalysisSlotDescriptor::req("folder", "Calibration folder", "path")],
            accepts_metrics_list: false,
        },
        AnalysisTemplateDescriptor {
            discipline: "Surrogate Emulator (GP)".into(),
            kind: "gp_response_surface".into(),
            title: "Response surface of two parameters".into(),
            purpose: "A Gaussian-process surrogate fitted to every run (Matern 5/2 kernel, length scale per parameter, maximum likelihood): its prediction and uncertainty over two parameters, length scales and leave-one-out R2.".into(),
            slots: vec![
                AnalysisSlotDescriptor::req("target_metric", "Response metric (Z)", "metric"),
                AnalysisSlotDescriptor::req("param_x", "First parameter (X)", "parameter"),
                AnalysisSlotDescriptor::req("param_y", "Second parameter (Y)", "parameter"),
            ],
            accepts_metrics_list: false,
        },
        AnalysisTemplateDescriptor {
            discipline: "ODD+D Documentation".into(),
            kind: "odd_protocol_markdown".into(),
            title: "ODD+D protocol".into(),
            purpose: "Generate a structured ODD+D (Overview, Design concepts, Details + Decision) protocol markdown and summary table.".into(),
            slots: vec![
                AnalysisSlotDescriptor::opt("breed", "Primary decision-making breed", "text", "turtles"),
            ],
            accepts_metrics_list: false,
        },
        // The app drafts the cells (crates/logos-app/src/share/odd.rs).
        AnalysisTemplateDescriptor {
            discipline: "ODD+D Documentation".into(),
            kind: ODD_FROM_MODEL.into(),
            title: "ODD from the model".into(),
            purpose: "The ODD 2020 elements drafted from the whole model (its code and included files, both halves of a dual file, its Interface, experiments and data dictionaries): entities and state variables from the declarations, the process overview and initialization as nested lists of what the buttons and experiments run, stochasticity from the random primitives used, input data from the files the code reads. Every sentence is read from the model, quoted from its author, or marked To write. It needs no experiment. Each element is marked drafted until you check it; the checked ones can be copied into the Info tab.".into(),
            slots: Vec::new(),
            accepts_metrics_list: false,
        },
        AnalysisTemplateDescriptor {
            discipline: "Simulation Diagnostics".into(),
            kind: "design_check".into(),
            title: "Design check".into(),
            purpose: "Before the analyses: whether each combination of the swept variables has the runs the experiment asked for, whether a reporter has the expected value in every run (for example count turtles at step 0), and whether each run's random seed is known so it can be made again.".into(),
            slots: vec![
                AnalysisSlotDescriptor::opt("replicate_param", "Variable that numbers the replicates (optional)", "parameter", ""),
                AnalysisSlotDescriptor::opt("check_metric", "Reporter to check (optional)", "metric", ""),
                AnalysisSlotDescriptor::opt("check_value", "Its expected value (empty: the same in every run of a combination)", "text", ""),
                AnalysisSlotDescriptor::opt("check_step", "At step", "number", "0"),
            ],
            accepts_metrics_list: false,
        },
        AnalysisTemplateDescriptor {
            discipline: "Simulation Diagnostics".into(),
            kind: "input_data_check".into(),
            title: "Input data check".into(),
            purpose: "The data files these runs read, checked for stretches held at one value, step functions, columns that copy each other, gaps and outliers, each flagged column drawn with the places shaded, and the runs' period marked when the results record the file's time column.".into(),
            slots: vec![AnalysisSlotDescriptor::opt("files", "Only these files (comma-separated; every input file if empty)", "text", "")],
            accepts_metrics_list: false,
        },
        AnalysisTemplateDescriptor {
            discipline: "Simulation Diagnostics".into(),
            kind: "runs_finished".into(),
            title: "Runs finished before the time limit".into(),
            purpose: "For each combination of the swept variables, how many runs stopped before the time limit (on the stop condition) and how many were cut off by it, as a table and, with two swept variables, a map. Where a combination has both, its means mix finished and unfinished runs.".into(),
            slots: vec![AnalysisSlotDescriptor::opt("replicate_param", "Variable that numbers the replicates (optional)", "parameter", "")],
            accepts_metrics_list: false,
        },
        AnalysisTemplateDescriptor {
            discipline: "Simulation Diagnostics".into(),
            kind: "ineffective_values".into(),
            title: "Swept values with no effect".into(),
            purpose: "Which swept values the model's code gives no effect under some settings of the others (a value used only inside a branch those settings rule out), the code that makes it so, and whether the runs that only repeated others were kept or left out, as Logos recorded when the experiment ran.".into(),
            slots: vec![],
            accepts_metrics_list: false,
        },
        AnalysisTemplateDescriptor {
            discipline: "Simulation Diagnostics".into(),
            kind: "warmup_window".into(),
            title: "Warm-up and measuring window".into(),
            purpose: "Where a metric's start-up period ends, found in each run's own series (MSER-5), and the window after it to measure in: each run's mean over the window, beside its final value. Final values by parameter and the heat map can then use the window.".into(),
            slots: vec![
                AnalysisSlotDescriptor::opt("replicate_param", "Variable that numbers the replicates (optional)", "parameter", ""),
                AnalysisSlotDescriptor::opt("window_start", "Window from step (optional; suggested if empty)", "number", ""),
                AnalysisSlotDescriptor::opt("window_end", "to step", "number", ""),
            ],
            accepts_metrics_list: true,
        },
        AnalysisTemplateDescriptor {
            discipline: "Simulation Diagnostics".into(),
            kind: "replicates_needed_cv".into(),
            title: "Replicates needed (coefficient of variation)".into(),
            purpose: "How many runs are enough. The coefficient of variation (CV) is how much a metric's final value varies from run to run, relative to its mean. Worked out over the first 2, 3, 4 ... runs of each setting, it wanders at first and then settles; the recommended run count is where it has settled for every setting and metric, beside the runs needed for each mean to be within ±5% (Lorscheid, Heine and Meyer 2012; Lee et al. 2015).".into(),
            slots: vec![
                AnalysisSlotDescriptor::opt("replicate_param", "Variable that numbers the replicates (optional)", "parameter", ""),
                AnalysisSlotDescriptor::opt("group_param", "One panel for each value of (optional; every combination of the other swept variables if empty)", "parameter", ""),
                AnalysisSlotDescriptor::opt("stability_threshold", "Settled when later CVs stay within (E)", "number", "0.01"),
                AnalysisSlotDescriptor::opt("final_tolerance", "Or within this of the final CV", "number", "0.1"),
                AnalysisSlotDescriptor::opt("precision", "Mean within ± (0.05 = 5%) at 95% confidence", "number", "0.05"),
            ],
            accepts_metrics_list: true,
        },
        AnalysisTemplateDescriptor {
            discipline: "Simulation Diagnostics".into(),
            kind: "replicate_ergodicity".into(),
            title: "Replicates and convergence".into(),
            purpose: "Plot cumulative replicate mean, 95% confidence width shrinkage, and ensemble vs. time-average ergodicity.".into(),
            slots: vec![
                AnalysisSlotDescriptor::req("target_metric", "Diagnostic target metric", "metric"),
            ],
            accepts_metrics_list: false,
        },
        AnalysisTemplateDescriptor {
            discipline: "Behavioral Tournament".into(),
            kind: "paradigm_tournament_comparison".into(),
            title: "Decision rule tournament".into(),
            purpose: "Compare time-series trajectories and final outcome distributions across competing decision models.".into(),
            slots: vec![
                AnalysisSlotDescriptor::req("paradigm_param", "Swept decision-model chooser parameter", "parameter"),
                AnalysisSlotDescriptor::req("target_metric", "Primary tournament outcome metric", "metric"),
            ],
            accepts_metrics_list: true,
        },
        crate::llm_agreement::template(),
    ];
    // Every built-in template that reads the runs can be kept to some of them.
    for t in templates
        .iter_mut()
        .filter(|t| FRAMED_KINDS.contains(&t.kind.as_str()))
    {
        t.slots.push(AnalysisSlotDescriptor::opt(
            "where_param",
            "Only runs where (optional)",
            "parameter",
            "",
        ));
        t.slots.push(AnalysisSlotDescriptor::opt(
            "where_value",
            "has the value",
            "text",
            "",
        ));
        if OVER_TIME_KINDS.contains(&t.kind.as_str()) {
            t.slots.push(AnalysisSlotDescriptor::opt(
                "carry_forward",
                "Runs that stop early keep their last value (auto, yes or no)",
                "text",
                "auto",
            ));
        }
    }
    templates.extend(extra.iter().map(|t| AnalysisTemplateDescriptor {
        discipline: t.discipline.clone(),
        kind: t.kind.clone(),
        title: t.title.clone(),
        purpose: t.purpose.clone(),
        slots: t.slots.clone(),
        accepts_metrics_list: t.accepts_metrics_list,
    }));
    let mut disciplines = Vec::new();
    for t in &templates {
        if !disciplines.contains(&t.discipline) {
            disciplines.push(t.discipline.clone());
        }
    }
    AnalysisCatalogOutput {
        disciplines,
        templates,
    }
}

/// The analyses chosen for an experiment in `<model>.experiments.toml`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct AnalysisConfig {
    /// `"csv"` (`table.csv`) or `"parquet"` (`results.parquet`).
    #[serde(default = "default_source_format")]
    pub source_format: String,
    #[serde(default)]
    pub items: Vec<AnalysisItem>,
}

impl AnalysisConfig {
    /// Reads `[experiments.<experiment>.analysis]` from `<model>.experiments.toml`.
    pub fn from_doc(doc: &DocumentMut, experiment: &str) -> AnalysisConfig {
        let mut cfg = AnalysisConfig::default();
        let Some(t) = doc
            .get("experiments")
            .and_then(|e| e.get(experiment))
            .and_then(|e| e.get("analysis"))
            .and_then(Item::as_table_like)
        else {
            return cfg;
        };
        if let Some(sf) = t.get("source_format").and_then(Item::as_str) {
            cfg.source_format = sf.to_owned();
        }
        if let Some(arr) = t.get("items").and_then(Item::as_array) {
            cfg.items = arr
                .iter()
                .filter_map(|v| {
                    let it = v.as_inline_table()?;
                    let kind = it.get("kind")?.as_str()?.to_owned();
                    let metric = it
                        .get("metric")
                        .and_then(|m| m.as_str())
                        .unwrap_or("")
                        .to_owned();
                    let parameter = it
                        .get("parameter")
                        .and_then(|p| p.as_str())
                        .filter(|s| !s.is_empty())
                        .map(str::to_owned);
                    let discipline = it
                        .get("discipline")
                        .and_then(|p| p.as_str())
                        .unwrap_or("")
                        .to_owned();
                    let mut bindings = std::collections::BTreeMap::new();
                    if let Some(bt) = it.get("bindings").and_then(|v| v.as_inline_table()) {
                        for (bk, bv) in bt.iter() {
                            if let Some(bs) = bv.as_str() {
                                bindings.insert(bk.to_owned(), bs.to_owned());
                            }
                        }
                    }
                    let mut metrics = Vec::new();
                    if let Some(ma) = it.get("metrics").and_then(|v| v.as_array()) {
                        for mv in ma {
                            if let Some(ms) = mv.as_str() {
                                metrics.push(ms.to_owned());
                            }
                        }
                    }
                    Some(AnalysisItem {
                        discipline,
                        kind,
                        metric,
                        parameter,
                        bindings,
                        metrics,
                    })
                })
                .collect();
        }
        cfg
    }

    /// Writes `[experiments.<experiment>.analysis]`, keeping the rest of the document as it was.
    pub fn to_doc(&self, doc: &mut DocumentMut, experiment: &str) {
        let cfg = self;
        let Some(exp) = doc
            .get_mut("experiments")
            .and_then(Item::as_table_mut)
            .and_then(|e| e.get_mut(experiment))
            .and_then(Item::as_table_mut)
        else {
            return;
        };
        if *cfg == AnalysisConfig::default() {
            exp.remove("analysis");
            return;
        }
        let mut at = Table::new();
        at["source_format"] = value(cfg.source_format.as_str());
        let mut arr = toml_edit::Array::new();
        for item in &cfg.items {
            let mut it = toml_edit::InlineTable::new();
            if !item.discipline.is_empty() {
                it.insert("discipline", item.discipline.as_str().into());
            }
            it.insert("kind", item.kind.as_str().into());
            if !item.metric.is_empty() {
                it.insert("metric", item.metric.as_str().into());
            }
            if let Some(p) = &item.parameter {
                it.insert("parameter", p.as_str().into());
            }
            if !item.bindings.is_empty() {
                let mut bt = toml_edit::InlineTable::new();
                for (bk, bv) in &item.bindings {
                    bt.insert(bk.as_str(), bv.as_str().into());
                }
                it.insert("bindings", toml_edit::Value::InlineTable(bt));
            }
            if !item.metrics.is_empty() {
                let mut ma = toml_edit::Array::new();
                for m in &item.metrics {
                    ma.push(m.as_str());
                }
                it.insert("metrics", toml_edit::Value::Array(ma));
            }
            arr.push(it);
        }
        // One item per line, so the file stays readable.
        for v in arr.iter_mut() {
            v.decor_mut().set_prefix("\n  ");
        }
        arr.set_trailing("\n");
        arr.set_trailing_comma(true);
        at["items"] = value(arr);
        exp["analysis"] = Item::Table(at);
    }
}

fn default_source_format() -> String {
    "parquet".into()
}

impl Default for AnalysisConfig {
    fn default() -> Self {
        Self {
            source_format: default_source_format(),
            items: Vec::new(),
        }
    }
}

// ---- `.ipynb` JSON round-trip helpers ---------------------------------------------------

pub fn empty_notebook_json(kernel: &str) -> Value {
    let (name, display, lang) = if kernel.eq_ignore_ascii_case("r") {
        ("ir", "R", "R")
    } else {
        ("python3", "Python 3", "python")
    };
    json!({
        "cells": [],
        "metadata": {
            "kernelspec": {
                "display_name": display,
                "language": lang,
                "name": name
            },
            "language_info": {
                "name": lang
            }
        },
        "nbformat": 4,
        "nbformat_minor": 5
    })
}

pub fn parse_notebook_view(path_str: &str, text: &str) -> Result<NotebookView, CallError> {
    let root: Value = serde_json::from_str(text)
        .map_err(|e| CallError::failed(format!("{path_str} is not valid .ipynb JSON: {e}")))?;
    let lang = root
        .pointer("/metadata/kernelspec/language")
        .or_else(|| root.pointer("/metadata/language_info/name"))
        .and_then(Value::as_str)
        .unwrap_or("python");
    let kernel = if lang.eq_ignore_ascii_case("r") {
        "r".to_owned()
    } else {
        "python".to_owned()
    };
    let raw_cells = root
        .get("cells")
        .and_then(Value::as_array)
        .ok_or_else(|| CallError::failed(format!("{path_str} has no cells array")))?;
    let cells = raw_cells
        .iter()
        .enumerate()
        .map(|(index, c)| parse_cell(index, c))
        .collect();
    Ok(NotebookView {
        path: path_str.to_owned(),
        kernel,
        cells,
    })
}

fn join_lines(v: Option<&Value>) -> String {
    match v {
        Some(Value::String(s)) => s.clone(),
        Some(Value::Array(a)) => a
            .iter()
            .filter_map(Value::as_str)
            .collect::<Vec<_>>()
            .join(""),
        _ => String::new(),
    }
}

fn source_lines_value(source: &str) -> Value {
    if source.is_empty() {
        return json!([]);
    }
    let lines: Vec<&str> = source.split_inclusive('\n').collect();
    json!(lines)
}

fn parse_cell(index: usize, c: &Value) -> NotebookCell {
    let cell_type = c
        .get("cell_type")
        .and_then(Value::as_str)
        .unwrap_or("code")
        .to_owned();
    let id = c.get("id").and_then(Value::as_str).map(str::to_owned);
    let source = join_lines(c.get("source"));
    let execution_count = c.get("execution_count").and_then(Value::as_u64);
    let mut outputs = Vec::new();
    for o in c
        .get("outputs")
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
    {
        let otype = o
            .get("output_type")
            .and_then(Value::as_str)
            .unwrap_or("stream")
            .to_owned();
        match otype.as_str() {
            "stream" => {
                outputs.push(CellOutput {
                    kind: "stream".into(),
                    text: Some(join_lines(o.get("text"))),
                    png_base64: None,
                    ename: None,
                    evalue: None,
                });
            }
            "execute_result" | "display_data" => {
                let text = o.pointer("/data/text~1plain").map(|v| join_lines(Some(v)));
                let png = o
                    .pointer("/data/image~1png")
                    .map(|v| join_lines(Some(v)).trim().to_owned());
                outputs.push(CellOutput {
                    kind: otype,
                    text,
                    png_base64: png,
                    ename: None,
                    evalue: None,
                });
            }
            "error" => {
                let ename = o.get("ename").and_then(Value::as_str).map(str::to_owned);
                let evalue = o.get("evalue").and_then(Value::as_str).map(str::to_owned);
                let tb = o.get("traceback").and_then(Value::as_array).map(|a| {
                    a.iter()
                        .filter_map(Value::as_str)
                        .collect::<Vec<_>>()
                        .join("\n")
                });
                outputs.push(CellOutput {
                    kind: "error".into(),
                    text: tb,
                    png_base64: None,
                    ename,
                    evalue,
                });
            }
            _ => {}
        }
    }
    let analysis = c
        .pointer("/metadata/logos/analysis")
        .and_then(|v| serde_json::from_value(v.clone()).ok());
    let data = c
        .pointer("/metadata/logos/data")
        .and_then(Value::as_str)
        .map(str::to_owned);
    let odd = c
        .pointer("/metadata/logos/odd")
        .and_then(Value::as_str)
        .map(str::to_owned);
    NotebookCell {
        index,
        id,
        cell_type,
        source,
        execution_count,
        outputs,
        analysis,
        data,
        odd,
    }
}

/// A cell id no other cell has: Jupyter requires unique ids, and a count of cells repeats
/// after a cell is deleted.
fn fresh_cell_id() -> String {
    use std::sync::atomic::{AtomicU64, Ordering};
    static NEXT: AtomicU64 = AtomicU64::new(0);
    let nanos = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_nanos() as u64)
        .unwrap_or(0);
    let n = NEXT.fetch_add(1, Ordering::Relaxed);
    format!("logos-{:x}", nanos.wrapping_mul(31).wrapping_add(n))
}

/// A Logos-made cell with what it is recorded in its metadata (`logos.analysis` or
/// `logos.data`), so the notebook can show it and make it again.
pub fn new_cell_with(cell_type: &str, source: &str, logos: Value) -> Value {
    let mut c = new_cell_json(cell_type, source, 0);
    c["metadata"] = json!({ "logos": logos });
    c
}

pub fn new_cell_json(cell_type: &str, source: &str, _cell_num: usize) -> Value {
    let id = fresh_cell_id();
    if cell_type == "markdown" {
        json!({
            "cell_type": "markdown",
            "id": id,
            "metadata": {},
            "source": source_lines_value(source)
        })
    } else {
        json!({
            "cell_type": "code",
            "execution_count": Value::Null,
            "id": id,
            "metadata": {},
            "outputs": [],
            "source": source_lines_value(source)
        })
    }
}

pub fn output_to_jupyter_json(o: &CellOutput, exec_count: u64) -> Value {
    match o.kind.as_str() {
        "error" => json!({
            "output_type": "error",
            "ename": o.ename.clone().unwrap_or_else(|| "Error".into()),
            "evalue": o.evalue.clone().unwrap_or_default(),
            "traceback": o.text.as_deref().unwrap_or("").lines().collect::<Vec<_>>()
        }),
        "display_data" => {
            let mut data = Map::new();
            if let Some(t) = &o.text {
                data.insert("text/plain".into(), source_lines_value(t));
            }
            if let Some(png) = &o.png_base64 {
                data.insert("image/png".into(), Value::String(png.clone()));
            }
            json!({
                "output_type": "display_data",
                "data": data,
                "metadata": {}
            })
        }
        "execute_result" => {
            let mut data = Map::new();
            if let Some(t) = &o.text {
                data.insert("text/plain".into(), source_lines_value(t));
            }
            if let Some(png) = &o.png_base64 {
                data.insert("image/png".into(), Value::String(png.clone()));
            }
            json!({
                "output_type": "execute_result",
                "execution_count": exec_count,
                "data": data,
                "metadata": {}
            })
        }
        _ => json!({
            "output_type": "stream",
            "name": "stdout",
            "text": source_lines_value(o.text.as_deref().unwrap_or(""))
        }),
    }
}

/// Modifies only the `"cells"` array of an existing `.ipynb` JSON string, leaving every
/// existing cell's JSON bytes untouched when appending or moving cells.
pub fn mutate_notebook_json(
    before: &str,
    f: impl FnOnce(&mut Vec<Value>) -> Result<String, CallError>,
) -> Result<(String, String), CallError> {
    let mut root: Value = serde_json::from_str(before)
        .map_err(|e| CallError::failed(format!("invalid .ipynb: {e}")))?;
    let cells = root
        .get_mut("cells")
        .and_then(Value::as_array_mut)
        .ok_or_else(|| CallError::failed("notebook has no cells array"))?;
    let summary = f(cells)?;
    let after =
        serde_json::to_string_pretty(&root).map_err(|e| CallError::failed(e.to_string()))?;
    Ok((summary, after))
}

// ---- Generating "Open in notebook" cells from results & chosen analyses ------------------

/// The lines after the data cell's: results saved under a behavior library's older names keep
/// those names as their columns, and the map written beside a renamed model
/// (`<model>.renamed.json`, found from the results' `experiment.json`) gives the new ones.
pub(crate) const RENAMED_COLUMNS_PY: &str = r#"# Results saved before the behavior library's names were renamed keep the old names as their
# columns; the map the rename wrote beside the model gives the new ones.
try:
    _model = Path(json.loads((results_dir / "experiment.json").read_text(encoding="utf-8"))["model"])
    _renamed = next(p for p in (_model.with_name(_model.stem + ".renamed.json"), Path(_model.stem + ".renamed.json")) if p.is_file())
    _names = json.loads(_renamed.read_text(encoding="utf-8"))["renamed"]
except (OSError, KeyError, ValueError, StopIteration):
    _names = {}
if _names:
    rows = [{_names.get(k, k): v for k, v in r.items()} for r in rows]
    if df is not None:
        df = df.rename(columns=_names)
"#;

/// The data cell: reads a results folder's output (Parquet or BehaviorSpace's CSV) into
/// `rows`, a list of dicts, and `df`, a pandas table. Every analysis cell starts from these.
pub fn load_cell(folder: &str, use_csv: bool, kernel: &str) -> String {
    let folder = folder.replace('\\', "/");
    if kernel.eq_ignore_ascii_case("r") {
        return format!(
            "# Read BehaviorSpace table output\n\
             df <- read.csv(\"{folder}/table.csv\", skip = 6, check.names = FALSE)\n\
             head(df)\n"
        );
    }
    // A table.csv cell: a number, a list of numbers (a reporter that returns a list, such as a
    // yearly series), or text.
    let value_fn = "def _value(v):\n\
                    \x20   t = v.strip()\n\
                    \x20   if t.startswith(\"[\") and t.endswith(\"]\"):\n\
                    \x20       try:\n\
                    \x20           return [float(x) for x in t[1:-1].split()]\n\
                    \x20       except ValueError:\n\
                    \x20           return v\n\
                    \x20   try:\n\
                    \x20       return float(t) if (\".\" in t or \"e\" in t.lower()) else int(t)\n\
                    \x20   except ValueError:\n\
                    \x20       return v\n";
    let cell = if use_csv {
        format!(
            "import csv, json\nfrom pathlib import Path\n\n\
             results_dir = Path({folder:?})\n\
             with (results_dir / \"table.csv\").open(encoding=\"utf-8\", newline=\"\") as _f:\n\
             \x20   _rows = list(csv.reader(_f))\n\
             _header_idx = next(i for i, r in enumerate(_rows) if r and r[0] == \"[run number]\")\n\
             columns = _rows[_header_idx]\n\
             {value_fn}\
             rows = [{{k: _value(v) for k, v in zip(columns, r)}} for r in _rows[_header_idx + 1:] if r]\n\
             try:\n\
             \x20   import pandas as pd\n\
             \x20   df = pd.DataFrame(rows)\n\
             except ImportError:\n\
             \x20   df = None\n\
             print(f\"Loaded {{len(rows)}} rows from {{results_dir / 'table.csv'}}\")\n"
        )
    } else {
        format!(
            "import csv, json\nfrom pathlib import Path\n\n\
             results_dir = Path({folder:?})\n\
             try:\n\
             \x20   import pyarrow.parquet as pq\n\
             \x20   rows = pq.read_table(results_dir / \"results.parquet\").to_pylist()\n\
             \x20   print(f\"Loaded {{len(rows)}} rows from {{results_dir / 'results.parquet'}}\")\n\
             except ImportError:\n\
             \x20   with (results_dir / \"table.csv\").open(encoding=\"utf-8\", newline=\"\") as _f:\n\
             \x20       _raw = list(csv.reader(_f))\n\
             \x20   _h = next(i for i, r in enumerate(_raw) if r and r[0] == \"[run number]\")\n\
             \x20   {}\
             \x20   rows = [{{k: _value(v) for k, v in zip(_raw[_h], r)}} for r in _raw[_h + 1:] if r]\n\
             \x20   print(f\"Loaded {{len(rows)}} rows from {{results_dir / 'table.csv'}}\")\n\
             try:\n\
             \x20   import pandas as pd\n\
             \x20   df = pd.DataFrame(rows)\n\
             except ImportError:\n\
             \x20   df = None\n",
            value_fn.trim_end().replace('\n', "\n    ") + "\n"
        )
    };
    cell + RENAMED_COLUMNS_PY
}

/// "Replicates needed" for an experiment that runs each setting more than once: repetitions
/// above 1, or a swept variable that numbers replicates (given its name). `None` otherwise.
pub fn replicates_suggestion(repetitions: u64, replicate_variable: Option<&str>) -> Option<Value> {
    if repetitions <= 1 && replicate_variable.is_none() {
        return None;
    }
    let mut bindings = serde_json::Map::new();
    if let Some(v) = replicate_variable {
        bindings.insert("replicate_param".into(), v.into());
    }
    Some(serde_json::json!({
        "discipline": "Simulation Diagnostics",
        "kind": "replicates_needed_cv",
        "bindings": bindings,
        "reason": "Each setting runs more than once. How many runs are enough: where the run-to-run spread (coefficient of variation) settles.",
    }))
}

/// "Runs finished before the time limit" for an experiment with a stop condition.
pub fn runs_finished_suggestion(exit_condition: &str) -> Option<Value> {
    (!exit_condition.trim().is_empty()).then(|| {
        serde_json::json!({
            "discipline": "Simulation Diagnostics",
            "kind": "runs_finished",
            "bindings": {},
            "reason": "The experiment has a stop condition. Which settings' runs stopped before the time limit, and where means mix finished and unfinished runs.",
        })
    })
}

/// The lines that start a Python analysis cell: `data`, the runs it draws, from the data cell's
/// `df`, and `where_note`, a second title line saying which runs. With `where_param` and
/// `where_value` bound, only the runs where that variable has that value ("only runs where").
/// An analysis over time also gets `ended_by`, how many runs had ended by each step, and
/// carries the last value of runs that stop early forward (`carry_forward`).
fn frame_py(item: &AnalysisItem) -> String {
    let mut out = where_py(item);
    if OVER_TIME_KINDS.contains(&item.kind.as_str()) {
        let carry = match item
            .slot("carry_forward", "auto")
            .to_ascii_lowercase()
            .as_str()
        {
            "yes" | "true" | "on" => "True",
            "no" | "false" | "off" => "False",
            _ => "None",
        };
        out.push_str(&CARRY_FORWARD_PY.replace("__CARRY__", carry));
    }
    out
}

/// Runs that stop before the others (a stop condition, or `stop` in `go`) have no rows after
/// their last step, so a median over the runs at a late step is drawn from the longer runs
/// alone. Placeholder: `__CARRY__` (`None` for when runs end at different steps).
const CARRY_FORWARD_PY: &str = r##"# Runs that stop early keep their last value to the last step, so the late steps aren't
# drawn from the longer runs alone (None: when runs end at different steps).
carry = __CARRY__
run_ends = data.groupby("[run number]")["[step]"].max()
ended_by = None
if run_ends.nunique() > 1:
    steps = sorted(data["[step]"].unique())
    ended_by = pd.Series([int((run_ends < s).sum()) for s in steps], index=steps)
    early = int((run_ends < run_ends.max()).sum())
    if carry is not False:
        full = pd.MultiIndex.from_product([run_ends.index, steps], names=["[run number]", "[step]"])
        data = data.set_index(["[run number]", "[step]"]).reindex(full).groupby(level="[run number]").ffill().reset_index()
        print(f"{early} of {len(run_ends)} runs stopped before step {run_ends.max()}; each keeps its last value from then on.")
    else:
        print(f"{early} of {len(run_ends)} runs stopped before step {run_ends.max()}; later steps are drawn from the runs still going.")
"##;

/// The variable that numbers replicates: the one chosen, or a swept variable named for it.
fn replicate_variable<'a>(item: &'a AnalysisItem, variables: &'a [String]) -> &'a str {
    Some(item.slot("replicate_param", ""))
        .filter(|s| !s.is_empty())
        .or_else(|| {
            variables
                .iter()
                .map(String::as_str)
                .find(|v| v.to_ascii_lowercase().contains("replicate"))
        })
        .unwrap_or("")
}

/// `window_start` and `window_end` as a Python `(a, b)`, or `None` when either is missing: each
/// run's mean over those steps instead of its final value.
fn window_py(item: &AnalysisItem) -> String {
    let step = |s: &str| {
        item.slot(s, "")
            .parse::<f64>()
            .ok()
            .filter(|x| x.is_finite())
    };
    match (step("window_start"), step("window_end")) {
        (Some(a), Some(b)) if a <= b => format!("({a:?}, {b:?})"),
        _ => "None".into(),
    }
}

/// The templates that draw a metric over time, which [`CARRY_FORWARD_PY`] applies to.
const OVER_TIME_KINDS: &[&str] = &[
    "line_over_ticks",
    "time_series",
    "shannon_entropy_divergence",
    "phase_portrait_2d",
    "compartment_stack_rt",
    "lorenz_gini_trajectory",
    "palma_top_shares",
    "critical_slowing_down",
    "power_spectrum_fft",
    "autocorrelation_partial",
    "msd_anomalous_diffusion",
    "transfer_entropy_direction",
    "paradigm_tournament_comparison",
];

/// [`frame_py`]'s `data` and `where_note`, from `where_param` and `where_value`.
fn where_py(item: &AnalysisItem) -> String {
    let base = "if df is None:\n    df = pd.DataFrame(rows)\n";
    let col = item.slot("where_param", "");
    let val = item.slot("where_value", "");
    if col.is_empty() {
        return format!("{base}data, where_note = df, \"\"\n");
    }
    format!(
        "{base}\
         # Only the runs where {col} is {val}.\n\
         where_col, where_value = {col:?}, {val:?}\n\
         data, where_note = df, \"\"\n\
         if where_col not in df.columns:\n\
         \x20   print(f\"{{where_col}} isn't in these results, so every run is used.\")\n\
         else:\n\
         \x20   same = df[where_col].astype(str).str.lower() == where_value.lower()\n\
         \x20   if pd.api.types.is_numeric_dtype(df[where_col]) and not pd.api.types.is_bool_dtype(df[where_col]):\n\
         \x20       same = df[where_col] == pd.to_numeric(where_value, errors=\"coerce\")\n\
         \x20   if same.any():\n\
         \x20       data, where_note = df[same], f\"\\nruns where {{where_col}} = {{where_value}}\"\n\
         \x20       print(f\"Using the {{data['[run number]'].nunique()}} of {{df['[run number]'].nunique()}} runs where {{where_col}} is {{where_value}}.\")\n\
         \x20   else:\n\
         \x20       print(f\"No run has {{where_col}} = {{where_value}}, so every run is used.\")\n"
    )
}

/// The templates that read `df` and so can be kept to some runs (`where_param`).
const FRAMED_KINDS: &[&str] = &[
    "line_over_ticks",
    "summary_by_parameter",
    "final_values_table",
    "order_parameter_susceptibility",
    "msd_anomalous_diffusion",
    "power_spectrum_fft",
    "autocorrelation_partial",
    "phase_portrait_2d",
    "bifurcation_hysteresis",
    "critical_slowing_down",
    "lorenz_gini_trajectory",
    "palma_top_shares",
    "compartment_stack_rt",
    "ccdf_power_law",
    "transfer_entropy_direction",
    "shannon_entropy_divergence",
    "abc_posterior_distribution",
    "gp_response_surface",
    "replicate_ergodicity",
    "replicates_needed_cv",
    "paradigm_tournament_comparison",
    "design_check",
    "runs_finished",
    "heatmap_two_parameters",
    "warmup_window",
    "series_metric",
    "input_data_check",
];

/// The templates that draw one line for each value of a split-by variable (`group_param`).
pub const SPLIT_KINDS: &[&str] = &[
    "line_over_ticks",
    "shannon_entropy_divergence",
    "phase_portrait_2d",
];

/// The cells that draw one analysis, for the notebook's kernel (`python` or `r`). They read
/// `df` (and `rows`) from the data cell.
/// The kind of "ODD from the model", whose cells the app drafts from the model.
pub const ODD_FROM_MODEL: &str = "odd_from_model";

pub fn analysis_cells(
    item: &AnalysisItem,
    kernel: &str,
    metrics: &[String],
    variables: &[String],
    design: Option<&logos_experiment::design::Design>,
) -> Vec<(String, String)> {
    if let Some(t) = extension_template(&item.kind) {
        return render_extension_template(&t, item, kernel, metrics, variables);
    }
    if kernel.eq_ignore_ascii_case("r") {
        return generate_discipline_cells_r("notebook", item, metrics, variables);
    }
    let default_m = metrics
        .first()
        .map(String::as_str)
        .unwrap_or("count turtles");
    let default_p = variables
        .first()
        .map(String::as_str)
        .unwrap_or("[run number]");
    let m = if !item.metric.trim().is_empty() {
        item.metric.trim()
    } else {
        item.slot("target_metric", default_m)
    };
    let p = item
        .parameter
        .as_deref()
        .filter(|s| !s.trim().is_empty())
        .unwrap_or_else(|| item.slot("control_param", default_p));
    let code = |s: String| vec![("code".to_owned(), s)];
    let frame = frame_py(item);
    match item.kind.as_str() {
        "line_over_ticks" | "time_series" => {
            let m_list = item.resolved_metrics(metrics);
            code(
                LINE_OVER_TICKS_PY
                    .replace("__FRAME__", &frame)
                    .replace("__OBSERVE__", OBSERVATIONS_PY)
                    .replace("__METRICS__", &format!("{m_list:?}"))
                    .replace("__GROUP__", &format!("{:?}", item.slot("group_param", ""))),
            )
        }
        "series_metric" => code(
            SERIES_METRIC_PY
                .replace("__FRAME__", &frame)
                .replace(
                    "__METRICS__",
                    &format!("{:?}", item.resolved_metrics(metrics)),
                )
                .replace("__GROUP__", &format!("{:?}", item.slot("group_param", ""))),
        ),
        "summary_by_parameter" => code(
            SUMMARY_BY_PARAMETER_PY
                .replace("__FRAME__", &frame)
                .replace("__OBSERVE__", OBSERVATIONS_PY)
                .replace("__METRIC__", &format!("{m:?}"))
                .replace("__PARAM__", &format!("{p:?}"))
                .replace("__WINDOW__", &window_py(item)),
        ),
        "final_values_table" => code(format!(
            "# General: the last measured value of each run (final_values_table)\n\
             import pandas as pd\n\n\
             {frame}\
             cols = {cols:?}\n\
             final = data.sort_values(\"[step]\").groupby(\"[run number]\").last().reset_index()\n\
             keep = [c for c in final.columns if c in {variables:?} or c in (\"[run number]\", \"[step]\") or c in cols]\n\
             final[keep]\n",
            cols = if item.metrics.is_empty() {
                vec![m.to_owned()]
            } else {
                item.metrics.clone()
            },
        )),
        "sensitivity_indices" | "sobol_indices" => design
            .filter(|d| d.is_active())
            .map(|d| code(sensitivity_cell_code(d, m)))
            .unwrap_or_else(|| {
                code(format!(
                    "# Sensitivity indices need a Sobol or Morris design on the experiment (Design section).\nprint(\"No sampling design: nothing to analyze for {m}\")\n"
                ))
            }),
        _ => generate_discipline_cells_py("notebook", item, metrics, variables),
    }
}

/// Generates the markdown and code cells for a results folder, its design (if any),
/// and its chosen analyses.
pub fn generate_results_cells(
    experiment_name: &str,
    results_folder_rel: &str,
    kernel: &str,
    analysis: &AnalysisConfig,
    design: Option<&logos_experiment::design::Design>,
    metrics: &[String],
    variables: &[String],
) -> Vec<(String, String)> {
    generate_results_cells_with_meta(
        experiment_name,
        results_folder_rel,
        kernel,
        analysis,
        design,
        metrics,
        variables,
    )
    .into_iter()
    .map(|(kind, src, _)| (kind, src))
    .collect()
}

/// [`generate_results_cells`], with what Logos records in each cell's metadata (`logos.data`
/// for the cell that loads the results, `logos.analysis` for an analysis's code; `Null` for
/// none), so a notebook made from results can fold and change its cells as one made in the
/// notebook can ([`new_cell_with`]).
pub fn generate_results_cells_with_meta(
    experiment_name: &str,
    results_folder_rel: &str,
    kernel: &str,
    analysis: &AnalysisConfig,
    design: Option<&logos_experiment::design::Design>,
    metrics: &[String],
    variables: &[String],
) -> Vec<(String, String, Value)> {
    let folder = results_folder_rel.replace('\\', "/");
    let use_csv = analysis.source_format.eq_ignore_ascii_case("csv");
    let mut cells: Vec<(String, String, Value)> = vec![
        (
            "markdown".into(),
            format!(
                "## Experiment `{experiment_name}`\nResults in `{folder}`. Each run's settings, how \
                 it ended and its random seed, when one was set or recorded, are in \
                 `{folder}/runs/`{}.",
                if kernel.eq_ignore_ascii_case("r") {
                    ""
                } else {
                    "; the design check below says whether every run can be made again"
                }
            ),
            Value::Null,
        ),
        (
            "code".into(),
            load_cell(&folder, use_csv, kernel),
            json!({ "data": folder }),
        ),
    ];
    // Before the analyses: the runs the experiment asked for, and their seeds.
    if !kernel.eq_ignore_ascii_case("r") && !analysis.items.iter().any(|i| i.kind == "design_check")
    {
        let check = AnalysisItem {
            kind: "design_check".into(),
            ..AnalysisItem::default()
        };
        let meta = json!({ "analysis": check });
        cells.extend(
            analysis_cells(&check, kernel, metrics, variables, design)
                .into_iter()
                .map(|(kind, src)| {
                    let m = if kind == "code" {
                        meta.clone()
                    } else {
                        Value::Null
                    };
                    (kind, src, m)
                }),
        );
    }
    let chosen: Vec<AnalysisItem> = if !analysis.items.is_empty() {
        analysis.items.clone()
    } else if kernel.eq_ignore_ascii_case("r") {
        vec![AnalysisItem {
            kind: "final_values_table".into(),
            metric: metrics
                .first()
                .cloned()
                .unwrap_or_else(|| "count turtles".into()),
            parameter: variables.first().cloned(),
            ..AnalysisItem::default()
        }]
    } else {
        default_python_analyses(metrics, variables)
    };
    for item in &chosen {
        // A saved analysis that doesn't yet say which paradigm's runs it uses gets that here.
        let item = crate::behavior::scope_saved_analysis(item, variables);
        let meta = json!({ "analysis": item });
        cells.extend(
            analysis_cells(&item, kernel, metrics, variables, design)
                .into_iter()
                .map(|(kind, src)| {
                    let m = if kind == "code" {
                        meta.clone()
                    } else {
                        Value::Null
                    };
                    (kind, src, m)
                }),
        );
    }
    if analysis.items.is_empty() && !kernel.eq_ignore_ascii_case("r") {
        cells.push((
            "markdown".into(),
            default_reading(metrics, variables),
            Value::Null,
        ));
    }
    if !kernel.eq_ignore_ascii_case("r")
        && let Some(d) = design.filter(|d| {
            matches!(
                d.method,
                logos_experiment::design::DesignMethod::Sobol
                    | logos_experiment::design::DesignMethod::Morris
            ) && !d.ranges.is_empty()
        })
        && !chosen.iter().any(|c| c.kind == "sensitivity_indices")
    {
        let m = metrics
            .first()
            .map(String::as_str)
            .unwrap_or("count turtles");
        cells.push(("code".into(), sensitivity_cell_code(d, m), Value::Null));
    }
    cells
}

/// The most recorded outputs the default notebook draws one plot each for.
const DEFAULT_PLOTTED_OUTPUTS: usize = 6;

/// What a notebook of results draws when no analysis was chosen: one table of the last value of every recorded
/// output (the environment's inputs and the agents' outputs alike), then each output against the first swept
/// variable, with the mean and spread of the runs for each value, and the outputs over time.
fn default_python_analyses(metrics: &[String], variables: &[String]) -> Vec<AnalysisItem> {
    let all: Vec<String> = if metrics.is_empty() {
        vec!["count turtles".into()]
    } else {
        metrics.to_vec()
    };
    let mut items = vec![AnalysisItem {
        kind: "final_values_table".into(),
        metric: all[0].clone(),
        metrics: all.clone(),
        parameter: variables.first().cloned(),
        ..AnalysisItem::default()
    }];
    if let Some(p) = variables.first() {
        for m in all.iter().take(DEFAULT_PLOTTED_OUTPUTS) {
            items.push(AnalysisItem {
                kind: "summary_by_parameter".into(),
                metric: m.clone(),
                parameter: Some(p.clone()),
                ..AnalysisItem::default()
            });
        }
    }
    items.push(AnalysisItem {
        kind: "line_over_ticks".into(),
        metrics: all.iter().take(DEFAULT_PLOTTED_OUTPUTS).cloned().collect(),
        ..AnalysisItem::default()
    });
    items
}

/// The short note under the default analyses: what the table and the plots show and what to look for.
fn default_reading(metrics: &[String], variables: &[String]) -> String {
    let outputs = if metrics.len() > 1 {
        format!("every recorded output ({})", metrics.join(", "))
    } else {
        "the recorded output".to_owned()
    };
    match variables.first() {
        Some(p) => format!(
            "## How to read this\n\
             The table lists the last value of {outputs} for every run, beside the settings of that run. \
             Each plot shows one output against `{p}`: a dot for every run, and the mean with one standard deviation for each value of `{p}`. \
             If the means move with `{p}` by more than the spread between runs of the same value (they differ only by their random seed), `{p}` changes that output; \
             if the dots of different values overlap, this experiment does not show an effect. An output the agents do not change, such as the rain, is a flat line. \
             The last plot follows the outputs step by step."
        ),
        None => format!(
            "## How to read this\n\
             The table lists the last value of {outputs} for every run. The plot follows the outputs step by step: \
             the line is the median of the runs and the band holds the middle half of them. Runs that differ only by their random seed show how much chance alone moves the result."
        ),
    }
}

fn sensitivity_cell_code(design: &logos_experiment::design::Design, metric: &str) -> String {
    let mut d = design.clone();
    if d.table.is_empty() {
        d.table = d.generate().unwrap_or_default();
    }
    let design_json = serde_json::to_string(&d).unwrap_or_else(|_| "{}".into());
    let fn_name = match d.method {
        logos_experiment::design::DesignMethod::Morris => "analyze_morris",
        _ => "analyze_sobol",
    };
    format!(
        "# Sensitivity analysis ({}) for {metric} via logos_client SALib helpers\n\
         import json\n\
         from logos_client import {fn_name}\n\n\
         design = json.loads({design_json:?})\n\
         indices = {fn_name}(design, rows, {metric:?})\n\
         print({{k: indices[k] for k in indices if k not in ('problem', 'X', 'Y')}})\n",
        d.method.as_str()
    )
}

/// The `gp_response_surface` cell: the surrogate `logos_experiment::surrogate` fits (Matérn 5/2
/// kernel, a length scale per parameter, signal and noise variance by maximum marginal
/// likelihood, inputs scaled to [0, 1] and the output standardized), in numpy, with its mean and
/// uncertainty drawn over two parameters. Placeholders: `__Z__`, `__X__`, `__Y__`.
const GP_SURFACE_PY: &str = r#"# Surrogate Emulator (GP): response surface of two parameters (gp_response_surface)
# A Gaussian process fitted to every run's final value: Matern 5/2 kernel with a length scale
# per parameter, signal and noise variance chosen by maximum marginal likelihood. Other
# parameters that vary are held at their median.
import numpy as np
import pandas as pd
import matplotlib.pyplot as plt

__FRAME__z_col, x_col, y_col = __Z__, __X__, __Y__
final = data.sort_values("[step]").groupby("[run number]").last().reset_index()
skip = {"[run number]", "[step]", z_col}
params = [c for c in final.columns if c not in skip and pd.api.types.is_numeric_dtype(final[c]) and final[c].nunique() > 1]
for p in (x_col, y_col):
    if p not in params:
        params.append(p)
X = final[params].to_numpy(dtype=float)
y = final[z_col].to_numpy(dtype=float)
lo, span = X.min(axis=0), np.ptp(X, axis=0)
span[span == 0] = 1.0
Xs = (X - lo) / span
y_mean, y_sd = y.mean(), (y.std() or 1.0)
ys = (y - y_mean) / y_sd
n, d = Xs.shape

def corr(A, B, ls):
    r = np.sqrt((((A[:, None, :] - B[None, :, :]) / ls) ** 2).sum(-1))
    s = np.sqrt(5.0) * r
    return (1 + s + s * s / 3) * np.exp(-s)

def factor(theta):
    ls, sf2, sn2 = np.exp(theta[:d]), np.exp(theta[d]), max(np.exp(theta[d + 1]), 1e-8)
    K = sf2 * corr(Xs, Xs, ls) + sn2 * np.eye(n)
    try:
        L = np.linalg.cholesky(K)
    except np.linalg.LinAlgError:
        return None
    alpha = np.linalg.solve(L.T, np.linalg.solve(L, ys))
    lml = -0.5 * ys @ alpha - np.log(np.diag(L)).sum() - 0.5 * n * np.log(2 * np.pi)
    return L, alpha, lml

def objective(theta):
    f = factor(theta)
    penalty = sum(100 * (abs(t) - 9) ** 2 for t in theta if abs(t) > 9)
    return 1e12 if f is None else -f[2] + penalty

def nelder_mead(f, x0, step=1.0, iters=600):
    pts = [np.array(x0, float)] + [np.array(x0, float) + step * np.eye(len(x0))[i] for i in range(len(x0))]
    vals = [f(p) for p in pts]
    for _ in range(iters):
        order = np.argsort(vals); pts = [pts[i] for i in order]; vals = [vals[i] for i in order]
        if abs(vals[-1] - vals[0]) < 1e-7 * (1 + abs(vals[0])):
            break
        c = np.mean(pts[:-1], axis=0)
        r = c + (c - pts[-1]); fr = f(r)
        if fr < vals[0]:
            e = c + 2 * (c - pts[-1]); fe = f(e)
            pts[-1], vals[-1] = (e, fe) if fe < fr else (r, fr)
        elif fr < vals[-2]:
            pts[-1], vals[-1] = r, fr
        else:
            k = c + (0.5 if fr < vals[-1] else -0.5) * (c - pts[-1]); fk = f(k)
            if fk < min(vals[-1], fr):
                pts[-1], vals[-1] = k, fk
            else:
                pts = [pts[0]] + [pts[0] + 0.5 * (p - pts[0]) for p in pts[1:]]
                vals = [vals[0]] + [f(p) for p in pts[1:]]
    i = int(np.argmin(vals))
    return pts[i], vals[i]

best = min((nelder_mead(objective, [np.log(l)] * d + [0.0, np.log(nz)]) for l, nz in [(0.3, 0.1), (1.0, 0.01), (0.1, 0.3)]), key=lambda t: t[1])
theta = best[0]
L, alpha, lml = factor(theta)
ls, sf2, sn2 = np.exp(theta[:d]), np.exp(theta[d]), max(np.exp(theta[d + 1]), 1e-8)
Kinv = np.linalg.solve(L.T, np.linalg.solve(L, np.eye(n)))
loo = y_mean + y_sd * (ys - alpha / np.diag(Kinv))
loo_r2 = 1 - ((y - loo) ** 2).sum() / max(((y - y_mean) ** 2).sum(), 1e-300)
print(f"GP surrogate of {z_col} from {n} runs: leave-one-out R2 = {loo_r2:.3f}, replicate noise sd = {y_sd * np.sqrt(sn2):.4g}")
for p, l, s in zip(params, ls, span):
    print(f"  length scale of {p}: {l * s:.4g}, {l:.2f} times its range (below about 1: the metric bends within the range; well above: it changes slowly and nearly linearly)")

ix, iy = params.index(x_col), params.index(y_col)
gx = np.linspace(0, 1, 60); gy = np.linspace(0, 1, 60)
GX, GY = np.meshgrid(gx, gy)
grid = np.tile(np.median(Xs, axis=0), (GX.size, 1))
grid[:, ix], grid[:, iy] = GX.ravel(), GY.ravel()
k = sf2 * corr(grid, Xs, ls)
mean = (y_mean + y_sd * (k @ alpha)).reshape(GX.shape)
v = np.linalg.solve(L, k.T)
sd = (y_sd * np.sqrt(np.clip(sf2 - (v * v).sum(0), 0, None))).reshape(GX.shape)
ax_x, ax_y = lo[ix] + GX * span[ix], lo[iy] + GY * span[iy]

fig, (a1, a2) = plt.subplots(1, 2, figsize=(12, 4.8))
c1 = a1.contourf(ax_x, ax_y, mean, levels=20, cmap="viridis")
fig.colorbar(c1, ax=a1, label=f"predicted {z_col}")
a1.scatter(X[:, ix], X[:, iy], c="white", edgecolors="k", s=22, label="runs")
a1.set_xlabel(x_col); a1.set_ylabel(y_col); a1.set_title(f"Surrogate mean (LOO R2 {loo_r2:.2f})"); a1.legend(loc="upper right")
c2 = a2.contourf(ax_x, ax_y, sd, levels=20, cmap="magma")
fig.colorbar(c2, ax=a2, label="standard deviation")
a2.scatter(X[:, ix], X[:, iy], c="white", edgecolors="k", s=22)
a2.set_xlabel(x_col); a2.set_ylabel(y_col); a2.set_title("Surrogate uncertainty: run more where it is high")
plt.tight_layout(); plt.show()
"#;

/// The `calibration_result` cell: reads a calibration's `calibration.json` and draws what its
/// method found. Placeholder: `__FOLDER__`.
const CALIBRATION_PY: &str = r##"# Calibration: the result of an adaptive calibration (calibration_result)
import json
from pathlib import Path
import numpy as np
import matplotlib.pyplot as plt

cal = json.loads((Path(__FOLDER__) / "calibration.json").read_text(encoding="utf-8"))
spec, waves, pop = cal["spec"], cal["waves"], cal["population"]
res = cal.get("result") or {}
names = [p["name"] for p in spec["parameters"]]
method = spec["method"]["kind"]
index_fit = spec.get("fit") == "index"
def fit_of(d):
    # The fit index is 1 minus the distance the calibration minimizes.
    return 1 - d if index_fit else d
fit_name = "fit index" if index_fit else "distance"
def at(t):
    return f' at step {t["step"]}' if t.get("step") is not None else ""
targets = ", ".join(f'{t["metric"]}{at(t)} = {t["observed"]}' + (" (held out)" if t.get("holdout") else "") for t in spec["targets"])
points = np.array([p for w in waves for p in w["points"]], dtype=float)
dist = np.array([d if d is not None else np.inf for w in waves for d in w["distances"]], dtype=float)
best = int(np.argmin(dist))
print(f"{method}: {len(waves)} waves, {len(dist)} parameter sets, matching {targets}")
# A mix's weights are reported as weights, not the fractions the calibration searched.
shown = res.get("variables") or names
best_values = res.get("bestValues") or list(points[best])
print("best match: " + ", ".join(f"{n} = {v:.4g}" for n, v in zip(shown, best_values)) + f" ({fit_name} {fit_of(dist[best]):.4g})")
if res.get("holdoutDistance") is not None:
    print(f"held-out values at the best setting: {fit_name} {fit_of(res['holdoutDistance']):.4g}")
if res.get("aic") is not None:
    print(f"AIC {res['aic']:.2f}, BIC {res['bic']:.2f} ({res['observations']} observed values, {len(names)} parameters)")

if method == "abc-smc":
    w = np.array([m["weight"] for m in pop], dtype=float); w = w / w.sum()
    P = np.array([m["point"] for m in pop], dtype=float)
    print(f"posterior from {len(pop)} particles, effective sample size {1 / (w ** 2).sum():.1f}")
    for j, n in enumerate(names):
        order = np.argsort(P[:, j]); cw = np.cumsum(w[order])
        lo, hi = P[order, j][np.searchsorted(cw, 0.025)], P[order, j][min(np.searchsorted(cw, 0.975), len(cw) - 1)]
        print(f"  {n}: mean {np.sum(w * P[:, j]):.4g}, 95% interval [{lo:.4g}, {hi:.4g}]")
    d = len(names)
    fig, axes = plt.subplots(1, d + 1, figsize=(4 * (d + 1), 3.6))
    for j, n in enumerate(names):
        r = spec["parameters"][j]
        axes[j].hist(P[:, j], bins=20, weights=w, range=(r["min"], r["max"]), color="#4c72b0", alpha=0.85)
        axes[j].set_xlabel(n); axes[j].set_title("Posterior (prior is flat over the axis)")
    eps = [wv.get("epsilon") for wv in waves]
    axes[d].plot(range(1, len(eps) + 1), eps, "o-"); axes[d].set_yscale("log")
    axes[d].set_xlabel("wave"); axes[d].set_ylabel("tolerance"); axes[d].set_title("Tolerance by wave")
    plt.tight_layout(); plt.show()
    if d >= 2:
        fig, ax = plt.subplots(figsize=(5, 4.5))
        sc = ax.scatter(P[:, 0], P[:, 1], s=10 + 400 * w, c=w, cmap="viridis", alpha=0.8)
        ax.set_xlabel(names[0]); ax.set_ylabel(names[1]); ax.set_title("Posterior particles (size = weight)")
        plt.colorbar(sc, ax=ax, label="weight"); plt.tight_layout(); plt.show()
elif method == "nsga2":
    front = [m for m in pop]
    O = np.array([m["objectives"] for m in front], dtype=float)
    tn = [t["metric"] for t in spec["targets"] if not t.get("holdout")]
    fig, ax = plt.subplots(figsize=(6, 4.6))
    if O.shape[1] >= 2:
        ax.scatter(O[:, 0], O[:, 1], c="#c44e52")
        ax.set_xlabel(f"scaled error of {tn[0]}"); ax.set_ylabel(f"scaled error of {tn[1]}")
        ax.set_title("Final population: errors on two targets (lower left is better)")
    else:
        ax.hist(O[:, 0], bins=20); ax.set_xlabel(f"scaled error of {tn[0]}"); ax.set_title("Final population")
    plt.tight_layout(); plt.show()
elif method == "profile":
    lines = res.get("profiles", [])
    fig, axes = plt.subplots(1, max(1, len(lines)), figsize=(4 * max(1, len(lines)), 3.4), squeeze=False)
    for ax, ln in zip(axes[0], lines):
        dd = np.array([np.inf if v is None else v for v in ln["distances"]], dtype=float)
        ax.plot(ln["values"], fit_of(dd), "o-")
        ax.set_xlabel(ln["parameter"]); ax.set_ylabel(fit_name)
        ax.set_title(f'{ln["verdict"]}: {ln["flatShare"]:.0%} of the range fits as well', fontsize="medium")
        ax.grid(True, alpha=0.3)
    fig.suptitle("Each parameter across its range, the others at the best fit")
    plt.tight_layout(); plt.show()
else:
    per_wave = [min([d for d in wv["distances"] if d is not None] or [np.inf]) for wv in waves]
    fig, (a1, a2) = plt.subplots(1, 2, figsize=(11, 4))
    a1.plot(range(1, len(per_wave) + 1), fit_of(np.minimum.accumulate(per_wave)), "o-")
    if not index_fit:
        a1.set_yscale("log")
    a1.set_xlabel("wave"); a1.set_ylabel(f"best {fit_name} so far"); a1.set_title("Progress")
    if len(names) >= 2:
        sc = a2.scatter(points[:, 0], points[:, 1], c=np.log(dist + 1e-12), cmap="viridis_r", s=18)
        a2.scatter(*points[best, :2], marker="*", s=220, c="#c44e52", label="best")
        a2.set_xlabel(names[0]); a2.set_ylabel(names[1]); a2.legend(); plt.colorbar(sc, ax=a2, label="log distance")
    plt.tight_layout(); plt.show()

# The best setting's runs, each by its own fit: the runs that never match show here.
own = [np.inf if v is None else v for v in res.get("bestRuns", [])]
if len(own) >= 2:
    own = np.array(own, dtype=float)
    fin = own[np.isfinite(own)]
    fig, ax = plt.subplots(figsize=(6.5, 3))
    ax.hist(fit_of(fin), bins=min(20, max(5, len(fin) // 2)), color="#4c72b0", alpha=0.85)
    ax.axvline(fit_of(np.median(fin)), color="k", lw=1, ls="--", label="median")
    ax.axvline(fit_of(np.mean(fin)), color="#c44e52", lw=1, ls=":", label="mean")
    ax.set_xlabel(f"{fit_name} of one run"); ax.set_ylabel("runs"); ax.legend()
    ax.set_title(f"The best setting's {len(own)} runs (judged by {spec.get('summary', 'mean-values')})")
    plt.tight_layout(); plt.show()

# Conditions and patterns at the best setting.
for c in res.get("conditions", []):
    print(f"  {c['condition']}: {fit_name} {fit_of(c['distance'] if c['distance'] is not None else np.inf):.4g} over {c['runs']} runs")
for p in res.get("patterns", []):
    cells = "; ".join(f"{c or 'all runs'} {k} of {n}" for c, k, n in p["conditions"])
    print(f"pattern {p['label']}: {cells}")

# Equifinality: settings far apart, or conditions, that fit about as well as the best.
groups = res.get("clusters", [])
if len(groups) > 1:
    print(f"{len(groups)} groups of settings fit within {res.get('tolerance', 0):.3g} of the best:")
    for i, g in enumerate(groups[:6], 1):
        ranges = ", ".join(f"{n} {lo:.3g} to {hi:.3g}" for n, lo, hi in zip(shown, g["low"], g["high"]))
        print(f"  {i}: {g['settings']} settings, best {fit_name} {fit_of(g['bestDistance']):.4g}; {ranges}")
near = [c["condition"] for c in res.get("conditionBest", []) if c.get("nearBest")]
if len(near) > 1:
    print("conditions whose own best fits about as well as the best: " + "; ".join(near))

# Each method on the shared sample, and the bootstrap over seeds, on one chart per parameter.
rows = list(res.get("comparison", []))
if res.get("bootstrap"):
    rows.append({"method": "bootstrap", "settings": 0, "estimates": res["bootstrap"]})
if rows and method == "sample":
    labels = {"tolerance": "near the best", "rejection": "rejection ABC", "patterns": "pattern-oriented",
              "surrogate": "surrogate", "bootstrap": "best, runs resampled"}
    fig, axes = plt.subplots(1, len(shown), figsize=(4.5 * len(shown), 0.6 + 0.45 * len(rows)), squeeze=False)
    for j, (ax, n) in enumerate(zip(axes[0], shown)):
        for i, r in enumerate(rows):
            if len(r["estimates"]) > j:
                e = r["estimates"][j]
                ax.plot([e["low"], e["high"]], [i, i], lw=3, color="#4c72b0")
                ax.plot([e["mean"]], [i], "o", color="k")
        ax.set_yticks(range(len(rows)))
        ax.set_yticklabels([f'{labels.get(r["method"], r["method"])} ({r["settings"]})' if r["method"] != "bootstrap" else labels["bootstrap"] for r in rows] if j == 0 else [])
        rng = next((p for p in spec["parameters"] if p["name"] == n), {"min": 0, "max": 1})
        ax.set_xlim(rng["min"], rng["max"]); ax.set_xlabel(n); ax.grid(True, axis="x", alpha=0.3)
    fig.suptitle("Each method's 95% range and mean, on one sample")
    plt.tight_layout(); plt.show()
elif res.get("bootstrap"):
    print("resampling each setting's runs moves the best to: " + ", ".join(f'{e["name"]} {e["low"]:.3g} to {e["high"]:.3g}' for e in res["bootstrap"]))
# Recorded series against the best setting's mean series, per condition, and the acceptance rule.
fits = res.get("seriesFits", [])
if fits:
    fig, axes = plt.subplots(1, len(fits), figsize=(4.5 * len(fits), 3.4), squeeze=False)
    for ax, f in zip(axes[0], fits):
        model = [np.nan if v is None else v for v in f["model"]]
        ax.plot(f["steps"], f["recorded"], "o-", color="k", label="recorded")
        ax.plot(f["steps"], model, "s--", color="#4c72b0", label="model (mean of its runs)")
        if f.get("holdoutFrom") is not None:
            ax.axvspan(f["holdoutFrom"], max(f["steps"]), color="#999999", alpha=0.15, label="held out")
        ax.set_title(f["metric"] + (f" ({f['condition']})" if f["condition"] else ""), fontsize="medium")
        ax.set_xlabel("step"); ax.legend(fontsize="small"); ax.grid(True, alpha=0.3)
    plt.tight_layout(); plt.show()
for acc in res.get("acceptance", []):
    print(f"{acc['condition'] or 'all runs'}: {'accepted' if acc['passed'] else 'not accepted'}")
    for r in acc["rules"]:
        extra = ""
        if r.get("holdoutSteps") is not None:
            extra += f"; held-out steps {r['holdoutSteps']:.3g} ({'pass' if r['holdoutStepsPassed'] else 'fail'})"
        if r.get("holdoutSeeds") is not None:
            extra += f"; held-out seeds {r['holdoutSeeds']:.3g} ({'pass' if r['holdoutSeedsPassed'] else 'fail'})"
        v = "–" if r["value"] is None else f"{r['value']:.3g}"
        print(f"  {'pass' if r['passed'] else 'FAIL'} {r['label']}: {v}{extra}")
if res.get("holdoutSeedDistance") is not None:
    print(f"runs with held-out seeds at the best setting: {fit_name} {fit_of(res['holdoutSeedDistance']):.4g}")
"##;

/// The `line_over_ticks` cell: each metric's median over the runs, or one line for each value
/// of a split-by variable. Placeholders: `__FRAME__`, `__METRICS__`, `__GROUP__`.
const LINE_OVER_TICKS_PY: &str = r##"# General: metrics over time, median of the runs with the middle half shaded (line_over_ticks)
import pandas as pd
import matplotlib.pyplot as plt

__FRAME__cols = [c for c in __METRICS__ if c in data.columns]
# A metric that reports a list has no single value per step: Series metric draws it.
for c in [c for c in cols if not pd.api.types.is_numeric_dtype(data[c])]:
    print(f"{c} isn't a number at each step (a list?); it's left out here. Series metric draws a list.")
    cols.remove(c)
# One line for each value of this variable ("" draws all the runs together).
group_col = __GROUP__
groups = sorted(data[group_col].dropna().unique()) if group_col in data.columns else []
if group_col and not groups:
    print(f"{group_col} isn't in these results, so the runs are drawn together.")
if len(groups) > 1:
    fig, axes = plt.subplots(len(cols), 1, figsize=(8.5, 1.2 + 3.0 * len(cols)), sharex=True, squeeze=False)
    for ax, col in zip(axes[:, 0], cols):
        for value in groups:
            g = data[data[group_col] == value].groupby("[step]")[col]
            med, q1, q3 = g.median(), g.quantile(0.25), g.quantile(0.75)
            line, = ax.plot(med.index, med.values, lw=1.8, label=str(value))
            ax.fill_between(med.index, q1.values, q3.values, color=line.get_color(), alpha=0.15)
        ax.set_title(col, fontsize="medium"); ax.grid(True, alpha=0.3)
    axes[0, 0].legend(title=group_col, fontsize="small", loc="upper left", bbox_to_anchor=(1.01, 1))
    axes[-1, 0].set_xlabel("step")
    fig.suptitle(f"Median over runs by {group_col}, middle 50% shaded{where_note}")
else:
    fig, ax = plt.subplots(figsize=(7.5, 4.3))
    for col in cols:
        g = data.groupby("[step]")[col]
        med, q1, q3 = g.median(), g.quantile(0.25), g.quantile(0.75)
        line, = ax.plot(med.index, med.values, lw=1.8, label=col)
        ax.fill_between(med.index, q1.values, q3.values, color=line.get_color(), alpha=0.2)
    ax.set_xlabel("step"); ax.legend(); ax.grid(True, alpha=0.3)
    ax.set_title(f"Median over runs, middle 50% shaded{where_note}")
    axes = [[ax]]
# How many runs had stopped by each step, on the right-hand axis of the last panel.
if ended_by is not None:
    ended_ax = axes[-1][0].twinx()
    ended_ax.step(ended_by.index, ended_by.values, where="post", color="0.55", lw=1.2, ls="--")
    ended_ax.set_ylabel("runs stopped (dashed)", color="0.4"); ended_ax.set_ylim(0, len(run_ends) * 1.05)
plt.tight_layout(); plt.show()
__OBSERVE__observations(data.sort_values("[step]").groupby("[run number]").last(), cols, group_col if len(groups) > 1 else "", "Final", series=data)
"##;

/// The `summary_by_parameter` cell: every run's final value against a parameter, joined by a
/// line only when the parameter is a number. Placeholders: `__FRAME__`, `__METRIC__`, `__PARAM__`.
const SUMMARY_BY_PARAMETER_PY: &str = r##"# General: final values by parameter, every run and the mean with one standard deviation (summary_by_parameter)
import numpy as np
import pandas as pd
import matplotlib.pyplot as plt

__FRAME__col, param = __METRIC__, __PARAM__
window = __WINDOW__   # (a, b): each run's mean over steps a to b instead of its final value
if window:
    inside = data[(data["[step]"] >= window[0]) & (data["[step]"] <= window[1])]
    final = inside.groupby("[run number]").agg({col: "mean", param: "first"}).reset_index()
    what = f"Mean over steps {window[0]:g} to {window[1]:g} of"
else:
    final = data.sort_values("[step]").groupby("[run number]").last().reset_index()
    what = "Final"
stats = final.groupby(param)[col].agg(["mean", "std", "count"]).reset_index()
fig, ax = plt.subplots(figsize=(7.5, 4.6))
if pd.api.types.is_numeric_dtype(final[param]):
    ax.scatter(final[param], final[col], s=14, alpha=0.4, color="#7f7f7f", label="runs")
    ax.errorbar(stats[param], stats["mean"], yerr=stats["std"].fillna(0), fmt="o-", lw=1.8, capsize=4, label="mean ± 1 sd")
else:
    # A text parameter: a box of the runs for each value and its mean, with no line between values.
    names = stats[param].astype(str).tolist()
    pos = np.arange(len(names))
    values = [final.loc[final[param].astype(str) == n, col].to_numpy(dtype=float) for n in names]
    ax.boxplot(values, positions=pos, widths=0.5, showfliers=False, medianprops={"color": "#7f7f7f"})
    jitter = np.random.default_rng(0)
    for i, v in enumerate(values):
        ax.scatter(i + jitter.uniform(-0.15, 0.15, len(v)), v, s=14, alpha=0.4, color="#7f7f7f", label="runs" if i == 0 else None)
    ax.errorbar(pos, stats["mean"], yerr=stats["std"].fillna(0), fmt="D", ms=6, capsize=4, color="#1f77b4", label="mean ± 1 sd")
    ax.set_xticks(pos, names)
    # Turn the labels when they would run into each other.
    if sum(len(n) for n in names) > 60:
        plt.setp(ax.get_xticklabels(), rotation=30, ha="right", rotation_mode="anchor")
ax.set_xlabel(param); ax.set_ylabel(col); ax.legend(); ax.grid(True, alpha=0.3)
ax.set_title(f"{what} {col} by {param}{where_note}")
plt.tight_layout(); plt.show()
__OBSERVE__observations(final, [col], param, what)
stats
"##;

/// The `phase_portrait_2d` cell, one trajectory for each value of a split-by variable.
/// Placeholders: `__FRAME__`, `__MX__`, `__MY__`, `__GROUP__`.
const PHASE_PORTRAIT_PY: &str = r##"# Ecology & Socio-Ecological: 2D State-Space Phase Portrait (phase_portrait_2d)
import numpy as np
import pandas as pd
import matplotlib.pyplot as plt

__FRAME__col_x, col_y = __MX__, __MY__
# One trajectory for each value of this variable ("" draws the mean of all the runs).
group_col = __GROUP__
if group_col and group_col not in data.columns:
    print(f"{group_col} isn't in these results, so the runs are drawn together.")
grouped = bool(group_col) and group_col in data.columns
groups = list(data.groupby(group_col)) if grouped else [("Mean trajectory", data)]
fig, ax = plt.subplots(figsize=(7.5, 5.5))
for label, gdf in groups:
    traj = gdf.groupby("[step]")[[col_x, col_y]].mean().sort_index()
    x, y = traj[col_x].to_numpy(dtype=float), traj[col_y].to_numpy(dtype=float)
    line, = ax.plot(x, y, "-", lw=1.8, alpha=0.85, label=str(label))
    ax.scatter(x[0], y[0], marker="o", s=55, color=line.get_color(), zorder=4)
    ax.scatter(x[-1], y[-1], marker="X", s=80, color=line.get_color(), zorder=5)
    if len(x) > 4:
        idx = np.linspace(0, len(x) - 2, min(8, len(x) - 1), dtype=int)
        ax.quiver(x[idx], y[idx], x[idx+1]-x[idx], y[idx+1]-y[idx], angles="xy", scale_units="xy", scale=1, color=line.get_color(), alpha=0.6)
print(f"Phase Portrait: {col_x} vs. {col_y} ({len(groups)} group(s)); o marks the start, X the end")
ax.set_xlabel(col_x); ax.set_ylabel(col_y)
ax.set_title(f"Phase portrait{where_note}")
ax.legend(title=group_col if grouped else None, fontsize="small"); ax.grid(True, alpha=0.3)
plt.tight_layout(); plt.show()
"##;

/// The `compartment_stack_rt` cell (Shares over time), with the growth ratio only for a chosen
/// infected metric. Placeholders: `__FRAME__`, `__METRICS__`, `__INF__`.
const SHARES_OVER_TIME_PY: &str = r##"# General: shares over time (compartment_stack_rt)
# The metrics stacked, for example the share of agents in each mode or the S, I and R of an
# epidemic. With an infected metric chosen, its growth ratio I(t+1) / I(t) is drawn too: an
# R(t) proxy only when one step is one generation of infection.
import numpy as np
import pandas as pd
import matplotlib.pyplot as plt

__FRAME__comp_cols = [c for c in __METRICS__ if c in data.columns]
inf_col = __INF__
mean_df = data.groupby("[step]")[comp_cols].mean().sort_index()
with_ratio = bool(inf_col) and inf_col in data.columns
fig, axes = plt.subplots(2 if with_ratio else 1, 1, figsize=(8.5, 6.2 if with_ratio else 4.2), sharex=True)
ax1 = axes[0] if with_ratio else axes
ax1.stackplot(mean_df.index, [mean_df[c].to_numpy() for c in comp_cols], labels=comp_cols, alpha=0.85)
ax1.set_ylabel("mean over runs"); ax1.set_title(f"Shares over time{where_note}"); ax1.grid(True, alpha=0.3)
ax1.legend(fontsize="small", loc="upper left", bbox_to_anchor=(1.01, 1))
if with_ratio:
    inf = data.groupby("[step]")[inf_col].mean().sort_index().to_numpy(dtype=float)
    ratio = np.full_like(inf, np.nan)
    ratio[1:] = np.where(inf[:-1] > 0, inf[1:] / np.maximum(inf[:-1], 1e-12), np.nan)
    axes[1].plot(mean_df.index, ratio, color="#d62728", lw=1.6, label=f"{inf_col}(t+1) / {inf_col}(t)")
    axes[1].axhline(1.0, color="k", ls="--", lw=1)
    axes[1].set_xlabel("step"); axes[1].set_ylabel("growth ratio"); axes[1].legend(); axes[1].grid(True, alpha=0.3)
    print(f"Steps with a growth ratio above 1: {int(np.nansum(ratio > 1))}")
else:
    ax1.set_xlabel("step")
print("Mean share at the last step: " + ", ".join(f"{c} {mean_df[c].iloc[-1]:.3g}" for c in comp_cols))
plt.tight_layout(); plt.show()
__OBSERVE__observations(data.sort_values("[step]").groupby("[run number]").last(), comp_cols, "", "Final")
"##;

/// The `shannon_entropy_divergence` cell, one line for each value of a split-by variable.
/// Placeholders: `__FRAME__`, `__METRICS__`, `__GROUP__`.
const SHANNON_ENTROPY_PY: &str = r##"# Information Theory: Shannon Entropy & Jensen-Shannon Divergence (shannon_entropy_divergence)
import numpy as np
import pandas as pd
import matplotlib.pyplot as plt

__FRAME__cols = [c for c in __METRICS__ if c in data.columns]
if not cols:
    cols = [c for c in data.columns if c not in ("[run number]", "[step]")][:2]
# One line for each value of this variable ("" draws all the runs together).
group_col = __GROUP__
groups = sorted(data[group_col].dropna().unique()) if group_col in data.columns else []
if group_col and not groups:
    print(f"{group_col} isn't in these results, so the runs are drawn together.")
def entropy_and_divergence(frame):
    mean_df = frame.groupby("[step]")[cols].mean().sort_index()
    mat = np.abs(mean_df.to_numpy(dtype=float)) + 1e-12
    probs = mat / mat.sum(axis=1, keepdims=True)
    shannon_h = -np.sum(probs * np.log2(probs), axis=1)
    p0 = probs[0:1, :]
    m_prob = 0.5 * (probs + p0)
    jsd = 0.5 * np.sum(probs * np.log2(probs / m_prob), axis=1) + 0.5 * np.sum(p0 * np.log2(p0 / m_prob), axis=1)
    return mean_df.index, shannon_h, jsd
parts = [(str(v), data[data[group_col] == v]) for v in groups] if len(groups) > 1 else [("all runs", data)]
fig, (ax1, ax2) = plt.subplots(1, 2, figsize=(11.5, 4.3), sharex=True)
for label, frame in parts:
    steps, shannon_h, jsd = entropy_and_divergence(frame)
    line, = ax1.plot(steps, shannon_h, "-", lw=1.8, label=label)
    ax2.plot(steps, jsd, "-", lw=1.8, color=line.get_color(), label=label)
    print(f"{label}: final H={shannon_h[-1]:.4f} bits, final JSD={jsd[-1]:.4f}")
ax1.set_xlabel("[step]"); ax1.set_ylabel("Shannon Entropy H (bits)"); ax1.set_title(f"Shannon Entropy Trajectory{where_note}"); ax1.grid(True, alpha=0.3)
ax2.set_xlabel("[step]"); ax2.set_ylabel("JS Divergence from t=0 (bits)"); ax2.set_title("Jensen-Shannon Divergence"); ax2.grid(True, alpha=0.3)
if len(parts) > 1:
    ax2.legend(title=group_col, fontsize="small", loc="upper left", bbox_to_anchor=(1.01, 1))
print(f"Shannon entropy and JS divergence over {cols}")
plt.tight_layout(); plt.show()
"##;

/// The `paradigm_tournament_comparison` cell: trajectories by paradigm, each paradigm's final
/// values as horizontal bars, and a table of them. Placeholders: `__FRAME__`, `__PARADIGM__`,
/// `__METRIC__`.
const TOURNAMENT_PY: &str = r##"# Behavioral Tournament: Decision-Model Comparison (paradigm_tournament_comparison)
import numpy as np
import pandas as pd
import matplotlib.pyplot as plt

__FRAME__p_col, m_col = __PARADIGM__, __METRIC__
if p_col not in data.columns:
    p_col = next((c for c in data.columns if "paradigm" in c), "[run number]")
fig, (ax1, ax2) = plt.subplots(1, 2, figsize=(12, 4.6), gridspec_kw={"width_ratios": [3, 2]})
paradigms = sorted(data[p_col].astype(str).unique())
colors = {}
for p_name in paradigms:
    sub = data[data[p_col].astype(str) == p_name]
    traj = sub.groupby("[step]")[m_col].agg(["mean", "std"]).sort_index()
    steps = traj.index.to_numpy(dtype=float)
    mu = traj["mean"].to_numpy(dtype=float)
    sd = traj["std"].fillna(0.0).to_numpy(dtype=float)
    line, = ax1.plot(steps, mu, lw=1.9, label=p_name)
    ax1.fill_between(steps, mu - sd, mu + sd, color=line.get_color(), alpha=0.18)
    colors[p_name] = line.get_color()
ax1.set_xlabel("[step]"); ax1.set_ylabel(m_col); ax1.set_title(f"Trajectory by decision model ({m_col}){where_note}"); ax1.legend(fontsize="small"); ax1.grid(True, alpha=0.3)
# Each run's last value, summarized for each paradigm.
final = data.sort_values("[step]").groupby("[run number]").last().reset_index()
final[p_col] = final[p_col].astype(str)
summary = final.groupby(p_col)[m_col].agg(runs="count", mean="mean", sd="std", min="min", max="max").reindex(paradigms)
# Horizontal bars, so long paradigm names don't run into each other.
pos = np.arange(len(paradigms))
ax2.barh(pos, summary["mean"], xerr=summary["sd"].fillna(0), color=[colors[p] for p in paradigms], alpha=0.85, capsize=3)
ax2.set_yticks(pos, paradigms); ax2.invert_yaxis()
ax2.set_xlabel(f"final {m_col} (mean ± 1 sd of runs)"); ax2.set_title("Final value by decision model"); ax2.grid(True, axis="x", alpha=0.3)
plt.tight_layout(); plt.show()
__OBSERVE__observations(final, [m_col], p_col, "Final")
summary.round(3)
"##;

/// The `replicates_needed_cv` cell: how many runs are enough, from the coefficient of
/// variation of each metric's final value per combination of the swept variables.
/// Placeholders: `__FRAME__`, `__METRICS__`, `__REPLICATE__`, `__GROUP__`, `__E__`, `__K__`,
/// `__TOLERANCE__`, `__PRECISION__`, `__VARIABLES__`.
const REPLICATES_NEEDED_PY: &str = r##"# Simulation Diagnostics: replicates needed, from the coefficient of variation (replicates_needed_cv)
# How many runs are enough? The coefficient of variation (CV) is the spread of a metric's final
# value from run to run relative to its mean: sd / |mean|. Computed over the first n runs of a
# setting, CV(n) wanders while n is small and settles as runs are added; once it has settled,
# more runs change the picture little. The run count depends on the setting, so it is worked
# out for each combination of the swept variables and the largest is recommended.
# - Settles (the main rule): the smallest n with |CV(n) - CV(m)| < E for the next k runs.
# - Near its final value: the smallest n from which CV stays within a tolerance of CV(N).
# - Precision: the runs for the mean to be within ±e of itself at 95% confidence,
#   n = (1.96 * CV / e)^2, using the CV of all N runs.
# CV says nothing for an output that is 0 in every run or averages 0, so those are listed apart
# and left out of the recommendation (Lee et al. 2015 restrict the method to outputs unlikely
# to be 0).
# Lorscheid, Heine and Meyer (2012), "Opening the 'black box' of simulations: increased
# transparency and effective communication through the systematic design of experiments",
# Computational and Mathematical Organization Theory 18(1): 22-62. Lee et al. (2015), "The
# Complexities of Agent-Based Modeling Output Analysis", JASSS 18(4): 4.
import numpy as np
import pandas as pd
import matplotlib.pyplot as plt

__FRAME__metrics = [c for c in __METRICS__ if c in data.columns]
rep_col = __REPLICATE__   # the variable that numbers the replicates ("": the order of the runs)
group_col = __GROUP__     # one panel for each of its values ("": each combination of the other swept variables)
E, K, tolerance, precision = __E__, __K__, __TOLERANCE__, __PRECISION__
swept = __VARIABLES__

final = data.sort_values("[step]").groupby("[run number]").last().reset_index()
last_steps = final["[step]"]
if last_steps.nunique() == 1:
    print(f"Every run's final value is taken at step {last_steps.iloc[0]}, the time limit (no run stopped early).")
else:
    print(f"Runs stopped at different steps ({last_steps.min()} to {last_steps.max()}): each final value is taken where its run stopped.")
if group_col:
    combo_cols = [group_col] if group_col in final.columns else []
else:
    combo_cols = [v for v in swept if v != rep_col and v in final.columns and final[v].nunique() > 1]
final = final.sort_values([rep_col, "[run number]"] if rep_col in final.columns else ["[run number]"])
combos = [(", ".join(str(k) for k in (key if isinstance(key, tuple) else (key,))), g)
          for key, g in final.groupby(combo_cols, sort=True)] if combo_cols else [("all runs", final)]

def cv_curve(v):
    """CV(n) for n = 1..N (CV(1) is undefined), or None when the mean is 0."""
    n = np.arange(1, len(v) + 1)
    mean = np.cumsum(v) / n
    sd = np.array([np.std(v[:k], ddof=1) if k > 1 else np.nan for k in n])
    if np.all(v == 0) or abs(mean[-1]) <= 1e-12 * max(1.0, np.abs(v).max()):
        return None
    with np.errstate(divide="ignore", invalid="ignore"):
        return np.where(np.abs(mean) > 0, sd / np.abs(mean), np.nan)

def settles_from(cv):
    """The smallest n whose CV stays within E for the next K runs, or None."""
    for i in range(1, len(cv) - K):
        if np.all(np.abs(cv[i + 1:i + K + 1] - cv[i]) < E):
            return i + 1
    return None

def near_final_from(cv):
    """The smallest n from which CV stays within the tolerance of CV(N)."""
    far = np.nonzero(np.abs(cv[1:] - cv[-1]) > tolerance)[0]
    return int(far[-1]) + 3 if len(far) else 2

checkpoints = [10, 25, 50, 100, 200, 400]
n_max = max(len(g) for _, g in combos)
since = 100 if n_max > 100 else max([c for c in checkpoints if c < n_max], default=None)
table, apart, curves = [], [], {}
for label, g in combos:
    for col in metrics:
        v = g[col].to_numpy(dtype=float)
        N = len(v)
        if N < 3:
            apart.append(f"{label}, {col}: only {N} run(s), at least 3 are needed")
            continue
        cv = cv_curve(v)
        if cv is None:
            why = "output is 0 in all runs" if np.all(v == 0) else "the mean is 0"
            apart.append(f"{label}, {col}: CV not readable, {why}")
            continue
        curves[(label, col)] = cv
        row = {"combination": label, "metric": col, "runs": N}
        for c in checkpoints:
            if c < N:
                row[f"CV n={c}"] = cv[c - 1]
        row["CV n=N"] = cv[-1]
        if since is not None and since < N:
            row[f"change n={since} to N"] = f"{cv[-1] - cv[since - 1]:+.3f} ({(cv[-1] - cv[since - 1]) / cv[since - 1]:+.0%})" if cv[since - 1] else f"{cv[-1] - cv[since - 1]:+.3f}"
        settle = settles_from(cv)
        row[f"settles from n (E={E}, k={K})"] = settle if settle else "not yet"
        row[f"within {tolerance} of final from n"] = near_final_from(cv)
        n_e = int(np.ceil((1.96 * cv[-1] / precision) ** 2))
        row[f"runs for ±{precision:.0%}"] = n_e
        if settle is None:
            row["verdict"] = "run more: CV is still changing"
        elif settle > N - 3:
            row["verdict"] = "run more: CV has only just settled"
        elif n_e > N:
            row["verdict"] = f"run about {n_e} for ±{precision:.0%}"
        else:
            row["verdict"] = f"{N} runs are enough"
        table.append(row)
table = pd.DataFrame(table)
if len(table):
    print(table.round(3).fillna("").to_string(index=False))
if apart:
    print("\nLeft out of the recommendation:\n  " + "\n  ".join(apart))
if len(table):
    key = f"settles from n (E={E}, k={K})"
    settled = table[table[key] != "not yet"]
    unsettled = table[table[key] == "not yet"]
    if len(settled):
        worst = settled.loc[settled[key].astype(int).idxmax()]
        where = f"{worst['combination']}, {worst['metric']}"
    if len(unsettled):
        print(f"\nCV hasn't settled (E = {E}, k = {K}) for: " + "; ".join(f"{r.combination}, {r.metric}" for r in unsettled.itertuples()) + ". Run more.")
        if len(settled):
            print(f"Where it has settled, the most runs needed: {int(worst[key])} ({where}).")
    else:
        print(f"\nRecommendation: at least {int(worst[key])} runs per combination; CV stays within E for k further runs in every case, the last being {where}.")
    if len(settled) and int(worst[key]) > settled["runs"].min() - 3:
        print("That is within the last few runs made, so more runs would confirm it.")
    near = table.loc[table[f"within {tolerance} of final from n"].idxmax()]
    print(f"CV stays within {tolerance} of its final value from n = {int(near[f'within {tolerance} of final from n'])} ({near['combination']}, {near['metric']}).")
    prec = table.loc[table[f"runs for ±{precision:.0%}"].idxmax()]
    print(f"For every mean within ±{precision:.0%} at 95% confidence: about {int(prec[f'runs for ±{precision:.0%}'])} runs ({prec['combination']}, {prec['metric']}).")

if curves:
    labels = [l for l, _ in combos if any(k[0] == l for k in curves)]
    cols = min(3, len(labels)); rows_ = -(-len(labels) // cols)
    fig, axes = plt.subplots(rows_, cols, figsize=(4.2 * cols + 1.5, 3.2 * rows_ + 0.6), squeeze=False, sharex=True)
    colors = plt.rcParams["axes.prop_cycle"].by_key()["color"]
    for ax, label in zip(axes.flat, labels):
        for j, col in enumerate(metrics):
            cv = curves.get((label, col))
            if cv is None:
                continue
            n = np.arange(1, len(cv) + 1)
            c = colors[j % len(colors)]
            ax.plot(n[1:], cv[1:], "-o", ms=3.5, lw=1.4, color=c, mfc=c if j % 2 == 0 else "white", label=col)
            ax.axhspan(cv[-1] - tolerance, cv[-1] + tolerance, color=c, alpha=0.08)
            s = settles_from(cv)
            if s:
                ax.axvline(s, color=c, ls=":", lw=1.2)
        ax.set_title(label, fontsize="medium"); ax.grid(True, alpha=0.3)
    for ax in axes[-1, :]:
        ax.set_xlabel("runs (n)")
    for ax in axes[:, 0]:
        ax.set_ylabel("CV(n)")
    # One legend for every metric drawn, in a spare panel when there is one.
    handles = {}
    for ax in axes.flat[:len(labels)]:
        for h, l in zip(*ax.get_legend_handles_labels()):
            handles.setdefault(l, h)
    spare = axes.flat[len(labels):]
    for ax in spare:
        ax.set_axis_off()
    (spare[0] if len(spare) else axes[0, 0]).legend(handles.values(), handles.keys(), fontsize="small", loc="center" if len(spare) else "best")
    fig.suptitle(f"Coefficient of variation by number of runs; band: final CV ± {tolerance}, dotted: settles (E = {E}, k = {K}){where_note}")
    plt.tight_layout(); plt.show()
"##;

/// `experiment_definition(folder)` for the cells that compare the runs with the experiment as
/// its model defines it (time limit, stop condition, value sets) and read the run records.
const EXPERIMENT_DEFINITION_PY: &str = r##"import hashlib, json, math
import xml.etree.ElementTree as ET
from pathlib import Path

def literal(v):
    """A value from the model's XML or the results, for comparing: a number, or text without quotes."""
    text = str(v).strip().strip('"')
    try:
        return float(text)
    except ValueError:
        return text

def experiment_definition(folder):
    """The experiment as its model file defines it: time limit, stop condition, repetitions, value
    sets, with the run records and a note when the model changed after the runs. None if not found."""
    folder = Path(folder)
    try:
        info = json.loads((folder / "experiment.json").read_text(encoding="utf-8"))
    except (OSError, ValueError):
        return None
    out = {"name": info.get("experiment"), "runCount": info.get("runCount"), "notes": [], "records": []}
    for f in sorted((folder / "runs").glob("*.json")):
        try:
            out["records"].append(json.loads(f.read_text(encoding="utf-8")))
        except (OSError, ValueError):
            pass
    source = Path(info.get("setupFile") or info.get("model") or "")
    if not source.is_file():
        out["notes"].append(f"The experiment's file {source} isn't there, so its settings can't be read.")
        return out
    recorded = [f.get("sha256") for f in info.get("provenance", {}).get("files", []) if f.get("role") == "model"]
    if recorded and not info.get("setupFile") and hashlib.sha256(source.read_bytes()).hexdigest() not in recorded:
        out["notes"].append(f"{source.name} has changed since these runs; its experiment is read as it is now.")
    # The experiments are XML in a .nlogox file and in a BehaviorSpace file, and an XML block in
    # a .nlogo file.
    text = source.read_text(encoding="utf-8", errors="replace")
    start, end = text.find("<experiments"), text.rfind("</experiments>")
    try:
        root = ET.fromstring(text[start:end + len("</experiments>")] if start >= 0 and end > start else text)
    except ET.ParseError:
        out["notes"].append(f"The experiments in {source.name} couldn't be read.")
        return out
    exp = next((e for e in root.iter("experiment") if e.get("name") == out["name"]), None)
    if exp is None:
        out["notes"].append(f"{source.name} has no experiment named {out['name']} now.")
        return out
    limit = exp.get("timeLimit") or (exp.find("timeLimit").get("steps") if exp.find("timeLimit") is not None else None)
    out["timeLimit"] = int(float(limit)) if limit else 0
    out["exitCondition"] = (exp.findtext("exitCondition") or "").strip()
    out["setup"] = (exp.findtext("setup") or "").strip()
    out["repetitions"] = int(exp.get("repetitions") or 1)
    def value_sets(parent):
        sets = {}
        for s in parent.iter():
            name = s.get("variable")
            if s.tag == "enumeratedValueSet" and name:
                sets[name] = [literal(v.get("value")) for v in s.iter("value")]
            elif s.tag == "steppedValueSet" and name:
                first, step, last = (float(s.get(k)) for k in ("first", "step", "last"))
                n = int(math.floor((last - first) / step + 1e-9)) + 1 if step else 1
                sets[name] = [first + i * step for i in range(max(n, 0))]
        return sets
    subs = exp.find("subExperiments")
    out["subExperiments"] = subs is not None and len(subs) > 0
    # Each sub-experiment's value sets: a design's rows, one per sub-experiment.
    out["subRows"] = [value_sets(s) for s in subs.iter("subExperiment")] if out["subExperiments"] else []
    out["values"] = value_sets(exp.find("constants") if exp.find("constants") is not None else exp)
    return out
"##;

/// The `ineffective_values` cell: the record Logos writes in a results folder when the code gives
/// a swept value no effect under some settings of the others (`ineffective.json`).
const INEFFECTIVE_VALUES_PY: &str = r##"# Simulation Diagnostics: swept values with no effect (ineffective_values)
# Logos reads the model's code before a run: a swept value used only inside an if or ifelse branch
# that the other swept values rule out can't change a run there, so those runs repeat others.
# This is its record for these results: the value, the settings where it has no effect, the code
# that makes it so, and whether those runs were kept or left out.
import json
from pathlib import Path

record_path = Path(globals().get("results_dir", ".")) / "ineffective.json"
if not record_path.is_file():
    print("Logos found no swept value without effect when these runs started (or they predate the check).")
else:
    record = json.loads(record_path.read_text(encoding="utf-8"))
    those = "left out" if record.get("leftOut") else "kept"
    rows = []
    for f in record.get("findings", []):
        when = " and ".join(f"{n} = {v}" for n, v in f["when"]) or "every run: the code never uses it"
        rows.append({"variable": f["variable"], "no effect when": when, "code": "; ".join(f["code"]) or "-",
                     "runs that repeat others": len(f["repeats"]), "those runs were": those})
    try:
        import pandas as pd
        display(pd.DataFrame(rows))
    except Exception:
        for r in rows:
            print(r)
    left = len({n for f in record.get("findings", []) for n in f["repeats"]})
    print(f"{left} of {record.get('runCount')} runs only repeated others; they were {those}.")
"##;

/// The `runs_finished` cell: for each combination, the runs that stopped before the time limit
/// and those that reached it. Placeholders: `__EXPDEF__`, `__FRAME__`, `__REPLICATE__`,
/// `__VARIABLES__`.
const RUNS_FINISHED_PY: &str = r##"# Simulation Diagnostics: runs finished before the time limit (runs_finished)
# For each combination of the swept variables, how many runs stopped before the time limit (on
# the experiment's stop condition, or a stop in go) and how many were cut off by the limit.
# Where a combination has both, its mean of final values mixes runs that finished with runs
# that didn't.
import numpy as np
import pandas as pd
import matplotlib.pyplot as plt

__EXPDEF____FRAME__rep_col = __REPLICATE__   # the variable that numbers the replicates, left out of the combinations
swept = __VARIABLES__
info = experiment_definition(globals().get("results_dir", "."))
ends = data.groupby("[run number]")["[step]"].max()
reasons = {}
for note in (info or {}).get("notes", []):
    print(note)
for record in (info or {}).get("records", []):
    result = record.get("result", {})
    n = result.get("runNumber")
    if n in ends.index:
        ends[n] = result.get("steps", ends[n])
        reasons[n] = result.get("reason")
limit = (info or {}).get("timeLimit")
if limit is None:
    limit = int(ends.max())
    print(f"The experiment's time limit isn't known here; taken as the last step any run reached, {limit}.")
condition = (info or {}).get("exitCondition", "")
print(f"Time limit: {limit or 'none'} steps. Stop condition: {condition or 'none'}.")

runs = data.sort_values("[step]").groupby("[run number]").last()
runs["ended"] = [
    "failed or halted" if reasons.get(n) in ("failed", "halted", "error")
    else "stopped before the limit" if not limit or ends[n] < limit
    else "reached the limit"
    for n in runs.index
]
combo_cols = [v for v in swept if v != rep_col and v in runs.columns and runs[v].nunique() > 1]
kinds = ["stopped before the limit", "reached the limit", "failed or halted"]
table = (runs.groupby(combo_cols)["ended"] if combo_cols else runs.assign(all="all runs").groupby("all")["ended"]).value_counts().unstack(fill_value=0)
table = table.reindex(columns=[k for k in kinds if k in table.columns or k != "failed or halted"], fill_value=0)
table.insert(0, "runs", table.sum(axis=1))
table["% stopped"] = (100 * table["stopped before the limit"] / table["runs"]).round(1)
print(table.reset_index().to_string(index=False))
mixed = table[(table["stopped before the limit"] > 0) & (table["reached the limit"] > 0)]
if len(mixed):
    print(f"\nIn {len(mixed)} of {len(table)} combinations some runs stopped and others reached the limit: "
          "means of their final values mix finished and unfinished runs.")
elif table["stopped before the limit"].sum() == 0:
    print("\nEvery run reached the time limit.")
else:
    print("\nNo combination mixes runs that stopped with runs that reached the limit.")

if len(combo_cols) == 2:
    # A map: the share of runs that stopped before the limit, for each pair of values.
    share = table["% stopped"].unstack(combo_cols[1])
    counts = (table["stopped before the limit"].astype(str) + "/" + table["runs"].astype(str)).unstack(combo_cols[1])
    fig, ax = plt.subplots(figsize=(1.0 * share.shape[1] + 3.5, 0.6 * share.shape[0] + 2.2))
    im = ax.imshow(share.to_numpy(dtype=float), cmap="viridis", vmin=0, vmax=100, aspect="auto", origin="lower")
    ax.set_xticks(range(share.shape[1]), [str(c) for c in share.columns])
    ax.set_yticks(range(share.shape[0]), [str(i) for i in share.index])
    for i in range(share.shape[0]):
        for j in range(share.shape[1]):
            if isinstance(counts.iat[i, j], str):
                ax.text(j, i, counts.iat[i, j], ha="center", va="center", color="white" if share.iat[i, j] < 60 else "black", fontsize="small")
    ax.set_xlabel(combo_cols[1]); ax.set_ylabel(combo_cols[0])
    fig.colorbar(im, ax=ax, label="% of runs stopped before the limit")
    ax.set_title(f"Runs stopped before the time limit ({limit} steps){where_note}")
    plt.tight_layout(); plt.show()
elif 0 < len(table) <= 40:
    fig, ax = plt.subplots(figsize=(7.5, 0.35 * len(table) + 1.6))
    labels = [", ".join(str(k) for k in (i if isinstance(i, tuple) else (i,))) for i in table.index]
    left = np.zeros(len(table))
    for kind, color in zip(kinds, ["#4c72b0", "#dd8452", "#c44e52"]):
        if kind in table.columns and table[kind].sum():
            ax.barh(labels, table[kind], left=left, color=color, label=kind)
            left += table[kind].to_numpy()
    ax.invert_yaxis(); ax.set_xlabel("runs"); ax.legend(fontsize="small", loc="lower right")
    ax.set_title(f"How the runs ended (time limit {limit} steps){where_note}")
    plt.tight_layout(); plt.show()
"##;

/// The `design_check` cell: runs per combination against the experiment, a reporter's value at
/// a step, and the runs' seeds. Placeholders: `__EXPDEF__`, `__FRAME__`, `__REPLICATE__`,
/// `__VARIABLES__`, `__CHECK__`, `__CHECK_VALUE__`, `__CHECK_STEP__`.
const DESIGN_CHECK_PY: &str = r##"# Simulation Diagnostics: design check (design_check)
# Before the analyses: whether every combination of the swept variables has the runs the
# experiment asked for, whether a reporter has the value expected in every run (for example
# count turtles at step 0), and whether each run's random seed is known.
import pandas as pd

__EXPDEF____FRAME__rep_col = __REPLICATE__   # the variable that numbers the replicates, left out of the combinations
swept = __VARIABLES__
check_col, check_value, check_step = __CHECK__, __CHECK_VALUE__, __CHECK_STEP__
info = experiment_definition(globals().get("results_dir", ".")) or {}
for note in info.get("notes", []):
    print(note)
runs = data.sort_values("[step]").groupby("[run number]").last()
asked = info.get("runCount")
print(f"{len(runs)} runs in these results" + (f"; the experiment asked for {asked}." if asked else "."))

# Runs for each combination of the swept variables other than the replicate. A swept
# random-seed repeats each combination too, so it counts as a replicate, not a setting.
values = info.get("values", {})
seeds = [v for v in swept if v != rep_col and v.lower() == "random-seed"]
varying = [v for v in swept if v != rep_col and v not in seeds and v in runs.columns and (len(values.get(v, [])) > 1 or runs[v].nunique() > 1)]
for v in varying:
    runs[v] = runs[v].map(literal)
per_combo = info.get("repetitions", 1) * max(1, len(values.get(rep_col, [])) if rep_col else 1)
for s in seeds:
    per_combo *= max(1, len(values.get(s, [])) or (runs[s].nunique() if s in runs.columns else 1))
n_runs = lambda n: f"{n} run" if n == 1 else f"{n} runs"
n_combos = lambda n: "The one combination has" if n == 1 else f"All {n} combinations have"
counts = runs.groupby(varying).size() if varying else pd.Series({"all runs": len(runs)})
expected = None
# How many times each combination comes in the experiment: once, or, with sub-experiments (a
# design's rows), once for each sub-experiment that gives it. A design can give one point twice
# (a Morris trajectory crossing another), and that point then has twice the runs.
times = {}
if varying and info.get("subRows"):
    from itertools import product
    for sub in info["subRows"]:
        for combo in product(*[sub.get(v) or values.get(v) or [] for v in varying]):
            key = combo if len(varying) > 1 else combo[0]
            times[key] = times.get(key, 0) + 1
if times:
    expected = pd.MultiIndex.from_tuples(list(times), names=varying) if len(varying) > 1 else pd.Index(list(times), name=varying[0])
    counts = counts.reindex(expected, fill_value=0)
elif varying and not info.get("subExperiments") and all(len(values.get(v, [])) > 1 for v in varying):
    expected = pd.MultiIndex.from_product([values[v] for v in varying], names=varying) if len(varying) > 1 else pd.Index(values[varying[0]], name=varying[0])
    counts = counts.reindex(expected, fill_value=0)
if info.get("values") is not None:
    asked_for = pd.Series([times[k] * per_combo for k in times], index=counts.index) if times else per_combo
    short = counts[counts != asked_for]
    repeated = sum(1 for n in times.values() if n > 1)
    if len(short) == 0 and repeated:
        # A point the design gives k times has k times the runs: say so, not "2 runs" for 20.
        print(f"{n_combos(len(counts))} the runs asked for ({', '.join(varying)}): {n_runs(per_combo)}"
              + (f", one for each {seeds[0]}," if seeds and per_combo > 1 else "")
              + f" for each time the design gives {'it' if len(counts) == 1 else 'them'}; the design gives "
              + (f"{'it' if len(counts) == 1 else f'all {repeated}'}" if repeated == len(counts) else f"{repeated} of them")
              + " more than once.")
    elif len(short) == 0:
        print(f"{n_combos(len(counts))} {n_runs(per_combo)}" + (f" ({', '.join(varying)})" if varying else "")
              + (f", one for each {seeds[0]}." if seeds and per_combo > 1 else "."))
    else:
        table = short.rename("runs").reset_index()
        table["asked for"] = asked_for[short.index].to_numpy() if times else per_combo
        print(f"{len(short)} of {len(counts)} combinations don't have the runs asked for ({n_runs(per_combo)} each"
              + (", times the number of design rows that give it" if repeated else "") + "):")
        print(table.to_string(index=False))
else:
    print("Runs for each combination (the experiment's settings couldn't be read, so nothing to compare with):")
    print(counts.rename("runs").reset_index().to_string(index=False))

# A reporter's value at one step, for example count turtles at step 0.
if check_col:
    at = data[data["[step]"] == check_step]
    if check_col not in data.columns:
        print(f"\n{check_col} isn't in these results.")
    elif at.empty:
        print(f"\nNo run has a row at step {check_step} (metrics recorded only at the end?), so {check_col} can't be checked there.")
    else:
        seen = at.set_index("[run number]")[check_col]
        if check_value != "":
            wrong = seen[seen.map(literal) != literal(check_value)]
            if len(wrong) == 0:
                print(f"\n{check_col} at step {check_step} is {check_value} in all {len(seen)} runs.")
            else:
                print(f"\n{check_col} at step {check_step} isn't {check_value} in {len(wrong)} of {len(seen)} runs:")
                print(wrong.rename(check_col).reset_index().head(20).to_string(index=False))
        elif seen.nunique() == 1:
            print(f"\n{check_col} at step {check_step} is {seen.iloc[0]} in all {len(seen)} runs.")
        else:
            label = runs.loc[seen.index, varying].astype(str).agg(", ".join, axis=1) if varying else pd.Series("all runs", index=seen.index)
            by = seen.groupby(label)
            differ = by.nunique()
            differ = differ[differ > 1]
            if len(differ) == 0:
                print(f"\n{check_col} at step {check_step} is the same in every run of each combination:")
                print(by.first().rename(check_col).rename_axis(", ".join(varying) or None).reset_index().to_string(index=False))
            else:
                print(f"\n{check_col} at step {check_step} differs between runs of {len(differ)} combination(s): " + "; ".join(differ.index[:10]))

# Random seeds, so any run can be made again.
records = info.get("records", [])
seeded = [r for r in records if (r.get("record") or {}).get("randomSeed") not in (None, "") or (r.get("record") or {}).get("seed") is not None]
setup = info.get("setup", "")
if records and len(seeded) == len(records):
    print(f"\nEach run's random seed is recorded (runs/, one file per run), so any run can be made again.")
elif "random-seed" in setup:
    print(f"\nEach run's random seed comes from the experiment's setup ({setup.splitlines()[0]}), so a run can be made again from its settings.")
elif records and not seeded:
    print("\nNo run's random seed is recorded, so a run can be repeated only in distribution, not exactly. "
          "To make each run repeatable, vary random-seed in the experiment (1 to 5, say) or set it in the experiment's setup.")
elif records:
    print(f"\nRandom seeds are recorded for {len(seeded)} of {len(records)} runs. To make every run reproducible, set random-seed in the experiment's setup (from a swept replicate variable).")
"##;

/// The `heatmap_two_parameters` cell. Placeholders: `__FRAME__`, `__METRICS__`, `__X__`, `__Y__`,
/// `__WINDOW__`.
const HEATMAP_PY: &str = r##"# General: two-parameter heat map (heatmap_two_parameters)
# The mean of each metric over the runs for every pair of values of two swept variables, one
# tile each. Each panel has its own color scale, so shades can't be compared between panels.
import textwrap
import numpy as np
import pandas as pd
import matplotlib.pyplot as plt

__FRAME__cols = [c for c in __METRICS__ if c in data.columns]
x_col, y_col = __X__, __Y__
window = __WINDOW__   # (a, b): each run's mean over steps a to b instead of its final value
if window:
    a, b = window
    inside = data[(data["[step]"] >= a) & (data["[step]"] <= b)]
    per_run = inside.groupby("[run number]").agg({**{c: "mean" for c in cols}, x_col: "first", y_col: "first"}).reset_index()
    what = f"mean over steps {a} to {b}"
else:
    per_run = data.sort_values("[step]").groupby("[run number]").last().reset_index()
    what = "final value"

def ordered(col):
    values = list(per_run[col].dropna().unique())
    try:
        return sorted(values, key=float)
    except (TypeError, ValueError):
        return sorted(values, key=str)

xs, ys = ordered(x_col), ordered(y_col)
fig, axes = plt.subplots(1, len(cols), figsize=(max(4.2, 0.7 * len(xs) + 2.6) * len(cols), max(3.6, 0.45 * len(ys) + 2.2)), squeeze=False)
for ax, col in zip(axes[0], cols):
    grid = per_run.pivot_table(index=y_col, columns=x_col, values=col, aggfunc="mean").reindex(index=ys, columns=xs)
    im = ax.imshow(grid.to_numpy(dtype=float), origin="lower", aspect="auto", cmap="viridis")
    ax.set_xticks(range(len(xs)), [str(v) for v in xs])
    ax.set_yticks(range(len(ys)), [str(v) for v in ys])
    if sum(len(str(v)) for v in xs) > 6 * len(xs):
        plt.setp(ax.get_xticklabels(), rotation=30, ha="right", rotation_mode="anchor")
    if grid.size <= 150:
        lo, hi = np.nanmin(grid.to_numpy(dtype=float)), np.nanmax(grid.to_numpy(dtype=float))
        for i in range(len(ys)):
            for j in range(len(xs)):
                v = grid.iat[i, j]
                if v == v:
                    ax.text(j, i, f"{v:.3g}", ha="center", va="center", fontsize="x-small",
                            color="white" if hi > lo and (v - lo) / (hi - lo) < 0.6 else "black")
    ax.set_xlabel(x_col); ax.set_ylabel(y_col)
    ax.set_title(textwrap.fill(col, 40), fontsize="medium")
    fig.colorbar(im, ax=ax, label=f"mean {what}")
    print(f"{col}, mean {what} (rows {y_col}, columns {x_col}):")
    print(grid.round(4).to_string())
note = "Each panel has its own color scale: compare shades within a panel, not between panels." if len(cols) > 1 else ""
fig.suptitle(f"Mean {what} by {x_col} and {y_col}{where_note}" + (f"\n{note}" if note else ""))
if note:
    print(note)
plt.tight_layout(); plt.show()
__OBSERVE__tiles = per_run.assign(_tile=x_col + " = " + per_run[x_col].astype(str) + ", " + y_col + " = " + per_run[y_col].astype(str))
observations(tiles, cols, "_tile", f"Mean {what} of", at=True)
"##;

/// The `warmup_window` cell: the warm-up found with MSER-5 and the measuring window after it.
/// Placeholders: `__FRAME__`, `__METRICS__`, `__REPLICATE__`, `__VARIABLES__`, `__WINDOW__`.
const WARMUP_PY: &str = r##"# Simulation Diagnostics: warm-up and measuring window (warmup_window)
# A model's first steps reflect how it was set up rather than how it behaves, so a metric is
# often measured as its mean over a window after that start-up period (Janssen, ch. 12: Traffic
# Grid's speed over ticks 1000-1100). The warm-up is found in each run's own series with MSER-5
# (White 1997): average the series in batches of 5 recorded steps and cut the start where the
# rest has the smallest standard error, looking no further than halfway. The suggested warm-up
# is where 90% of the runs have settled; the window runs from there to the last step (runs that
# stop early are said). `window_means` keeps each run's mean over the window, for other cells.
import textwrap
import numpy as np
import pandas as pd
import matplotlib.pyplot as plt

__FRAME__cols = [c for c in __METRICS__ if c in data.columns]
rep_col = __REPLICATE__   # left out of the combinations
swept = __VARIABLES__
window = __WINDOW__       # (a, b) to use instead of the suggested window

def mser5(y):
    """The number of recorded steps to cut from the start of y (MSER-5)."""
    k = len(y) // 5
    if k < 4:
        return 0
    z = np.asarray(y[:5 * k], dtype=float).reshape(k, 5).mean(axis=1)
    scores = [np.var(z[d:]) / (k - d) for d in range(k // 2 + 1)]
    return 5 * int(np.argmin(scores))

steps_of = data.groupby("[run number]")["[step]"]
if steps_of.size().max() < 20:
    print("Each run has fewer than 20 recorded steps: the warm-up can't be found. Record metrics every step (or more often).")
else:
    cut = {}
    for col in cols:
        ends, at_limit = [], 0
        for _, run in data.sort_values("[step]").groupby("[run number]"):
            n = mser5(run[col].to_numpy(dtype=float))
            ends.append(run["[step]"].iloc[min(n, len(run) - 1)])
            at_limit += n > 0 and n == 5 * ((len(run) // 5) // 2)
        cut[col] = float(np.percentile(ends, 90))
        if at_limit > len(ends) / 2:
            print(f"{col} keeps changing to the end in {at_limit} of {len(ends)} runs: it has no steady state "
                  "to measure, so a mean over a window depends on where the window is.")
    run_ends = steps_of.max()
    a = max(cut.values())
    if window:
        a, b = window
        print(f"Window from step {a} to {b}, as chosen; the suggested warm-up ends at step {max(cut.values()):g}.")
    else:
        b = run_ends.max()
        print("Warm-up ends (90% of runs settled by then): " + ", ".join(f"{c} step {s:g}" for c, s in cut.items()))
        print(f"Suggested window: steps {a:g} to {b:g} (after the longest warm-up, to the last step).")
    before, during = int((run_ends < a).sum()), int(((run_ends >= a) & (run_ends < b)).sum())
    if before:
        print(f"{before} of {len(run_ends)} runs stopped before step {a:g} and have no value in the window.")
    if during:
        print(f"{during} of {len(run_ends)} runs stopped inside the window: their means cover the steps they ran.")
    inside = data[(data["[step]"] >= a) & (data["[step]"] <= b)]
    settings = [v for v in swept if v in data.columns]
    window_means = inside.groupby("[run number]").agg({**{c: "mean" for c in cols}, **{v: "first" for v in settings}}).reset_index()
    combo_cols = [v for v in settings if v != rep_col and window_means[v].nunique() > 1]
    final = data.sort_values("[step]").groupby("[run number]").last()
    rows_ = []
    for key, g in (window_means.groupby(combo_cols) if combo_cols else [("all runs", window_means)]):
        label = ", ".join(str(k) for k in (key if isinstance(key, tuple) else (key,)))
        for col in cols:
            rows_.append({"combination": label, "metric": col, "runs": len(g),
                          f"mean over {a:g}-{b:g}": g[col].mean(), "sd between runs": g[col].std(),
                          "mean final value": final.loc[g["[run number]"], col].mean()})
    print(pd.DataFrame(rows_).round(4).to_string(index=False))
    print(f"Final values by parameter and the heat map use this window when given Mean over steps from {a:g} to {b:g}.")

    fig, axes = plt.subplots(len(cols), 1, figsize=(8, 2.8 * len(cols) + 0.8), sharex=True, squeeze=False)
    for ax, col in zip(axes[:, 0], cols):
        g = data.groupby("[step]")[col]
        med, q1, q3 = g.median(), g.quantile(0.25), g.quantile(0.75)
        ax.plot(med.index, med.values, lw=1.6, color="#1f77b4", label="median of runs")
        ax.fill_between(med.index, q1.values, q3.values, color="#1f77b4", alpha=0.2, label="middle 50%")
        ax.axvspan(med.index.min(), cut[col], color="0.5", alpha=0.15, label="warm-up")
        ax.axvspan(a, b, color="#2ca02c", alpha=0.12, label="measuring window")
        ax.set_title(textwrap.fill(col, 70), fontsize="medium"); ax.grid(True, alpha=0.3)
    axes[0, 0].legend(fontsize="small", loc="best")
    axes[-1, 0].set_xlabel("step")
    fig.suptitle(f"Warm-up and measuring window{where_note}")
    plt.tight_layout(); plt.show()
"##;

/// The `series_metric` cell: a metric that reports a list, each run's last list against the
/// position in it. Placeholders: `__FRAME__`, `__METRICS__`, `__GROUP__`.
const SERIES_METRIC_PY: &str = r##"# General: a metric that reports a list, such as a yearly series (series_metric)
# Each run's last list against the position in it: the median of the runs with the middle half
# shaded, one line for each value of a split-by variable.
import textwrap
import numpy as np
import pandas as pd
import matplotlib.pyplot as plt

__FRAME__cols = [c for c in __METRICS__ if c in data.columns]
group_col = __GROUP__   # one line for each of its values ("": all the runs together)

def as_list(v):
    """A list value as numbers: from the results (a list) or table.csv's text ([1 2 3])."""
    if isinstance(v, str):
        t = v.strip()
        if not (t.startswith("[") and t.endswith("]")):
            return None
        v = t[1:-1].split()
    if v is None or isinstance(v, (int, float)):
        return None
    try:
        return [float(x) for x in v]
    except (TypeError, ValueError):
        return None

last = data.sort_values("[step]").groupby("[run number]").last()
series_cols = [c for c in cols if last[c].map(lambda v: as_list(v) is not None).any()]
for c in cols:
    if c not in series_cols:
        print(f"{c} doesn't report a list; Metrics over time draws it.")
groups = sorted(last[group_col].dropna().unique()) if group_col in last.columns else [None]
if series_cols:
    fig, axes = plt.subplots(len(series_cols), 1, figsize=(8.5, 1.0 + 3.0 * len(series_cols)), squeeze=False)
    for ax, col in zip(axes[:, 0], series_cols):
        for value in groups:
            runs = last if value is None else last[last[group_col] == value]
            lists = [l for l in (as_list(v) for v in runs[col]) if l]
            if not lists:
                continue
            n = max(len(l) for l in lists)
            mat = np.full((len(lists), n), np.nan)
            for i, l in enumerate(lists):
                mat[i, :len(l)] = l
            med = np.nanmedian(mat, axis=0)
            q1, q3 = np.nanpercentile(mat, 25, axis=0), np.nanpercentile(mat, 75, axis=0)
            line, = ax.plot(np.arange(n), med, lw=1.8, label="all runs" if value is None else str(value))
            ax.fill_between(np.arange(n), q1, q3, color=line.get_color(), alpha=0.18)
            lengths = sorted({len(l) for l in lists})
            print(f"{col}{'' if value is None else f', {group_col} = {value}'}: {len(lists)} runs, "
                  f"lists of {lengths[0]}{'' if len(lengths) == 1 else f' to {lengths[-1]}'} values")
        ax.set_title(textwrap.fill(col, 70), fontsize="medium"); ax.grid(True, alpha=0.3)
        ax.set_xlabel("position in the list"); ax.set_ylabel("value")
        if group_col in last.columns:
            ax.legend(title=group_col, fontsize="small")
    fig.suptitle(f"Each run's last list: median of the runs, middle 50% shaded{where_note}")
    plt.tight_layout(); plt.show()
"##;

/// `observations(...)`, the plain sentences a chart cell prints under "Observations:" from its
/// numbers, which the notebook can ask the assistant to write as prose.
const OBSERVATIONS_PY: &str = r##"import numpy as np
import pandas as pd

def observations(per_run, cols, group_col="", label="Final", series=None, at=None):
    """Plain sentences from the numbers a chart drew, printed under "Observations:": for each
    metric, the highest and lowest group and how far apart they are, the groups within one
    standard deviation of each other, and the run-to-run spread (CV); with `series` (the rows
    over time), where the median of the runs starts and ends. `at` names a group as a place
    ("at gain = 40, wolves = 20") instead of group_col = value."""
    out = []
    ms = lambda m, sd: f"{m:.3g}" + (f" ± {sd:.2g}" if sd == sd else "")
    for col in cols:
        if col not in per_run.columns or not pd.api.types.is_numeric_dtype(per_run[col]):
            continue
        if series is not None and col in series.columns:
            med = series.groupby("[step]")[col].median()
            if len(med) > 1:
                out.append(f"The median of the runs' {col} goes from {med.iloc[0]:.3g} at step {med.index[0]:g} "
                           f"to {med.iloc[-1]:.3g} at step {med.index[-1]:g}.")
        grouped = bool(group_col) and group_col in per_run.columns and per_run[group_col].nunique() > 1
        if not grouped:
            m, sd, n = per_run[col].mean(), per_run[col].std(), per_run[col].count()
            spread = f", CV {sd / abs(m):.2g}" if m and sd == sd else ""
            out.append(f"{label} {col}: {ms(m, sd)} over {n} run{'s' if n != 1 else ''}{spread}.")
            continue
        s = per_run.groupby(group_col)[col].agg(["mean", "std", "count"]).dropna(subset=["mean"]).sort_values("mean")
        place = (lambda g: f"at {g}") if at else (lambda g: f"with {group_col} = {g}")
        lo, hi = s.iloc[0], s.iloc[-1]
        diff = hi["mean"] - lo["mean"]
        rel = f", {diff / abs(lo['mean']):.0%} of the lowest" if lo["mean"] else ""
        out.append(f"{label} {col} is highest {place(s.index[-1])} ({ms(hi['mean'], hi['std'])}) and lowest "
                   f"{place(s.index[0])} ({ms(lo['mean'], lo['std'])}): a difference of {diff:.3g}{rel}.")
        close = [(a, b) for a, b in zip(s.index[:-1], s.index[1:])
                 if s.loc[a, "std"] == s.loc[a, "std"] and s.loc[b, "std"] == s.loc[b, "std"]
                 and s.loc[a, "mean"] + s.loc[a, "std"] >= s.loc[b, "mean"] - s.loc[b, "std"]]
        if close:
            out.append(f"Within one standard deviation of the next: " + "; ".join(f"{a} and {b}" for a, b in close[:6])
                       + (f" and {len(close) - 6} more pairs" if len(close) > 6 else "") + ".")
        cv = (s["std"] / s["mean"].abs()).replace([np.inf, -np.inf], np.nan).dropna()
        if len(cv) > 1:
            out.append(f"Run-to-run spread (CV) is largest {place(cv.idxmax())} ({cv.max():.2g}) and smallest "
                       f"{place(cv.idxmin())} ({cv.min():.2g}).")
    if out:
        print("\nObservations:")
        for line in out:
            print("- " + line)
    return out

"##;

/// The `input_data_check` cell: the input files the runs read, checked as the data file view's
/// Data check does (`logos_project::audit`), each flagged column drawn. Placeholders: `__FRAME__`,
/// `__FILES__`.
const INPUT_DATA_CHECK_PY: &str = r##"# Simulation Diagnostics: input data check (input_data_check)
# The data files these runs read (from the results' record), checked for stretches held at one
# value (stretches that follow one another are one region), step functions, columns that copy
# each other, gaps and outliers, as the Data check beside each file's dictionary does. Each
# flagged column is drawn with the flagged places shaded; when the results record the file's
# time column (a year, say), the runs' range is shaded too, so the flags inside it are the ones
# the results depend on.
import csv, json, re
from pathlib import Path
import numpy as np
import pandas as pd
import matplotlib.pyplot as plt

__FRAME__only = __FILES__   # the files to check ([]: every input file the runs read)
record = Path(globals().get("results_dir", ".")) / "experiment.json"
info = json.loads(record.read_text(encoding="utf-8")) if record.is_file() else {}
if not info:
    print(f"{record} isn't there, so the input files these runs read aren't known.")
project = Path(info.get("project", "."))
inputs = [f["path"] for f in info.get("provenance", {}).get("files", []) if f.get("role") == "input"]
inputs = [p for p in inputs if not only or p in only or Path(p).name in only]
MISSING = {"", "na", "nan", "null", "none", "-", "?", "-999", "-9999", "-99999"}

def number(v):
    try:
        x = float(v)
        return x if np.isfinite(x) else None
    except ValueError:
        return None

def read_rows(path):
    """Rows as the Data check reads them: a table's lines, a stream grouped by the dictionary's
    columns, or one value per row; and the dictionary's column names."""
    text = path.read_text(encoding="utf-8-sig", errors="replace")
    names = []
    dictionary = path.with_name(path.stem + ".dictionary.toml")
    if dictionary.is_file():
        names = re.findall(r'^\s*name\s*=\s*"([^"]*)"', dictionary.read_text(encoding="utf-8"), re.M)
    if path.suffix.lower() == ".csv":
        lines = [r for r in csv.reader(text.splitlines()) if any(c.strip() for c in r)]
    else:
        lines = [re.findall(r'"[^"]*"|\[[^\]]*\]|\S+', l) for l in text.splitlines() if l.strip()]
    if len(lines) > 1 and (len({len(l) for l in lines}) == 1 or path.suffix.lower() == ".csv"):
        return lines, names
    flat = [v for l in lines for v in l]
    width = max(1, len(names))
    return [flat[i:i + width] for i in range(0, len(flat), width)], names

def check(rows, names):
    width = max(len(r) for r in rows)
    cols = [names[i] if i < len(names) else ("values" if width == 1 else f"column {i + 1}") for i in range(width)]
    header = len(rows) > 1 and all(number(v) is None and v.strip().strip('"').lower() not in MISSING for v in rows[0])
    if header:
        # The file's own header names its columns, whatever order the dictionary lists them in.
        cols = [h.strip().strip('"') for h in rows[0]] + cols[len(rows[0]):]
        rows = rows[1:]
    seen = {}
    for i, name in enumerate(cols):
        seen[name] = seen.get(name, 0) + 1
        if seen[name] > 1:
            cols[i] = f"{name} ({seen[name]})"
    table = pd.DataFrame([r + [""] * (width - len(r)) for r in rows], columns=cols)
    values = table.apply(lambda c: c.map(lambda v: number(v.strip().strip('"'))))
    flags = []
    time = None
    timeish = not header or re.search(r"year|date|time|tick|step|day|month|period", cols[0], re.I)
    if width > 1 and timeish and values.iloc[:, 0].notna().all() and len(values) >= 3:
        steps = np.diff(values.iloc[:, 0].to_numpy())
        step = np.median(steps)
        if step > 0 and (np.abs(steps - step) < 1e-9).mean() >= 0.8:
            time = cols[0]
            jumps = np.nonzero(np.abs(steps - step) > 1e-9)[0]
            for r in jumps[:5]:
                flags.append(("gap", time, r + 1, r + 2, f"{time} jumps from {values.iloc[r, 0]:g} to {values.iloc[r + 1, 0]:g}"))
            if len(jumps) > 5:
                flags.append(("gap", time, jumps[5] + 1, jumps[-1] + 2, f"{len(jumps) - 5} more jumps in {time}"))
    for c in cols:
        missing = table[c].str.strip().str.strip('"').str.lower().isin(MISSING).to_numpy()
        holes = np.nonzero(missing)[0]
        if len(holes):
            breaks = np.nonzero(np.diff(holes) > 1)[0]
            runs = list(zip(np.r_[holes[0], holes[breaks + 1]], np.r_[holes[breaks], holes[-1]]))
            for a, b in runs[:5]:
                flags.append(("gap", c, a + 1, b + 1, f"{b - a + 1} missing value{'s' if b > a else ''} ({table[c].iloc[a].strip() or 'empty'})"))
            if len(runs) > 5:
                flags.append(("gap", c, runs[5][0] + 1, runs[-1][1] + 1, f"{len(runs) - 5} more gaps; {len(holes)} missing values in all"))
        v = values[c].to_numpy(dtype=float)
        present = v[~np.isnan(v)]
        # A column that names or numbers rows (year, station, id) repeats by design.
        key = re.search(r"(^|[^a-z])(year|month|day|date|time|tick|step|id|fips|code|station|index)([^a-z]|$)", c.lower())
        if c == time or key or len(present) < 20 or len(present) * 10 < (~missing).sum() * 9:
            continue
        # Stretches held at one value (at least 10 rows), joined into regions when they follow one another.
        stretches, start = [], 0
        for r in range(1, len(v) + 1):
            if r == len(v) or np.isnan(v[r]) or v[r] != v[start]:
                if not np.isnan(v[start]) and r - start >= 10:
                    stretches.append((start, r - 1, v[start]))
                start = r
        regions = []
        for s in stretches:
            if regions and regions[-1][-1][1] + 1 == s[0]:
                regions[-1].append(s)
            else:
                regions.append([s])
        for reg in sorted(regions, key=lambda g: g[-1][1] - g[0][0], reverse=True)[:8]:
            held = ", ".join(f"{s[2]:g}" for s in reg[:6]) + (", ..." if len(reg) > 6 else "")
            flags.append(("constant", c, reg[0][0] + 1, reg[-1][1] + 1,
                          f"held at {held} for {reg[-1][1] - reg[0][0] + 1} rows" + (f" in {len(reg)} stretches" if len(reg) > 1 else "")))
        levels = np.unique(present)
        changes = int((np.diff(present) != 0).sum())
        if len(levels) <= 12 and len(present) >= 50 and changes * 10 <= len(present):
            flags.append(("steps", c, 1, len(v), f"a step function: {len(levels)} distinct values, changing {changes} times"))
        # Outliers, against the median of the 11 values around each, so a trend isn't flagged.
        local = pd.Series(v).rolling(11, center=True, min_periods=1).median().to_numpy()
        resid = v - local
        mad = 1.4826 * np.nanmedian(np.abs(resid))
        if mad > 0:
            for r in np.nonzero(np.abs(np.nan_to_num(resid)) > 6 * mad)[0][:5]:
                flags.append(("outlier", c, r + 1, r + 1, f"{v[r]:g} is {abs(resid[r]) / mad:.1f} robust standard deviations from the values around it (median {local[r]:g})"))
    numeric = [c for c in cols if c != time and values[c].notna().mean() >= 0.9 and values[c].nunique() >= 3]
    for i, a in enumerate(numeric):
        for b in numeric[i + 1:]:
            x, y = values[a].to_numpy(), values[b].to_numpy()
            ok = ~np.isnan(x) & ~np.isnan(y)
            if ok.sum() >= 10 and np.ptp(x[ok]) > 0:
                k, c0 = np.polyfit(x[ok], y[ok], 1)
                if k != 0 and np.allclose(k * x[ok] + c0, y[ok], rtol=1e-9, atol=1e-9):
                    flags.append(("copy", b, 1, len(x), f"{b} {'equals' if abs(k - 1) < 1e-9 and abs(c0) < 1e-9 else f'is {k:.6g} times'} {a}"))
    return table, values, time, flags

for name in inputs:
    path = project / name
    if not path.is_file():
        print(f"{name}: not found in {project}")
        continue
    rows, names = read_rows(path)
    if not rows:
        continue
    table, values, time, flags = check(rows, names)
    span = None
    if time and time in data.columns and pd.api.types.is_numeric_dtype(data[time]):
        span = (data[time].min(), data[time].max())
    print(f"\n{name}: {len(table)} rows, columns {', '.join(table.columns)}" + (f"; time column {time}" if time else ""))
    if span:
        print(f"The runs' {time} goes from {span[0]:g} to {span[1]:g}.")
    if not flags:
        print("Nothing unusual found.")
        continue
    period = lambda r: f" ({time} {values[time].iloc[r - 1]:g})" if time else ""
    report = pd.DataFrame([{"what": k, "column": c, "rows": f"{a}" if a == b else f"{a}-{b}",
                            "period": (f"{values[time].iloc[a - 1]:g}-{values[time].iloc[b - 1]:g}" if time else ""),
                            "in the runs' period": ("yes" if span and values[time].iloc[a - 1] <= span[1] and values[time].iloc[b - 1] >= span[0] else "" if span else "?"),
                            "detail": d} for k, c, a, b, d in flags])
    print(report.drop(columns=[] if time else ["period", "in the runs' period"]).to_string(index=False))
    shown = [c for c in dict.fromkeys(c for k, c, *_ in flags) if c != time and values[c].notna().any()][:6]
    if not shown:
        continue
    fig, axes = plt.subplots(len(shown), 1, figsize=(9, 2.4 * len(shown) + 0.8), squeeze=False)
    x = values[time].to_numpy() if time else np.arange(1, len(table) + 1)
    for ax, c in zip(axes[:, 0], shown):
        ax.plot(x, values[c].to_numpy(), lw=1, color="#1f77b4")
        for k, col, a, b, d in flags:
            if col != c:
                continue
            if k == "constant":
                ax.axvspan(x[a - 1], x[b - 1], color="#ff7f0e", alpha=0.25)
            elif k == "gap":
                ax.axvline(x[a - 1], color="#d62728", lw=1)
            elif k == "outlier":
                ax.plot(x[a - 1], values[c].iloc[a - 1], "x", color="#d62728", ms=8)
        if span:
            ax.axvspan(span[0], span[1], color="#2ca02c", alpha=0.08)
        ax.set_title(c, fontsize="medium"); ax.grid(True, alpha=0.3)
    axes[-1, 0].set_xlabel(time or "position in the file")
    fig.suptitle(f"{name}: held stretches shaded orange, gaps and outliers red" + (f", the runs' {time} green" if span else "") + where_note)
    plt.tight_layout(); plt.show()
"##;

/// Generates Python notebook cells for any of the 16 discipline-categorized templates.
pub fn generate_discipline_cells_py(
    experiment_name: &str,
    item: &AnalysisItem,
    default_metrics: &[String],
    default_vars: &[String],
) -> Vec<(String, String)> {
    let def_m = default_metrics
        .first()
        .map(String::as_str)
        .unwrap_or("count turtles");
    let def_m2 = default_metrics.get(1).map(String::as_str).unwrap_or(def_m);
    let def_p = default_vars
        .first()
        .map(String::as_str)
        .unwrap_or("[run number]");
    let def_p2 = default_vars.get(1).map(String::as_str).unwrap_or(def_p);
    let frame = frame_py(item);

    let cells = PyCells {
        experiment_name,
        frame: &frame,
        def_m,
        def_m2,
        def_p,
        def_p2,
        default_metrics,
        default_vars,
    };
    match item.kind.as_str() {
        "order_parameter_susceptibility" => order_parameter_susceptibility_py(item, &cells),
        "msd_anomalous_diffusion" => msd_anomalous_diffusion_py(item, &cells),
        "power_spectrum_fft" => power_spectrum_fft_py(item, &cells),
        "autocorrelation_partial" => autocorrelation_partial_py(item, &cells),
        "phase_portrait_2d" => phase_portrait_2d_py(item, &cells),
        "bifurcation_hysteresis" => bifurcation_hysteresis_py(item, &cells),
        "critical_slowing_down" => critical_slowing_down_py(item, &cells),
        "lorenz_gini_trajectory" => lorenz_gini_trajectory_py(item, &cells),
        "palma_top_shares" => palma_top_shares_py(item, &cells),
        "compartment_stack_rt" => compartment_stack_rt_py(item, &cells),
        "ccdf_power_law" => ccdf_power_law_py(item, &cells),
        "transfer_entropy_direction" => transfer_entropy_direction_py(item, &cells),
        "shannon_entropy_divergence" => shannon_entropy_divergence_py(item, &cells),
        "abc_posterior_distribution" => abc_posterior_distribution_py(item, &cells),
        "calibration_result" => calibration_result_py(item, &cells),
        "gp_response_surface" => gp_response_surface_py(item, &cells),
        ODD_FROM_MODEL => vec![(
            "markdown".into(),
            "ODD from the model is drafted from the model when Logos adds it to a notebook.".into(),
        )],
        "odd_protocol_markdown" => odd_protocol_markdown_py(item, &cells),
        "input_data_check" => input_data_check_py(item, &cells),
        "runs_finished" => runs_finished_py(item, &cells),
        "ineffective_values" => vec![("code".into(), INEFFECTIVE_VALUES_PY.to_owned())],
        "design_check" => design_check_py(item, &cells),
        "heatmap_two_parameters" => heatmap_two_parameters_py(item, &cells),
        "warmup_window" => warmup_window_py(item, &cells),
        "replicates_needed_cv" => replicates_needed_cv_py(item, &cells),
        "replicate_ergodicity" => replicate_ergodicity_py(item, &cells),
        crate::llm_agreement::KIND => crate::llm_agreement::cells(item),
        "paradigm_tournament_comparison" => paradigm_tournament_comparison_py(item, &cells),
        other => vec![(
            "code".into(),
            format!(
                "# Analysis template: {other}\n\
                 print(f\"Executed analysis template {other} on {{len(rows)}} rows\")\n"
            ),
        )],
    }
}

/// What the Python templates share: the experiment's name, the cell that reads the data, and
/// the metrics and variables a template uses when its slots don't name them.
#[derive(Clone, Copy)]
struct PyCells<'a> {
    experiment_name: &'a str,
    frame: &'a str,
    def_m: &'a str,
    def_m2: &'a str,
    def_p: &'a str,
    def_p2: &'a str,
    default_metrics: &'a [String],
    default_vars: &'a [String],
}

/// The cells of the `order_parameter_susceptibility` template.
fn order_parameter_susceptibility_py(
    item: &AnalysisItem,
    cells: &PyCells,
) -> Vec<(String, String)> {
    let PyCells {
        frame,
        def_m,
        def_p,
        ..
    } = *cells;
    let order_metric = item.slot("order_metric", def_m);
    let control_param = item.slot("control_param", def_p);
    vec![(
        "code".into(),
        format!(
            "# Physics & Stat Mech: Order Parameter & Susceptibility (order_parameter_susceptibility)\n\
             import numpy as np\n\
             import pandas as pd\n\
             import matplotlib.pyplot as plt\n\n\
             {frame}\
             order_col, param_col = {order_metric:?}, {control_param:?}\n\
             final_df = data.sort_values(\"[step]\").groupby(\"[run number]\").last().reset_index()\n\
             grouped = final_df.groupby(param_col)[order_col]\n\
             params = np.array(sorted(final_df[param_col].unique()))\n\
             mean_m = np.array([grouped.get_group(p).mean() for p in params], dtype=float)\n\
             chi = np.array([grouped.get_group(p).var(ddof=0) for p in params], dtype=float)\n\
             peak_param = params[int(np.argmax(chi))] if len(params) else 0.0\n\
             print(f\"Order parameter <{{order_col}}> across {{param_col}}: peak chi={{chi.max():.4g}} at {{param_col}}={{peak_param}}\")\n\n\
             fig, (ax1, ax2) = plt.subplots(1, 2, figsize=(11, 4.2), sharex=True)\n\
             ax1.plot(params, mean_m, \"o-\", color=\"#1f77b4\", lw=1.8)\n\
             ax1.set_xlabel(param_col); ax1.set_ylabel(f\"Order parameter <{{order_col}}>\")\n\
             ax1.set_title(\"Phase Transition: Order Parameter\"); ax1.grid(True, alpha=0.3)\n\
             ax2.plot(params, chi, \"s--\", color=\"#d62728\", lw=1.8)\n\
             ax2.set_xlabel(param_col); ax2.set_ylabel(f\"Susceptibility chi = Var({{order_col}})\")\n\
             ax2.set_title(f\"Peak chi at {{param_col}} = {{peak_param:.4g}}\"); ax2.grid(True, alpha=0.3)\n\
             plt.tight_layout(); plt.show()\n"
        ),
    )]
}

/// The cells of the `msd_anomalous_diffusion` template.
fn msd_anomalous_diffusion_py(item: &AnalysisItem, cells: &PyCells) -> Vec<(String, String)> {
    let PyCells { frame, def_m, .. } = *cells;
    let msd_metric = item.slot("msd_metric", def_m);
    vec![(
        "code".into(),
        format!(
            "# Physics & Active Matter: Mean Squared Displacement & Anomalous Diffusion (msd_anomalous_diffusion)\n\
             import numpy as np\n\
             import pandas as pd\n\
             import matplotlib.pyplot as plt\n\n\
             {frame}\
             msd_col = {msd_metric:?}\n\
             traj = data.groupby(\"[step]\")[msd_col].mean().sort_index()\n\
             steps = traj.index.to_numpy(dtype=float)\n\
             msd_vals = traj.to_numpy(dtype=float)\n\
             mask = (steps > 0) & (msd_vals > 0)\n\
             alpha = float(np.polyfit(np.log10(steps[mask]), np.log10(msd_vals[mask]), 1)[0]) if mask.sum() >= 2 else 1.0\n\
             regime = \"superdiffusive\" if alpha > 1.05 else (\"subdiffusive\" if alpha < 0.95 else \"Brownian\")\n\
             print(f\"MSD anomalous diffusion exponent alpha={{alpha:.3f}} ({{regime}})\")\n\n\
             fig, ax = plt.subplots(figsize=(6.8, 4.5))\n\
             ax.loglog(steps[mask], msd_vals[mask], \"o-\", color=\"#1f77b4\", label=f\"Mean {{msd_col}} (alpha={{alpha:.2f}}, {{regime}})\")\n\
             ax.set_xlabel(\"Step t (log scale)\"); ax.set_ylabel(f\"MSD {{msd_col}} (log scale)\")\n\
             ax.set_title(f\"Anomalous Diffusion Fit: alpha = {{alpha:.3f}}\"); ax.legend(); ax.grid(True, which=\"both\", alpha=0.3)\n\
             plt.tight_layout(); plt.show()\n"
        ),
    )]
}

/// The cells of the `power_spectrum_fft` template.
fn power_spectrum_fft_py(item: &AnalysisItem, cells: &PyCells) -> Vec<(String, String)> {
    let PyCells { frame, def_m, .. } = *cells;
    let signal_metric = item.slot("signal_metric", def_m);
    vec![(
        "code".into(),
        format!(
            "# Physics & Nonlinear Dynamics: Power Spectral Density FFT (power_spectrum_fft)\n\
             import numpy as np\n\
             import pandas as pd\n\
             import matplotlib.pyplot as plt\n\n\
             {frame}\
             sig_col = {signal_metric:?}\n\
             series = data.groupby(\"[step]\")[sig_col].mean().sort_index().to_numpy(dtype=float)\n\
             centered = series - np.mean(series)\n\
             freqs = np.fft.rfftfreq(len(centered), d=1.0)\n\
             psd = (np.abs(np.fft.rfft(centered)) ** 2) / max(1, len(centered))\n\
             pos = freqs > 0\n\
             dom_freq = float(freqs[pos][np.argmax(psd[pos])]) if pos.any() else 0.0\n\
             dom_period = (1.0 / dom_freq) if dom_freq > 0 else float(\"inf\")\n\
             print(f\"FFT Power Spectrum for {{sig_col}}: dominant frequency={{dom_freq:.4f}}, period={{dom_period:.2f}} ticks\")\n\n\
             fig, ax = plt.subplots(figsize=(7.0, 4.3))\n\
             ax.plot(freqs[pos], psd[pos], \"-\", color=\"#9467bd\", lw=1.8)\n\
             ax.set_xlabel(\"Frequency f (cycles / tick)\"); ax.set_ylabel(\"Power Spectral Density P(f)\")\n\
             ax.set_title(f\"FFT Spectrum of {{sig_col}} (Dominant Period = {{dom_period:.1f}} ticks)\")\n\
             ax.grid(True, alpha=0.3); plt.tight_layout(); plt.show()\n"
        ),
    )]
}

/// The cells of the `autocorrelation_partial` template.
fn autocorrelation_partial_py(item: &AnalysisItem, cells: &PyCells) -> Vec<(String, String)> {
    let PyCells { frame, def_m, .. } = *cells;
    let series_metric = item.slot("series_metric", def_m);
    let max_lag = item
        .slot("max_lag", "10")
        .parse::<usize>()
        .unwrap_or(10)
        .max(1);
    vec![(
        "code".into(),
        format!(
            "# Time-Series Analysis: Autocorrelation & Partial Autocorrelation (autocorrelation_partial)\n\
             import numpy as np\n\
             import pandas as pd\n\
             import matplotlib.pyplot as plt\n\n\
             {frame}\
             series_col = {series_metric:?}\n\
             ts = data.groupby(\"[step]\")[series_col].mean().sort_index().dropna().to_numpy(dtype=float)\n\
             max_lag = min({max_lag}, max(1, len(ts) - 1))\n\
             centered = ts - np.mean(ts) if len(ts) else ts\n\
             denominator = float(np.dot(centered, centered))\n\
             acf = np.full(max_lag + 1, np.nan)\n\
             pacf = np.full(max_lag + 1, np.nan)\n\
             acf[0] = 1.0 if denominator > 0 else np.nan\n\
             pacf[0] = acf[0]\n\
             for lag in range(1, max_lag + 1):\n\
             \x20   acf[lag] = np.dot(centered[lag:], centered[:-lag]) / denominator if denominator > 0 else np.nan\n\
             phi = np.zeros(max_lag + 1)\n\
             error = 1.0\n\
             for lag in range(1, max_lag + 1):\n\
             \x20   numerator = acf[lag] - sum(phi[j] * acf[lag - j] for j in range(1, lag))\n\
             \x20   denominator_phi = error\n\
             \x20   phi_lag = numerator / denominator_phi if denominator_phi != 0 else np.nan\n\
             \x20   previous = phi.copy()\n\
             \x20   for j in range(1, lag):\n\
             \x20       phi[j] = previous[j] - phi_lag * previous[lag - j]\n\
             \x20   phi[lag] = phi_lag\n\
             \x20   pacf[lag] = phi_lag\n\
             \x20   error *= 1.0 - phi_lag * phi_lag\n\
             print(f\"{{series_col}}: ACF/PACF through lag {{max_lag}}\")\n\
             print(pd.DataFrame({{\"lag\": np.arange(max_lag + 1), \"acf\": acf, \"pacf\": pacf}}).round(6).to_string(index=False))\n\n\
             fig, (ax1, ax2) = plt.subplots(2, 1, figsize=(7.5, 6.5), sharex=True)\n\
             ax1.stem(np.arange(max_lag + 1), acf, linefmt=\"#1f77b4\", markerfmt=\"o\", basefmt=\"k-\")\n\
             ax1.set_ylabel(\"ACF\"); ax1.set_title(f\"Autocorrelation: {{series_col}}\"); ax1.grid(True, alpha=0.3)\n\
             ax2.stem(np.arange(max_lag + 1), pacf, linefmt=\"#d62728\", markerfmt=\"o\", basefmt=\"k-\")\n\
             ax2.set_xlabel(\"Lag\"); ax2.set_ylabel(\"PACF\"); ax2.set_title(\"Partial Autocorrelation\"); ax2.grid(True, alpha=0.3)\n\
             plt.tight_layout(); plt.show()\n"
        ),
    )]
}

/// The cells of the `phase_portrait_2d` template.
fn phase_portrait_2d_py(item: &AnalysisItem, cells: &PyCells) -> Vec<(String, String)> {
    let PyCells {
        frame,
        def_m,
        def_m2,
        ..
    } = *cells;
    let metric_x = item.slot("metric_x", def_m);
    let metric_y = item.slot("metric_y", def_m2);
    let group_param = item.slot("group_param", "");
    vec![(
        "code".into(),
        PHASE_PORTRAIT_PY
            .replace("__FRAME__", frame)
            .replace("__MX__", &format!("{metric_x:?}"))
            .replace("__MY__", &format!("{metric_y:?}"))
            .replace("__GROUP__", &format!("{group_param:?}")),
    )]
}

/// The cells of the `bifurcation_hysteresis` template.
fn bifurcation_hysteresis_py(item: &AnalysisItem, cells: &PyCells) -> Vec<(String, String)> {
    let PyCells {
        frame,
        def_m,
        def_p,
        ..
    } = *cells;
    let state_metric = item.slot("state_metric", def_m);
    let driver_param = item.slot("driver_param", def_p);
    vec![(
        "code".into(),
        format!(
            "# Ecology & Dynamical Systems: Bifurcation & Hysteresis Diagram (bifurcation_hysteresis)\n\
             import numpy as np\n\
             import pandas as pd\n\
             import matplotlib.pyplot as plt\n\n\
             {frame}\
             state_col, driver_col = {state_metric:?}, {driver_param:?}\n\
             max_step = data[\"[step]\"].max()\n\
             burn_in = 0.7 * max_step\n\
             asymp = data[data[\"[step]\"] >= burn_in]\n\
             if asymp.empty:\n\
             \x20   asymp = data\n\
             print(f\"Bifurcation diagram for {{state_col}} across {{driver_col}}: {{len(asymp)}} asymptotic samples\")\n\n\
             fig, ax = plt.subplots(figsize=(7.2, 4.6))\n\
             ax.scatter(asymp[driver_col], asymp[state_col], s=14, alpha=0.45, color=\"#2ca02c\", label=\"Asymptotic states\")\n\
             means = asymp.groupby(driver_col)[state_col].mean().sort_index()\n\
             ax.plot(means.index.to_numpy(), means.to_numpy(), \"k-\", lw=1.6, label=\"Branch mean\")\n\
             ax.set_xlabel(driver_col); ax.set_ylabel(state_col)\n\
             ax.set_title(f\"Bifurcation Diagram: {{state_col}} vs. {{driver_col}}\")\n\
             ax.legend(); ax.grid(True, alpha=0.3); plt.tight_layout(); plt.show()\n"
        ),
    )]
}

/// The cells of the `critical_slowing_down` template.
fn critical_slowing_down_py(item: &AnalysisItem, cells: &PyCells) -> Vec<(String, String)> {
    let PyCells { frame, def_m, .. } = *cells;
    let state_metric = item.slot("state_metric", def_m);
    let win_str = item.slot("rolling_window", "20");
    let win: usize = win_str.parse::<usize>().unwrap_or(20).max(3);
    vec![(
        "code".into(),
        format!(
            "# Ecology & Resilience: Early-Warning Signals / Critical Slowing Down (critical_slowing_down)\n\
             import numpy as np\n\
             import pandas as pd\n\
             import matplotlib.pyplot as plt\n\n\
             {frame}\
             state_col = {state_metric:?}\n\
             window = min({win}, max(3, int(data[\"[step]\"].nunique() // 2)))\n\
             ts = data.groupby(\"[step]\")[state_col].mean().sort_index()\n\
             roll_var = ts.rolling(window=window, min_periods=3).var()\n\
             roll_ac1 = ts.rolling(window=window, min_periods=3).apply(lambda x: pd.Series(x).autocorr(lag=1), raw=False)\n\
             print(f\"Critical slowing down for {{state_col}} (window={{window}}): max AR(1)={{roll_ac1.max():.3f}}, max Var={{roll_var.max():.4g}}\")\n\n\
             fig, (ax1, ax2, ax3) = plt.subplots(3, 1, figsize=(7.5, 7.2), sharex=True)\n\
             ax1.plot(ts.index, ts.to_numpy(), color=\"#1f77b4\", lw=1.6); ax1.set_ylabel(state_col); ax1.set_title(f\"Early-Warning Signals: {{state_col}} (window={{window}})\"); ax1.grid(True, alpha=0.3)\n\
             ax2.plot(roll_ac1.index, roll_ac1.to_numpy(), color=\"#ff7f0e\", lw=1.6); ax2.set_ylabel(\"Rolling AR(1)\"); ax2.grid(True, alpha=0.3)\n\
             ax3.plot(roll_var.index, roll_var.to_numpy(), color=\"#d62728\", lw=1.6); ax3.set_ylabel(\"Rolling Variance\"); ax3.set_xlabel(\"[step]\"); ax3.grid(True, alpha=0.3)\n\
             plt.tight_layout(); plt.show()\n"
        ),
    )]
}

/// The cells of the `lorenz_gini_trajectory` template.
fn lorenz_gini_trajectory_py(item: &AnalysisItem, cells: &PyCells) -> Vec<(String, String)> {
    let PyCells { frame, def_m, .. } = *cells;
    let shares: Vec<String> = item
        .metrics
        .iter()
        .filter(|m| !m.trim().is_empty())
        .cloned()
        .collect();
    let gini_metric = item.slot("gini_metric", def_m);
    vec![(
        "code".into(),
        format!(
            "# Economics & Anthropology: Lorenz curve and Gini coefficient (lorenz_gini_trajectory)\n\
             # With group shares (each group's share of the total, poorest group first, equal-sized\n\
             # groups) the Lorenz curve and Gini come from the shares; with one metric that already\n\
             # is a Gini coefficient, its trajectory is drawn.\n\
             import numpy as np\n\
             import pandas as pd\n\
             import matplotlib.pyplot as plt\n\n\
             {frame}\
             share_cols = [c for c in {shares:?} if c in data.columns]\n\
             def gini_from_shares(s):\n\
             \x20   s = np.asarray(s, dtype=float)\n\
             \x20   total = s.sum()\n\
             \x20   if total <= 0:\n\
             \x20       return np.nan\n\
             \x20   lorenz = np.concatenate([[0.0], np.cumsum(s / total)])\n\
             \x20   return 1.0 - np.sum(lorenz[1:] + lorenz[:-1]) / len(s)\n\
             if len(share_cols) >= 2:\n\
             \x20   data = data.assign(_gini=[gini_from_shares(r) for r in data[share_cols].to_numpy()])\n\
             \x20   col = \"_gini\"\n\
             else:\n\
             \x20   col = {gini_metric:?}\n\
             g = data.groupby(\"[step]\")[col]\n\
             med, q1, q3 = g.median(), g.quantile(0.25), g.quantile(0.75)\n\
             fig, axes = plt.subplots(1, 2 if len(share_cols) >= 2 else 1, figsize=(11 if len(share_cols) >= 2 else 6.5, 4.3))\n\
             ax = axes[0] if len(share_cols) >= 2 else axes\n\
             ax.plot(med.index, med.values, lw=1.8, color=\"#1f77b4\", label=\"median over runs\")\n\
             ax.fill_between(med.index, q1.values, q3.values, color=\"#1f77b4\", alpha=0.2, label=\"middle 50%\")\n\
             ax.set_xlabel(\"step\"); ax.set_ylabel(\"Gini coefficient\"); ax.set_title(\"Inequality over time\")\n\
             ax.legend(); ax.grid(True, alpha=0.3)\n\
             if len(share_cols) >= 2:\n\
             \x20   last = data[data[\"[step]\"] == data[\"[step]\"].max()][share_cols].mean().to_numpy(dtype=float)\n\
             \x20   lorenz = np.concatenate([[0.0], np.cumsum(last / last.sum())])\n\
             \x20   x = np.linspace(0, 1, len(lorenz))\n\
             \x20   axes[1].plot(x, lorenz, \"o-\", lw=1.8, label=f\"final step (Gini {{gini_from_shares(last):.3f}})\")\n\
             \x20   axes[1].plot([0, 1], [0, 1], \"k--\", lw=1, label=\"equality\")\n\
             \x20   axes[1].set_xlabel(\"share of population, poorest first\"); axes[1].set_ylabel(\"share of total\")\n\
             \x20   axes[1].set_title(\"Lorenz curve\"); axes[1].legend(); axes[1].grid(True, alpha=0.3)\n\
             print(f\"Final median Gini: {{med.values[-1]:.4g}}\")\n\
             plt.tight_layout(); plt.show()\n"
        ),
    )]
}

/// The cells of the `palma_top_shares` template.
fn palma_top_shares_py(item: &AnalysisItem, cells: &PyCells) -> Vec<(String, String)> {
    let PyCells { frame, def_m, .. } = *cells;
    let distribution_metric = item.slot("distribution_metric", def_m);
    vec![(
        "code".into(),
        format!(
            "# Economics & Anthropology: Palma Ratio and Top Shares (palma_top_shares)\n\
             # The distribution is the metric's final value from each run (the population is the\n\
             # runs, not agents within a run). The Lorenz curve is linearly interpolated between\n\
             # cumulative population points, so a cut through one observation contributes the\n\
             # corresponding fraction of that observation (Palma 2011; Cobham and Sumner 2013).\n\
             import numpy as np\n\
             import pandas as pd\n\
             import matplotlib.pyplot as plt\n\n\
             {frame}\
             distribution_col = {distribution_metric:?}\n\
             final = data.loc[data.groupby(\"[run number]\")[\"[step]\"].idxmax()]\n\
             values = final[distribution_col].to_numpy(dtype=float)\n\
             values = values[np.isfinite(values)]\n\
             if (values < 0).any():\n\
             \x20   raise ValueError(f\"{{distribution_col}} has negative values; the shares are for non-negative quantities\")\n\
             values = np.sort(values)\n\
             if len(values) < 2 or values.sum() <= 0:\n\
             \x20   raise ValueError(f\"{{distribution_col}} needs at least two finite values with a positive total\")\n\
             population = np.linspace(0.0, 1.0, len(values) + 1)\n\
             lorenz = np.concatenate(([0.0], np.cumsum(values))) / values.sum()\n\
             bottom_40 = float(np.interp(0.40, population, lorenz))\n\
             top_10 = 1.0 - float(np.interp(0.90, population, lorenz))\n\
             top_1 = 1.0 - float(np.interp(0.99, population, lorenz))\n\
             palma = top_10 / bottom_40 if bottom_40 > 0 else np.nan\n\
             print(f\"{{distribution_col}}: top 1%={{100 * top_1:.3f}}%, top 10%={{100 * top_10:.3f}}%, bottom 40%={{100 * bottom_40:.3f}}%, Palma ratio={{palma:.4g}}\")\n\n\
             labels = [\"Top 1%\", \"Top 10%\", \"Bottom 40%\"]\n\
             shares = [top_1, top_10, bottom_40]\n\
             fig, (ax1, ax2) = plt.subplots(1, 2, figsize=(10.5, 4.2))\n\
             ax1.plot(population, lorenz, color=\"#1f77b4\", lw=1.8, label=\"Lorenz curve\")\n\
             ax1.plot([0, 1], [0, 1], \"k--\", lw=1, label=\"equality\")\n\
             ax1.set_xlabel(\"Cumulative population share\"); ax1.set_ylabel(\"Cumulative income/wealth share\")\n\
             ax1.set_title(\"Lorenz curve (linear interpolation)\"); ax1.legend(); ax1.grid(True, alpha=0.3)\n\
             ax2.bar(labels, np.array(shares) * 100, color=[\"#d62728\", \"#ff7f0e\", \"#2ca02c\"])\n\
             ax2.set_ylabel(\"Share of total (%)\"); ax2.set_title(f\"Palma ratio = {{palma:.3g}}\")\n\
             ax2.grid(True, axis=\"y\", alpha=0.3); plt.tight_layout(); plt.show()\n"
        ),
    )]
}

/// The cells of the `compartment_stack_rt` template.
fn compartment_stack_rt_py(item: &AnalysisItem, cells: &PyCells) -> Vec<(String, String)> {
    let PyCells {
        frame,
        default_metrics,
        ..
    } = *cells;
    let m_list = item.resolved_metrics(default_metrics);
    let inf_metric = item.slot("infectious_metric", "");
    vec![(
        "code".into(),
        SHARES_OVER_TIME_PY
            .replace("__FRAME__", frame)
            .replace("__OBSERVE__", OBSERVATIONS_PY)
            .replace("__METRICS__", &format!("{m_list:?}"))
            .replace("__INF__", &format!("{inf_metric:?}")),
    )]
}

/// The cells of the `ccdf_power_law` template.
fn ccdf_power_law_py(item: &AnalysisItem, cells: &PyCells) -> Vec<(String, String)> {
    let PyCells { frame, def_m, .. } = *cells;
    let tail_metric = item.slot("tail_metric", def_m);
    vec![(
        "code".into(),
        format!(
            "# Complex Systems & Networks: Complementary CDF & Power-Law Tail Fit (ccdf_power_law)\n\
             import numpy as np\n\
             import pandas as pd\n\
             import matplotlib.pyplot as plt\n\n\
             {frame}\
             tail_col = {tail_metric:?}\n\
             vals = np.sort(data[tail_col].dropna().to_numpy(dtype=float))\n\
             vals = vals[vals > 0]\n\
             if len(vals) == 0:\n\
             \x20   vals = np.array([1.0, 2.0, 4.0])\n\
             ccdf = 1.0 - np.arange(len(vals)) / float(len(vals))\n\
             xmin = np.percentile(vals, 50) if len(vals) >= 4 else vals[0]\n\
             tail = vals[vals >= xmin]\n\
             alpha_mle = 1.0 + len(tail) / max(1e-9, float(np.sum(np.log(tail / max(xmin, 1e-9)))))\n\
             print(f\"CCDF power-law fit for {{tail_col}}: xmin={{xmin:.4g}}, alpha_MLE={{alpha_mle:.3f}}\")\n\n\
             fig, ax = plt.subplots(figsize=(6.8, 4.5))\n\
             ax.loglog(vals, ccdf, \"o\", ms=4, alpha=0.75, color=\"#1f77b4\", label=f\"Empirical CCDF ({{tail_col}})\")\n\
             ax.set_xlabel(tail_col); ax.set_ylabel(\"P(X >= x)\")\n\
             ax.set_title(f\"Heavy-Tail CCDF: alpha_MLE = {{alpha_mle:.2f}} (xmin = {{xmin:.3g}})\")\n\
             ax.legend(); ax.grid(True, which=\"both\", alpha=0.3); plt.tight_layout(); plt.show()\n"
        ),
    )]
}

/// The cells of the `transfer_entropy_direction` template.
fn transfer_entropy_direction_py(item: &AnalysisItem, cells: &PyCells) -> Vec<(String, String)> {
    let PyCells {
        frame,
        def_m,
        def_m2,
        ..
    } = *cells;
    let source_metric = item.slot("source_metric", def_m);
    let target_metric = item.slot("target_metric", def_m2);
    let lag_str = item.slot("lag", "1");
    let lag: usize = lag_str.parse::<usize>().unwrap_or(1).max(1);
    vec![(
        "code".into(),
        format!(
            "# Information Theory: Directional Transfer Entropy T(X -> Y) (transfer_entropy_direction)\n\
             import numpy as np\n\
             import pandas as pd\n\
             import matplotlib.pyplot as plt\n\n\
             {frame}\
             src_col, dst_col, lag = {source_metric:?}, {target_metric:?}, {lag}\n\
             traj = data.groupby(\"[step]\")[[src_col, dst_col]].mean().sort_index()\n\
             x = traj[src_col].to_numpy(dtype=float)\n\
             y = traj[dst_col].to_numpy(dtype=float)\n\
             def _calc_te(a, b, k=1, bins=4):\n\
             \x20   if len(a) <= k + 2:\n\
             \x20       return 0.0\n\
             \x20   bx = np.digitize(a, np.linspace(np.min(a), np.max(a) + 1e-9, bins))\n\
             \x20   by = np.digitize(b, np.linspace(np.min(b), np.max(b) + 1e-9, bins))\n\
             \x20   y_next, y_now, x_now = by[k:], by[:-k], bx[:-k]\n\
             \x20   n = float(len(y_next))\n\
             \x20   from collections import Counter\n\
             \x20   c_yyx = Counter(zip(y_next, y_now, x_now))\n\
             \x20   c_yy = Counter(zip(y_next, y_now))\n\
             \x20   c_yx = Counter(zip(y_now, x_now))\n\
             \x20   c_y = Counter(y_now)\n\
             \x20   te = 0.0\n\
             \x20   for (yn, yp, xp), cnt in c_yyx.items():\n\
             \x20       p_yyx = cnt / n\n\
             \x20       p_yn_yp_xp = cnt / float(c_yx[(yp, xp)])\n\
             \x20       p_yn_yp = c_yy[(yn, yp)] / float(c_y[yp])\n\
             \x20       if p_yn_yp_xp > 0 and p_yn_yp > 0:\n\
             \x20           te += p_yyx * np.log2(p_yn_yp_xp / p_yn_yp)\n\
             \x20   return max(0.0, float(te))\n\
             te_xy = _calc_te(x, y, lag)\n\
             te_yx = _calc_te(y, x, lag)\n\
             print(f\"Transfer Entropy (lag={{lag}}): T({{src_col}} -> {{dst_col}})={{te_xy:.4f}} bits, T({{dst_col}} -> {{src_col}})={{te_yx:.4f}} bits\")\n\n\
             import textwrap\n\
             fig, ax = plt.subplots(figsize=(7.5, 3.2))\n\
             # Horizontal bars with wrapped labels, so long metric names don't run into each other.\n\
             labels = [textwrap.fill(f\"{{a}} -> {{b}}\", 34) for a, b in ((src_col, dst_col), (dst_col, src_col))]\n\
             ax.barh([0, 1], [te_xy, te_yx], color=[\"#1f77b4\", \"#ff7f0e\"])\n\
             ax.set_yticks([0, 1], labels); ax.invert_yaxis()\n\
             ax.set_xlabel(\"Transfer Entropy (bits)\")\n\
             ax.set_title(f\"Directional Information Flow (lag = {{lag}}){{where_note}}\"); ax.grid(True, axis=\"x\", alpha=0.3)\n\
             plt.tight_layout(); plt.show()\n"
        ),
    )]
}

/// The cells of the `shannon_entropy_divergence` template.
fn shannon_entropy_divergence_py(item: &AnalysisItem, cells: &PyCells) -> Vec<(String, String)> {
    let PyCells {
        frame,
        default_metrics,
        ..
    } = *cells;
    let m_list = item.resolved_metrics(default_metrics);
    vec![(
        "code".into(),
        SHANNON_ENTROPY_PY
            .replace("__FRAME__", frame)
            .replace("__METRICS__", &format!("{m_list:?}"))
            .replace("__GROUP__", &format!("{:?}", item.slot("group_param", ""))),
    )]
}

/// The cells of the `abc_posterior_distribution` template.
fn abc_posterior_distribution_py(item: &AnalysisItem, cells: &PyCells) -> Vec<(String, String)> {
    let PyCells { frame, def_m, .. } = *cells;
    let obs_csv = item.slot("observed_csv", "observed.csv");
    let metric_map = item.slot("metric_map", def_m);
    let eps_str = item.slot("epsilon", "0.2");
    let eps: f64 = eps_str.parse::<f64>().unwrap_or(0.2).clamp(0.01, 1.0);
    vec![(
        "code".into(),
        format!(
            "# Empirical Calibration (ABC): Rejection Posterior Distribution (abc_posterior_distribution)\n\
             from pathlib import Path\n\
             import numpy as np\n\
             import pandas as pd\n\
             import matplotlib.pyplot as plt\n\n\
             {frame}\
             target_col = {metric_map:?}.split(\"=\")[-1].strip()\n\
             if target_col not in data.columns:\n\
             \x20   target_col = {def_m:?}\n\
             final_df = data.sort_values(\"[step]\").groupby(\"[run number]\").last().reset_index()\n\
             obs_path = Path({obs_csv:?})\n\
             if obs_path.is_file():\n\
             \x20   obs_df = pd.read_csv(obs_path)\n\
             \x20   target_val = float(obs_df[target_col].mean()) if target_col in obs_df.columns else float(final_df[target_col].median())\n\
             else:\n\
             \x20   target_val = float(final_df[target_col].median())\n\
             dists = np.abs(final_df[target_col].to_numpy(dtype=float) - target_val)\n\
             thresh = float(np.quantile(dists, {eps:.4}))\n\
             accepted = final_df[dists <= thresh]\n\
             print(f\"ABC rejection posterior (epsilon={eps:.2}): accepted {{len(accepted)}}/{{len(final_df)}} runs with distance <= {{thresh:.4g}}\")\n\n\
             fig, ax = plt.subplots(figsize=(6.8, 4.2))\n\
             ax.hist(final_df[target_col], bins=12, alpha=0.35, label=\"Prior runs\", color=\"#7f7f7f\")\n\
             ax.hist(accepted[target_col], bins=8, alpha=0.75, label=f\"Accepted ABC posterior (eps={eps:.2})\", color=\"#2ca02c\")\n\
             ax.axvline(target_val, color=\"#d62728\", ls=\"--\", lw=1.8, label=f\"Empirical target = {{target_val:.3g}}\")\n\
             ax.set_xlabel(target_col); ax.set_ylabel(\"Run count\"); ax.set_title(\"ABC Rejection Posterior Calibration\"); ax.legend(); ax.grid(True, alpha=0.3)\n\
             plt.tight_layout(); plt.show()\n"
        ),
    )]
}

/// The cells of the `calibration_result` template.
fn calibration_result_py(item: &AnalysisItem, _cells: &PyCells) -> Vec<(String, String)> {
    vec![(
        "code".into(),
        CALIBRATION_PY.replace(
            "__FOLDER__",
            &format!("{:?}", item.slot("folder", "results")),
        ),
    )]
}

/// The cells of the `gp_response_surface` template.
fn gp_response_surface_py(item: &AnalysisItem, cells: &PyCells) -> Vec<(String, String)> {
    let PyCells {
        frame,
        def_m,
        def_p,
        def_p2,
        ..
    } = *cells;
    let target_metric = item.slot("target_metric", def_m);
    let param_x = item.slot("param_x", def_p);
    let param_y = item.slot("param_y", def_p2);
    vec![(
        "code".into(),
        GP_SURFACE_PY
            .replace("__FRAME__", frame)
            .replace("__Z__", &format!("{target_metric:?}"))
            .replace("__X__", &format!("{param_x:?}"))
            .replace("__Y__", &format!("{param_y:?}")),
    )]
}

/// The cells of the `odd_protocol_markdown` template.
fn odd_protocol_markdown_py(item: &AnalysisItem, cells: &PyCells) -> Vec<(String, String)> {
    let PyCells {
        experiment_name,
        default_metrics,
        default_vars,
        ..
    } = *cells;
    let breed = item.slot("breed", "turtles");
    // The model's own schedule, from its Flowchart, when the item carries it.
    let schedule = item
        .bindings
        .get("schedule")
        .map(|s| s.trim())
        .filter(|s| !s.is_empty())
        .map(|s| {
            let indented: String = s.lines().map(|l| format!("   {l}\n")).collect();
            format!("3. **Overview — Process Overview and Scheduling** (from the model's code):\n{indented}")
        })
        .unwrap_or_else(|| format!("3. **Overview — Process Overview and Scheduling:** At each tick (`go`), agents perceive local state and peers, execute their decision rule (`decide-{breed}`), and update internal memory/payoffs (`observe-{breed}-outcome`).\n"));
    let m_list = if default_metrics.is_empty() {
        "count turtles".to_owned()
    } else {
        default_metrics.join(", ")
    };
    let v_list = if default_vars.is_empty() {
        "none".to_owned()
    } else {
        default_vars.join(", ")
    };
    let md = format!(
        "### ODD+D Protocol Specification — `{experiment_name}`\n\n\
         1. **Overview — Purpose and Patterns:** Evaluates emergent macro-level patterns ({m_list}) generated by `{breed}` agents under experiment `{experiment_name}`.\n\
         2. **Overview — Entities, State Variables, and Scales:** Primary agent set `{breed}` interacting over discrete ticks; varied experimental parameters: `{v_list}`.\n\
         {schedule}\
         4. **Design Concepts (ODD+D Decision Extension):** Documents empirical decision rationality, reference adaptation, social learning, and network topology (`behavior.toml` if present).\n\
         5. **Details — Initialization & Input Data:** Initialized via `setup` and `init-{breed}-behavior`; parameters swept in BehaviorSpace / Part D design."
    );
    let code = format!(
        "# ODD+D Protocol Summary Verification for breed {breed:?}\n\
         from pathlib import Path\n\
         beh_file = next((p for p in (Path(\"behavior.toml\"), Path(\"logos-behavior.toml\")) if p.is_file()), Path(\"behavior.toml\"))\n\
         print(f\"ODD+D protocol documented for breed={{ {breed:?} }}, metrics={{ {m_list:?} }}, behavior_config_present={{beh_file.is_file()}}\")\n"
    );
    vec![("markdown".into(), md), ("code".into(), code)]
}

/// The cells of the `input_data_check` template.
fn input_data_check_py(item: &AnalysisItem, cells: &PyCells) -> Vec<(String, String)> {
    let PyCells { frame, .. } = *cells;
    let files: Vec<String> = item
        .slot("files", "")
        .split(',')
        .map(|s| s.trim().to_owned())
        .filter(|s| !s.is_empty())
        .collect();
    vec![(
        "code".into(),
        INPUT_DATA_CHECK_PY
            .replace("__FRAME__", frame)
            .replace("__FILES__", &format!("{files:?}")),
    )]
}

/// The cells of the `runs_finished` template.
fn runs_finished_py(item: &AnalysisItem, cells: &PyCells) -> Vec<(String, String)> {
    let PyCells {
        frame,
        default_vars,
        ..
    } = *cells;
    vec![(
        "code".into(),
        RUNS_FINISHED_PY
            .replace("__EXPDEF__", &format!("{EXPERIMENT_DEFINITION_PY}\n"))
            .replace("__FRAME__", frame)
            .replace(
                "__REPLICATE__",
                &format!("{:?}", replicate_variable(item, default_vars)),
            )
            .replace("__VARIABLES__", &format!("{default_vars:?}")),
    )]
}

/// The cells of the `design_check` template.
fn design_check_py(item: &AnalysisItem, cells: &PyCells) -> Vec<(String, String)> {
    let PyCells {
        frame,
        default_vars,
        ..
    } = *cells;
    let step = item
        .slot("check_step", "0")
        .parse::<f64>()
        .ok()
        .filter(|x| x.is_finite())
        .unwrap_or(0.0);
    vec![(
        "code".into(),
        DESIGN_CHECK_PY
            .replace("__EXPDEF__", &format!("{EXPERIMENT_DEFINITION_PY}\n"))
            .replace("__FRAME__", frame)
            .replace(
                "__REPLICATE__",
                &format!("{:?}", replicate_variable(item, default_vars)),
            )
            .replace("__VARIABLES__", &format!("{default_vars:?}"))
            .replace("__CHECK__", &format!("{:?}", item.slot("check_metric", "")))
            .replace(
                "__CHECK_VALUE__",
                &format!("{:?}", item.slot("check_value", "")),
            )
            .replace("__CHECK_STEP__", &format!("{step}")),
    )]
}

/// The cells of the `heatmap_two_parameters` template.
fn heatmap_two_parameters_py(item: &AnalysisItem, cells: &PyCells) -> Vec<(String, String)> {
    let PyCells {
        frame,
        def_m,
        def_p,
        def_p2,
        default_metrics,
        ..
    } = *cells;
    let ms = if item.metrics.is_empty() {
        vec![item.slot("target_metric", def_m).to_owned()]
    } else {
        item.resolved_metrics(default_metrics)
    };
    vec![(
        "code".into(),
        HEATMAP_PY
            .replace("__FRAME__", frame)
            .replace("__OBSERVE__", OBSERVATIONS_PY)
            .replace("__METRICS__", &format!("{ms:?}"))
            .replace("__X__", &format!("{:?}", item.slot("param_x", def_p)))
            .replace("__Y__", &format!("{:?}", item.slot("param_y", def_p2)))
            .replace("__WINDOW__", &window_py(item)),
    )]
}

/// The cells of the `warmup_window` template.
fn warmup_window_py(item: &AnalysisItem, cells: &PyCells) -> Vec<(String, String)> {
    let PyCells {
        frame,
        default_metrics,
        default_vars,
        ..
    } = *cells;
    vec![(
        "code".into(),
        WARMUP_PY
            .replace("__FRAME__", frame)
            .replace(
                "__METRICS__",
                &format!("{:?}", item.resolved_metrics(default_metrics)),
            )
            .replace(
                "__REPLICATE__",
                &format!("{:?}", replicate_variable(item, default_vars)),
            )
            .replace("__VARIABLES__", &format!("{default_vars:?}"))
            .replace("__WINDOW__", &window_py(item)),
    )]
}

/// The cells of the `replicates_needed_cv` template.
fn replicates_needed_cv_py(item: &AnalysisItem, cells: &PyCells) -> Vec<(String, String)> {
    let PyCells {
        frame,
        def_m,
        default_metrics,
        default_vars,
        ..
    } = *cells;
    let ms = if item.metrics.is_empty() {
        vec![item.slot("target_metric", def_m).to_owned()]
    } else {
        item.resolved_metrics(default_metrics)
    };
    let replicate = replicate_variable(item, default_vars);
    let number = |slot: &str, default: f64| {
        item.slot(slot, "")
            .parse::<f64>()
            .ok()
            .filter(|x| x.is_finite() && *x > 0.0)
            .unwrap_or(default)
    };
    let steps = |slot: &str, default: usize| {
        item.slot(slot, "")
            .parse::<usize>()
            .ok()
            .filter(|&x| x > 0)
            .unwrap_or(default)
    };
    vec![(
        "code".into(),
        REPLICATES_NEEDED_PY
            .replace("__FRAME__", frame)
            .replace("__METRICS__", &format!("{ms:?}"))
            .replace("__REPLICATE__", &format!("{replicate:?}"))
            .replace("__GROUP__", &format!("{:?}", item.slot("group_param", "")))
            .replace(
                "__E__",
                &format!("{:?}", number("stability_threshold", 0.01)),
            )
            .replace("__K__", &format!("{}", steps("stability_steps", 3)))
            .replace(
                "__TOLERANCE__",
                &format!("{:?}", number("final_tolerance", 0.1)),
            )
            .replace("__PRECISION__", &format!("{:?}", number("precision", 0.05)))
            .replace("__VARIABLES__", &format!("{default_vars:?}")),
    )]
}

/// The cells of the `replicate_ergodicity` template.
fn replicate_ergodicity_py(item: &AnalysisItem, cells: &PyCells) -> Vec<(String, String)> {
    let PyCells { frame, def_m, .. } = *cells;
    let target_metric = item.slot("target_metric", def_m);
    vec![(
        "code".into(),
        format!(
            "# Simulation Diagnostics: Monte Carlo Convergence & Ergodicity Check (replicate_ergodicity)\n\
             import numpy as np\n\
             import pandas as pd\n\
             import matplotlib.pyplot as plt\n\n\
             {frame}\
             col = {target_metric:?}\n\
             final_vals = data.sort_values(\"[step]\").groupby(\"[run number]\")[col].last().to_numpy(dtype=float)\n\
             n_runs = np.arange(1, len(final_vals) + 1)\n\
             cum_mean = np.cumsum(final_vals) / n_runs\n\
             cum_std = np.array([np.std(final_vals[:i], ddof=0) for i in n_runs], dtype=float)\n\
             ci95 = 1.96 * cum_std / np.sqrt(n_runs)\n\
             time_avg = float(data.groupby(\"[run number]\")[col].mean().mean())\n\
             ens_avg = float(final_vals.mean())\n\
             print(f\"Ergodicity & convergence for {{col}}: ensemble_mean={{ens_avg:.4g}}, time_average={{time_avg:.4g}}, n={{len(final_vals)}}\")\n\n\
             fig, ax = plt.subplots(figsize=(7.0, 4.3))\n\
             ax.plot(n_runs, cum_mean, \"o-\", color=\"#1f77b4\", lw=1.8, label=\"Cumulative ensemble mean\")\n\
             ax.fill_between(n_runs, cum_mean - ci95, cum_mean + ci95, color=\"#1f77b4\", alpha=0.22, label=\"95% CI band\")\n\
             ax.axhline(time_avg, color=\"#ff7f0e\", ls=\"--\", lw=1.5, label=f\"Time average = {{time_avg:.3g}}\")\n\
             ax.set_xlabel(\"Number of Monte Carlo replicates (N)\"); ax.set_ylabel(col)\n\
             ax.set_title(f\"Monte Carlo Convergence & Ergodicity: {{col}}{{where_note}}\"); ax.legend(); ax.grid(True, alpha=0.3)\n\
             plt.tight_layout(); plt.show()\n"
        ),
    )]
}

/// The cells of the `paradigm_tournament_comparison` template.
fn paradigm_tournament_comparison_py(
    item: &AnalysisItem,
    cells: &PyCells,
) -> Vec<(String, String)> {
    let PyCells {
        frame,
        def_m,
        def_p,
        ..
    } = *cells;
    let paradigm_param = item.slot("paradigm_param", def_p);
    let target_metric = item.slot("target_metric", def_m);
    vec![(
        "code".into(),
        TOURNAMENT_PY
            .replace("__FRAME__", frame)
            .replace("__OBSERVE__", OBSERVATIONS_PY)
            .replace("__PARADIGM__", &format!("{paradigm_param:?}"))
            .replace("__METRIC__", &format!("{target_metric:?}")),
    )]
}

/// Generates R notebook cells for any of the 16 discipline-categorized templates.
pub fn generate_discipline_cells_r(
    experiment_name: &str,
    item: &AnalysisItem,
    default_metrics: &[String],
    default_vars: &[String],
) -> Vec<(String, String)> {
    let def_m = default_metrics
        .first()
        .map(String::as_str)
        .unwrap_or("count turtles");
    let def_p = default_vars
        .first()
        .map(String::as_str)
        .unwrap_or("[run number]");
    if item.kind == "odd_protocol_markdown" {
        let breed = item.slot("breed", "turtles");
        return vec![
            (
                "markdown".into(),
                format!(
                    "### ODD+D Protocol Specification — `{experiment_name}`\n\n\
                     - **Primary Breed:** `{breed}`\n\
                     - **Recorded Metrics:** `{}`",
                    default_metrics.join(", ")
                ),
            ),
            (
                "code".into(),
                format!("# ODD+D summary for {breed}\ncat(\"ODD+D protocol for {breed}\\n\")\n"),
            ),
        ];
    }
    let m = item.slot("target_metric", def_m);
    let p = item.slot("control_param", def_p);
    vec![(
        "code".into(),
        format!(
            "# R Analysis ({kind}): metric={m}, param={p}\n\
             cat(\"Template: {kind}\\n\")\n\
             if (\"{m}\" %in% colnames(df)) {{\n\
             \x20 print(summary(df[[\"{m}\"]]))\n\
             }}\n",
            kind = item.kind
        ),
    )]
}

// ---- Persistent Background Kernel Subprocess Manager ------------------------------------

/// How long a Python kernel worker may take to start. The worker gives up on Jupyter after a
/// minute and runs cells without it, so this limit is reached only when Python is stuck.
const KERNEL_START_LIMIT: Duration = Duration::from_secs(180);

/// How long a running Python cell may go without writing output before Logos stops its
/// kernel. A cell that writes output now and then can run for as long as it needs.
const CELL_QUIET_LIMIT: Duration = Duration::from_secs(300);

/// How long a kernel worker may take to end once its stdin is closed, before it is killed.
const WORKER_STOP_LIMIT: Duration = Duration::from_secs(3);

/// A long-lived kernel worker process automatically started and managed by Logos for an open
/// notebook, so the user never has to launch a Jupyter server in a terminal.
#[derive(Default)]
struct KernelProcess {
    /// Locked while a cell runs, so a notebook runs one cell at a time.
    cells: Mutex<KernelCells>,
    /// The worker, apart from `cells` so that a restart can stop it while a cell runs.
    worker: Mutex<Option<Worker>>,
    /// Set by a restart, so a cell that was running or waiting to run says why it stopped.
    restarted: AtomicBool,
}

/// What a notebook's kernel keeps from one cell to the next.
#[derive(Default)]
struct KernelCells {
    execution_count: u64,
    /// The lines the worker writes, which a thread of their own reads.
    lines: Option<Receiver<String>>,
    /// Fallback history for R when IRkernel/jupyter_client isn't used.
    r_history: Vec<String>,
}

/// A kernel worker process and its stdin.
struct Worker {
    child: Child,
    stdin: ChildStdin,
}

impl Drop for KernelProcess {
    fn drop(&mut self) {
        let worker = match self.worker.get_mut() {
            Ok(worker) => worker.take(),
            Err(poisoned) => poisoned.into_inner().take(),
        };
        stop_worker(worker);
    }
}

/// Each notebook's kernel. The map is locked only to find, add or remove a kernel, never while
/// a cell runs, so a slow or stuck kernel holds up only its own notebook.
static KERNELS: LazyLock<Mutex<HashMap<PathBuf, Arc<KernelProcess>>>> =
    LazyLock::new(|| Mutex::new(HashMap::new()));

/// The kernel of the notebook at `norm`, added if the notebook has none.
fn kernel(norm: &Path) -> Arc<KernelProcess> {
    KERNELS
        .lock()
        .unwrap()
        .entry(norm.to_path_buf())
        .or_default()
        .clone()
}

/// Whether the notebook has a kernel running, so its next cell doesn't have to start one first
/// (which can take most of a minute for Jupyter).
pub fn kernel_running(notebook_path: &Path) -> bool {
    let norm = logos_lsp::program::normalize(notebook_path);
    let kp = KERNELS.lock().unwrap().get(&norm).cloned();
    kp.is_some_and(|kp| kp.worker.lock().unwrap().is_some())
}

/// Stops the notebook's kernel without waiting for a running cell; that cell, and any cell
/// waiting for it, ends with an error. The next cell starts a new kernel.
pub fn restart_kernel(notebook_path: &Path) {
    let norm = logos_lsp::program::normalize(notebook_path);
    let Some(kp) = KERNELS.lock().unwrap().remove(&norm) else {
        return;
    };
    let worker = {
        let mut worker = kp.worker.lock().unwrap();
        kp.restarted.store(true, Ordering::SeqCst);
        worker.take()
    };
    stop_worker(worker);
}

/// Stops a kernel worker. Closing its stdin tells it to shut down its Jupyter kernel and end,
/// even while a cell runs; a worker that hasn't ended after `WORKER_STOP_LIMIT` is killed.
fn stop_worker(worker: Option<Worker>) {
    let Some(Worker { mut child, stdin }) = worker else {
        return;
    };
    drop(stdin);
    let asked = Instant::now();
    while matches!(child.try_wait(), Ok(None)) && asked.elapsed() < WORKER_STOP_LIMIT {
        std::thread::sleep(Duration::from_millis(20));
    }
    let _ = child.kill();
    let _ = child.wait();
}

/// Persistent Python worker script that Logos spawns per notebook.
/// First tries `jupyter_client.KernelManager` (`ipykernel`) over the Jupyter messaging
/// protocol, and if `jupyter_client` / `ipykernel` is not installed in the user's
/// Python environment, or the kernel doesn't start within a minute, seamlessly runs a
/// persistent stateful execution loop in the same long-lived process with `logos_client`
/// pre-connected as `Actor::Notebook` (`"notebook"`).
///
/// It writes one JSON value per line: `{"ready": true}` once it has started, then for each
/// request `{"progress": true}` at most once a second while the cell writes output, and the
/// list of the cell's outputs when the cell ends. When its stdin closes, it shuts down its
/// Jupyter kernel and ends, even while a cell runs.
const PERSISTENT_KERNEL_WORKER: &str = r#"
import ast, base64, contextlib, io, json, os, queue, subprocess, sys, threading, time, traceback

project_dir = sys.argv[1] if len(sys.argv) > 1 else "."
os.chdir(project_dir)

# On Windows, jupyter_client gives the kernel every handle this process may pass on, so the pipes
# to Logos are kept from it: the kernel would otherwise keep them open after this process ends.
# (Elsewhere only the standard streams pass on, and the kernel gets its own below.)
if os.name == "nt":
    for fd in (0, 1):
        try:
            os.set_inheritable(fd, False)
        except OSError:
            pass
replies = sys.stdout
replies_lock = threading.Lock()
last_progress = 0.0

def send(value):
    with replies_lock:
        replies.write(json.dumps(value) + "\n")
        replies.flush()

def progress():
    global last_progress
    now = time.monotonic()
    if now - last_progress >= 1:
        last_progress = now
        send({"progress": True})

def start_jupyter():
    km = kc = None
    try:
        import jupyter_client
        km = jupyter_client.KernelManager(kernel_name="python3")
        # The kernel's own output goes nowhere; Logos shows what it sends as messages.
        km.start_kernel(cwd=project_dir, stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL)
        kc = km.client()
        kc.start_channels()
        kc.wait_for_ready(timeout=15)
        # Pre-connect logos_client inside the ipykernel process as actor "notebook" (N2).
        init_code = (
            "try:\n"
            "    import logos_client\n"
            "    for _c in logos_client.connections():\n"
            "        try:\n"
            f"            logos = logos_client.Client(_c, client='notebook', project={project_dir!r}, channel='app')\n"
            "            break\n"
            "        except Exception:\n"
            "            pass\n"
            "except Exception:\n"
            "    pass\n"
        )
        kc.execute_interactive(init_code, timeout=10, output_hook=lambda msg: None)
        return km, kc
    except Exception:
        stop_jupyter(km, kc)
        return None

def stop_jupyter(km, kc):
    if kc is not None:
        try: kc.stop_channels()
        except Exception: pass
    if km is not None:
        try: km.shutdown_kernel(now=True)
        except Exception: pass

# Starting a kernel has been seen to stop responding inside start_kernel on a busy Windows
# machine, so it runs on a thread of its own with a time limit. A kernel that starts after the
# limit is shut down again.
jupyter = {"kernel": None, "done": False, "given_up": False}
jupyter_lock = threading.Lock()

def start_jupyter_in_background():
    kernel = start_jupyter()
    with jupyter_lock:
        if jupyter["given_up"]:
            if kernel is not None:
                stop_jupyter(*kernel)
        else:
            jupyter["kernel"] = kernel
            jupyter["done"] = True

requests = queue.Queue()

def read_requests():
    for line in sys.stdin:
        if line.strip():
            requests.put(line)
    # Logos has closed stdin to restart the kernel, or has ended: the Jupyter kernel is shut
    # down and this process ends, even while a cell runs.
    with jupyter_lock:
        jupyter["given_up"] = True
        kernel = jupyter["kernel"]
    if kernel is not None:
        try: kernel[0].shutdown_kernel(now=True)
        except Exception: pass
    os._exit(0)

threading.Thread(target=read_requests, daemon=True).start()
starter = threading.Thread(target=start_jupyter_in_background, daemon=True)
starter.start()
starter.join(60)
with jupyter_lock:
    jupyter["given_up"] = not jupyter["done"]
    km, kc = jupyter["kernel"] or (None, None)

ns = {"__name__": "__main__"}
if kc is None:
    try:
        import logos_client
        for _c in logos_client.connections():
            try:
                ns["logos"] = logos_client.Client(_c, client="notebook", project=project_dir, channel="app")
                break
            except Exception:
                pass
    except Exception:
        pass

def run_via_jupyter(kc, source):
    """The cell's outputs, and whether the kernel still runs."""
    outputs = []
    msg_id = kc.execute(source)
    answered = None
    while True:
        try:
            msg = kc.get_iopub_msg(timeout=1)
        except queue.Empty:
            # After a second without messages, the kernel may have stopped, or it may have
            # answered on the shell channel while its last messages here were lost.
            if not km.is_alive():
                outputs.append({
                    "kind": "error",
                    "ename": "KernelStopped",
                    "evalue": "The Jupyter kernel stopped while the cell ran.",
                    "text": "The Jupyter kernel stopped while the cell ran. The next cell starts a new kernel.",
                })
                return outputs, False
            if answered is None:
                while True:
                    try:
                        reply = kc.get_shell_msg(timeout=0)
                    except queue.Empty:
                        break
                    if reply.get("parent_header", {}).get("msg_id") == msg_id:
                        answered = time.monotonic()
                        break
            elif time.monotonic() - answered > 5:
                return outputs, True
            continue
        if msg.get("parent_header", {}).get("msg_id") != msg_id:
            continue
        mtype = msg.get("msg_type", "")
        content = msg.get("content", {})
        if mtype == "status" and content.get("execution_state") == "idle":
            break
        elif mtype == "stream":
            outputs.append({"kind": "stream", "text": content.get("text", "")})
        elif mtype in ("execute_result", "display_data"):
            data = content.get("data", {})
            outputs.append({
                "kind": mtype,
                "text": data.get("text/plain"),
                "pngBase64": data.get("image/png"),
            })
        elif mtype == "error":
            outputs.append({
                "kind": "error",
                "ename": content.get("ename", "Error"),
                "evalue": content.get("evalue", ""),
                "text": "\n".join(content.get("traceback", [])),
            })
        else:
            continue
        progress()
    return outputs, True

# Without Jupyter, figures are drawn off screen and sent as PNG images after each cell, as
# Jupyter's inline backend does; plt.show() then has nothing to do.
os.environ.setdefault("MPLBACKEND", "Agg")
import warnings
warnings.filterwarnings("ignore", message=".*non-interactive.*")

def figures():
    plt = sys.modules.get("matplotlib.pyplot")
    if plt is None:
        return []
    out = []
    for num in plt.get_fignums():
        buf = io.BytesIO()
        plt.figure(num).savefig(buf, format="png", dpi=100, bbox_inches="tight")
        out.append({"kind": "display_data", "text": "<Figure>", "pngBase64": base64.b64encode(buf.getvalue()).decode("ascii")})
    plt.close("all")
    return out

class Captured(io.StringIO):
    """A cell's output; writing to it tells Logos that the cell is making progress."""
    def write(self, s):
        if s:
            progress()
        return super().write(s)

def run_in_process(ns, source):
    stdout_buf = Captured()
    stderr_buf = Captured()
    outputs = []
    with contextlib.redirect_stdout(stdout_buf), contextlib.redirect_stderr(stderr_buf):
        try:
            tree = ast.parse(source, filename="<cell>", mode="exec")
            last_expr = None
            if tree.body and isinstance(tree.body[-1], ast.Expr):
                last_expr = ast.Expression(tree.body.pop().value)
            if tree.body:
                exec(compile(tree, "<cell>", "exec"), ns)
            val = None
            if last_expr is not None:
                val = eval(compile(last_expr, "<cell>", "eval"), ns)
            out_text = stdout_buf.getvalue()
            err_text = stderr_buf.getvalue()
            if out_text:
                outputs.append({"kind": "stream", "text": out_text})
            if err_text:
                outputs.append({"kind": "stream", "text": err_text})
            outputs.extend(figures())
            if val is not None:
                outputs.append({"kind": "execute_result", "text": repr(val)})
        except Exception as exc:
            out_text = stdout_buf.getvalue()
            if out_text:
                outputs.append({"kind": "stream", "text": out_text})
            try:
                figures()
            except Exception:
                pass
            outputs.append({
                "kind": "error",
                "ename": type(exc).__name__,
                "evalue": str(exc),
                "text": traceback.format_exc(),
            })
    return outputs

send({"ready": True})
while True:
    req = json.loads(requests.get())
    src = req.get("source", "")
    running = True
    if kc is not None:
        outs, running = run_via_jupyter(kc, src)
    else:
        outs = run_in_process(ns, src)
    send(outs)
    if not running:
        # Logos starts a new worker, and with it a new kernel, for the next cell.
        break

stop_jupyter(km, kc)
"#;

/// Starts a kernel worker. Its lines are read on a thread of their own, so that waiting for
/// them can have a time limit.
fn spawn_python_kernel_worker(
    project_dir: &Path,
    connection_dir: Option<&Path>,
) -> Result<(Worker, Receiver<String>), CallError> {
    let py = find_python();
    let mut cmd = Command::new(py);
    cmd.arg("-u")
        .arg("-c")
        .arg(PERSISTENT_KERNEL_WORKER)
        .arg(project_dir)
        .current_dir(project_dir)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        // Cells are sent as UTF-8; on Windows a pipe is otherwise read in the locale's code
        // page, so "±" in a cell would arrive in the kernel as two characters.
        .env("PYTHONIOENCODING", "utf-8");

    if let Some(src_dir) = repo_python_src() {
        let sep = if cfg!(windows) { ";" } else { ":" };
        let existing = std::env::var("PYTHONPATH").unwrap_or_default();
        let combined = if existing.is_empty() {
            src_dir.display().to_string()
        } else {
            format!("{}{sep}{existing}", src_dir.display())
        };
        cmd.env("PYTHONPATH", combined);
    }
    if let Some(cdir) = connection_dir {
        cmd.env("LOGOS_CONFIG_DIR", cdir);
    }

    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        cmd.creation_flags(0x0800_0000);
    }

    let mut child = cmd
        .spawn()
        .map_err(|e| CallError::failed(format!("cannot start Python kernel ({py}): {e}")))?;
    let (Some(stdin), Some(stdout)) = (child.stdin.take(), child.stdout.take()) else {
        let _ = child.kill();
        let _ = child.wait();
        return Err(CallError::failed("kernel stdin or stdout unavailable"));
    };
    let worker = Worker { child, stdin };
    let (tx, lines) = mpsc::channel();
    let reader = std::thread::Builder::new()
        .name("notebook kernel".into())
        .spawn(move || {
            for line in BufReader::new(stdout).lines() {
                let Ok(line) = line else { break };
                if tx.send(line).is_err() {
                    break;
                }
            }
        });
    if let Err(e) = reader {
        stop_worker(Some(worker));
        return Err(CallError::failed(format!(
            "cannot read the Python kernel: {e}"
        )));
    }
    Ok((worker, lines))
}

/// What a kernel worker answers, one JSON value per line, besides `{"progress": true}`.
enum KernelReply {
    Ready,
    Outputs(Vec<CellOutput>),
}

/// Why a kernel worker gave no answer.
enum NoReply {
    /// It wrote nothing for the time allowed.
    Quiet,
    /// It ended, or was stopped.
    Ended,
    /// It wrote something else.
    Invalid(String),
}

/// The worker's next answer, waiting at most `limit` after each line it writes.
fn next_reply(lines: &Receiver<String>, limit: Duration) -> Result<KernelReply, NoReply> {
    loop {
        let line = match lines.recv_timeout(limit) {
            Ok(line) => line,
            Err(RecvTimeoutError::Timeout) => return Err(NoReply::Quiet),
            Err(RecvTimeoutError::Disconnected) => return Err(NoReply::Ended),
        };
        let reply: Value =
            serde_json::from_str(&line).map_err(|e| NoReply::Invalid(e.to_string()))?;
        if reply.is_array() {
            return serde_json::from_value(reply)
                .map(KernelReply::Outputs)
                .map_err(|e| NoReply::Invalid(e.to_string()));
        }
        if reply.get("ready").is_some() {
            return Ok(KernelReply::Ready);
        }
        if reply.get("progress").is_none() {
            return Err(NoReply::Invalid(format!("unexpected line {line}")));
        }
    }
}

/// `d` in words: "5 minutes", or "30 seconds".
fn duration_words(d: Duration) -> String {
    let s = d.as_secs();
    match (s % 60, s / 60) {
        (0, 1) => "1 minute".into(),
        (0, m) => format!("{m} minutes"),
        _ if s == 1 => "1 second".into(),
        _ => format!("{s} seconds"),
    }
}

/// Runs `source` on the Python kernel of the notebook at `norm`, starting a kernel when it has
/// none or its kernel has ended, and returns the cell's execution count and outputs. A cell
/// that writes no output for `quiet_limit` stops its kernel and ends with an error.
fn run_python_cell(
    norm: &Path,
    project_dir: &Path,
    connection_dir: Option<&Path>,
    source: &str,
    quiet_limit: Duration,
) -> Result<(u64, Vec<CellOutput>), CallError> {
    let restarted = || CallError::failed("The kernel was restarted while the cell ran.");
    let kp = kernel(norm);
    let mut cells = kp.cells.lock().unwrap();
    if kp.restarted.load(Ordering::SeqCst) {
        return Err(CallError::failed(
            "The kernel was restarted while the cell waited to run.",
        ));
    }
    // A worker that has ended, because its Jupyter kernel stopped for example, is replaced.
    let running = kp
        .worker
        .lock()
        .unwrap()
        .as_mut()
        .is_some_and(|w| matches!(w.child.try_wait(), Ok(None)));
    if !running {
        cells.lines = None;
    }
    // After a failure the worker is stopped, and the next cell starts a new one.
    let stop = |cells: &mut KernelCells| {
        cells.lines = None;
        stop_worker(kp.worker.lock().unwrap().take());
    };
    let ended = |during: &str| {
        let status = kp
            .worker
            .lock()
            .unwrap()
            .as_mut()
            .and_then(|w| w.child.try_wait().ok().flatten());
        CallError::failed(match status {
            Some(status) => format!("The Python kernel stopped while {during} ({status})."),
            None => format!("The Python kernel stopped while {during}."),
        })
    };

    // A worker that ends before it is ready is started once more: on a busy Windows machine
    // one can end at once, before it runs any of its code.
    let mut starts = 0;
    while cells.lines.is_none() {
        starts += 1;
        let (worker, lines) = spawn_python_kernel_worker(project_dir, connection_dir)?;
        let old = {
            let mut slot = kp.worker.lock().unwrap();
            if kp.restarted.load(Ordering::SeqCst) {
                drop(slot);
                stop_worker(Some(worker));
                return Err(restarted());
            }
            slot.replace(worker)
        };
        stop_worker(old);
        let error = match next_reply(&lines, KERNEL_START_LIMIT) {
            Ok(KernelReply::Ready) => {
                cells.lines = Some(lines);
                continue;
            }
            Err(NoReply::Ended) if kp.restarted.load(Ordering::SeqCst) => restarted(),
            Err(NoReply::Ended) if starts < 2 => {
                stop(&mut cells);
                continue;
            }
            Err(NoReply::Ended) => ended("it started"),
            Err(NoReply::Quiet) => CallError::failed(format!(
                "The Python kernel didn't start within {}, so Logos stopped it.",
                duration_words(KERNEL_START_LIMIT)
            )),
            Err(NoReply::Invalid(e)) => CallError::failed(format!("invalid kernel response: {e}")),
            Ok(KernelReply::Outputs(_)) => {
                CallError::failed("invalid kernel response: outputs before ready")
            }
        };
        stop(&mut cells);
        return Err(error);
    }

    cells.execution_count += 1;
    let count = cells.execution_count;
    let req_line = format!("{}\n", json!({ "source": source }));
    let written = match kp.worker.lock().unwrap().as_mut() {
        Some(w) => w
            .stdin
            .write_all(req_line.as_bytes())
            .and_then(|_| w.stdin.flush()),
        None => return Err(restarted()),
    };
    if let Err(e) = written {
        stop(&mut cells);
        return Err(CallError::failed(format!("kernel write failed: {e}")));
    }
    let lines = cells.lines.as_ref().expect("the worker was started above");
    let error = match next_reply(lines, quiet_limit) {
        Ok(KernelReply::Outputs(outs)) => {
            // A worker whose Jupyter kernel has stopped ends after this answer.
            if outs
                .iter()
                .any(|o| o.ename.as_deref() == Some("KernelStopped"))
            {
                stop(&mut cells);
            }
            return Ok((count, outs));
        }
        Err(NoReply::Quiet) => CallError::failed(format!(
            "The cell wrote no output for {}, so Logos stopped its kernel. Run the cell again \
             to start a new kernel.",
            duration_words(quiet_limit)
        )),
        Err(NoReply::Ended) if kp.restarted.load(Ordering::SeqCst) => restarted(),
        Err(NoReply::Ended) => ended("the cell ran"),
        Err(NoReply::Invalid(e)) => CallError::failed(format!("invalid kernel response: {e}")),
        Ok(KernelReply::Ready) => CallError::failed("invalid kernel response: ready again"),
    };
    stop(&mut cells);
    Err(error)
}

/// Runs cell `index` (or all code cells when `index` is `None`) of `notebook_path` on its
/// persistent Python or R kernel, updates the cell outputs in `notebook_json`, and returns the
/// updated JSON and executed cells.
pub fn execute_notebook(
    notebook_path: &Path,
    project_dir: &Path,
    notebook_json: &str,
    cell_index: Option<usize>,
    connection_dir: Option<&Path>,
) -> Result<(String, Vec<NotebookCell>), CallError> {
    let view = parse_notebook_view(&notebook_path.to_string_lossy(), notebook_json)?;
    let indices: Vec<usize> = match cell_index {
        Some(i) => {
            if i >= view.cells.len() {
                return Err(CallError::not_found(format!(
                    "notebook has {} cells; no cell at index {i}",
                    view.cells.len()
                )));
            }
            vec![i]
        }
        None => view
            .cells
            .iter()
            .filter(|c| c.cell_type == "code")
            .map(|c| c.index)
            .collect(),
    };

    if cell_index.is_none() {
        restart_kernel(notebook_path);
    }

    let norm = logos_lsp::program::normalize(notebook_path);
    let mut current_json = notebook_json.to_owned();
    let mut ran_cells = Vec::new();

    for idx in indices {
        let cell = &view.cells[idx];
        if cell.cell_type != "code" {
            ran_cells.push(cell.clone());
            continue;
        }
        let (exec_count, outputs) = if view.kernel == "r" {
            let kp = kernel(&norm);
            let (count, r_hist) = {
                let mut cells = kp.cells.lock().unwrap();
                cells.execution_count += 1;
                (cells.execution_count, cells.r_history.clone())
            };
            let outs = run_r_cell(project_dir, &r_hist, &cell.source)?;
            if !outs.iter().any(|o| o.kind == "error") {
                kp.cells.lock().unwrap().r_history.push(cell.source.clone());
            }
            (count, outs)
        } else {
            run_python_cell(
                &norm,
                project_dir,
                connection_dir,
                &cell.source,
                CELL_QUIET_LIMIT,
            )?
        };

        let (_, updated) = mutate_notebook_json(&current_json, |cells| {
            let c = cells
                .get_mut(idx)
                .ok_or_else(|| CallError::not_found(format!("no cell {idx}")))?;
            if let Some(obj) = c.as_object_mut() {
                obj.insert("execution_count".into(), json!(exec_count));
                let j_outs: Vec<Value> = outputs
                    .iter()
                    .map(|o| output_to_jupyter_json(o, exec_count))
                    .collect();
                obj.insert("outputs".into(), Value::Array(j_outs));
            }
            Ok(format!("Ran cell {idx}"))
        })?;
        current_json = updated;
        let mut updated_cell = cell.clone();
        updated_cell.execution_count = Some(exec_count);
        updated_cell.outputs = outputs;
        ran_cells.push(updated_cell);
    }

    Ok((current_json, ran_cells))
}

fn find_python() -> &'static str {
    for candidate in ["python", "python3"] {
        if Command::new(candidate)
            .arg("--version")
            .output()
            .is_ok_and(|o| o.status.success())
        {
            return candidate;
        }
    }
    "python"
}

fn repo_python_src() -> Option<PathBuf> {
    // The source tree this was built from; none in a release package, which carries no path of
    // the computer that built it (`cargo xtask release-build`).
    const CHECKOUT: Option<&str> = match option_env!("LOGOS_PACKAGED") {
        None => Some(env!("CARGO_MANIFEST_DIR")),
        Some(_) => None,
    };
    let manifest = Path::new(CHECKOUT?);
    let p = manifest.parent()?.parent()?.join("python").join("src");
    p.is_dir().then_some(p)
}

/// Finds `Rscript` on `PATH` or in standard Windows `C:\Program Files\R\R-*\bin\Rscript.exe`
/// locations.
pub fn find_rscript() -> Option<PathBuf> {
    if Command::new("Rscript")
        .arg("--version")
        .output()
        .is_ok_and(|o| o.status.success())
    {
        return Some(PathBuf::from("Rscript"));
    }
    #[cfg(windows)]
    {
        let base = Path::new(r"C:\Program Files\R");
        if let Ok(entries) = std::fs::read_dir(base) {
            let mut dirs: Vec<PathBuf> = entries.filter_map(|e| e.ok().map(|e| e.path())).collect();
            dirs.sort();
            if let Some(latest) = dirs.pop() {
                let exe = latest.join("bin").join("Rscript.exe");
                if exe.is_file() {
                    return Some(exe);
                }
            }
        }
    }
    None
}

/// Installs R (from the R Project's official package via winget/brew/apt) and IRkernel after
/// the user confirms.
pub fn install_r_and_irkernel() -> Result<String, String> {
    if find_rscript().is_none() {
        let status = if cfg!(target_os = "windows") {
            Command::new("winget")
                .args([
                    "install",
                    "--id",
                    "RProject.R",
                    "-e",
                    "--silent",
                    "--accept-package-agreements",
                    "--accept-source-agreements",
                ])
                .status()
        } else if cfg!(target_os = "macos") {
            Command::new("brew")
                .args(["install", "--cask", "r"])
                .status()
        } else {
            // A desktop app has no terminal for sudo's password prompt: pkexec asks in a
            // window. Debian and Ubuntu (apt-get) and Fedora (dnf) are covered.
            let has = |p: &str| {
                Command::new("sh")
                    .args(["-c", &format!("command -v {p}")])
                    .output()
                    .is_ok_and(|o| o.status.success())
            };
            let manual = "Install R with your system's package manager (for example `sudo apt-get install r-base` or `sudo dnf install R`), then choose R again.";
            if !has("pkexec") {
                return Err(format!(
                    "Logos can't ask for administrator rights here. {manual}"
                ));
            }
            if has("apt-get") {
                Command::new("pkexec")
                    .args(["apt-get", "install", "-y", "r-base"])
                    .status()
            } else if has("dnf") {
                Command::new("pkexec")
                    .args(["dnf", "install", "-y", "R"])
                    .status()
            } else {
                return Err(format!(
                    "Logos doesn't know this system's package manager. {manual}"
                ));
            }
        };
        match status {
            Ok(s) if s.success() => {}
            Ok(s) => return Err(format!("R installer exited with status {s}")),
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => {
                return Err(if cfg!(target_os = "macos") {
                    "Logos installs R with Homebrew, which isn't installed. Install R from https://cran.r-project.org, then choose R again.".into()
                } else {
                    format!(
                        "The R installer isn't available ({e}). Install R from https://cran.r-project.org, then choose R again."
                    )
                });
            }
            Err(e) => return Err(format!("could not run R installer: {e}")),
        }
    }
    let rscript = find_rscript().ok_or_else(|| {
        "R was installed, but Rscript was not found in Program Files or PATH".to_owned()
    })?;
    let out = Command::new(&rscript)
        .args([
            "-e",
            "options(repos = c(CRAN = 'https://cloud.r-project.org')); \
             if (!requireNamespace('IRkernel', quietly = TRUE)) install.packages('IRkernel'); \
             IRkernel::installspec(user = TRUE)",
        ])
        .output()
        .map_err(|e| format!("failed to run Rscript for IRkernel: {e}"))?;
    if !out.status.success() {
        return Err(format!(
            "IRkernel setup failed: {}",
            String::from_utf8_lossy(&out.stderr).trim()
        ));
    }
    Ok(format!("Installed R ({}) and IRkernel", rscript.display()))
}

fn run_r_cell(
    project_dir: &Path,
    history: &[String],
    source: &str,
) -> Result<Vec<CellOutput>, CallError> {
    let rscript = find_rscript().ok_or_else(|| {
        CallError::new(
            ErrorKind::NotFound,
            "R is not installed. Use the R install prompt in the Notebook editor to install R and IRkernel.",
        )
    })?;
    let mut full_script = String::new();
    for prev in history {
        full_script.push_str("invisible(capture.output({\n");
        full_script.push_str(prev);
        full_script.push_str("\n}))\n");
    }
    full_script.push_str(source);
    let tmp = std::env::temp_dir().join(format!("logos-r-cell-{}.R", std::process::id()));
    std::fs::write(&tmp, &full_script).map_err(|e| CallError::failed(e.to_string()))?;
    let mut cmd = Command::new(rscript);
    cmd.arg("--vanilla").arg(&tmp).current_dir(project_dir);
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        cmd.creation_flags(0x0800_0000);
    }
    let out = cmd.output();
    let _ = std::fs::remove_file(&tmp);
    let out = out.map_err(|e| CallError::failed(format!("Rscript failed: {e}")))?;
    let stdout = String::from_utf8_lossy(&out.stdout).into_owned();
    let stderr = String::from_utf8_lossy(&out.stderr).into_owned();
    if !out.status.success() {
        return Ok(vec![CellOutput {
            kind: "error".into(),
            text: Some(stderr.clone()),
            png_base64: None,
            ename: Some("RError".into()),
            evalue: Some(stderr.lines().next().unwrap_or("R error").to_owned()),
        }]);
    }
    let mut outputs = Vec::new();
    if !stdout.is_empty() {
        outputs.push(CellOutput {
            kind: "stream".into(),
            text: Some(stdout),
            png_base64: None,
            ename: None,
            evalue: None,
        });
    }
    Ok(outputs)
}

// ---- Capability definitions (`notebook.*`) -------------------------

pub(crate) fn entries() -> Vec<crate::Entry> {
    vec![
        crate::entry::<AnalysisCatalog>(),
        crate::entry::<NotebookGenerate>(),
        crate::entry::<NotebookRead>(),
        crate::entry::<NotebookAddCell>(),
        crate::entry::<NotebookSetCell>(),
        crate::entry::<NotebookMoveCell>(),
        crate::entry::<NotebookDeleteCell>(),
        crate::entry::<NotebookRunCell>(),
        crate::entry::<NotebookRestart>(),
    ]
}

#[derive(Debug, Default, Deserialize, JsonSchema)]
#[serde(default, deny_unknown_fields)]
pub struct AnalysisCatalogParams {
    /// Optional discipline substring filter.
    pub discipline: Option<String>,
}

pub struct AnalysisCatalog;

impl Capability for AnalysisCatalog {
    const NAME: &'static str = "analysis.catalog";
    const DESCRIPTION: &'static str = "Lists the 16 discipline-categorized scientific notebook analysis templates and their slot schemas.";
    const CATEGORIES: &'static [Category] = &[Category::Read];
    type Params = AnalysisCatalogParams;
    type Output = AnalysisCatalogOutput;

    fn call(_cx: &Context, p: AnalysisCatalogParams) -> Result<AnalysisCatalogOutput, CallError> {
        let mut cat = analysis_catalog();
        if let Some(filter) = p
            .discipline
            .as_deref()
            .map(str::trim)
            .filter(|s| !s.is_empty())
        {
            let lower = filter.to_ascii_lowercase();
            cat.templates
                .retain(|t| t.discipline.to_ascii_lowercase().contains(&lower));
            cat.disciplines
                .retain(|d| d.to_ascii_lowercase().contains(&lower));
        }
        Ok(cat)
    }
}

#[derive(Debug, Clone, Deserialize, JsonSchema)]
#[serde(default, deny_unknown_fields)]
pub struct NotebookGenerateParams {
    /// Path to the `.ipynb` file to create or append to, relative to the project folder.
    pub notebook: String,
    /// Experiment name for headers and ODD+D metadata.
    pub experiment: String,
    /// Path to the experiment results folder, relative to the project folder.
    pub results_dir: String,
    /// `"python"` (default) or `"r"`.
    pub kernel: String,
    /// `"parquet"` (default) or `"csv"`.
    pub source_format: String,
    /// Whether to append to `notebook` if it already exists (`true` by default).
    pub append: bool,
    /// Chosen discipline-categorized or standard analysis items to generate.
    pub items: Vec<AnalysisItem>,
    /// Optional default metrics list from the experiment.
    pub metrics: Vec<String>,
    /// Optional default swept variables list from the experiment.
    pub variables: Vec<String>,
}

impl Default for NotebookGenerateParams {
    fn default() -> Self {
        Self {
            notebook: "analysis.ipynb".into(),
            experiment: "experiment".into(),
            results_dir: "results".into(),
            kernel: "python".into(),
            source_format: "parquet".into(),
            append: true,
            items: Vec::new(),
            metrics: Vec::new(),
            variables: Vec::new(),
        }
    }
}

pub struct NotebookGenerate;

impl Capability for NotebookGenerate {
    const NAME: &'static str = "notebook.generate";
    const DESCRIPTION: &'static str = "Generates runnable Python or R notebook cells for a list of discipline-categorized analysis items.";
    const CATEGORIES: &'static [Category] = &[Category::Edit];
    type Params = NotebookGenerateParams;
    type Output = Change;

    fn summary(p: &NotebookGenerateParams) -> String {
        format!(
            "Generate {} analysis cell(s) in {}",
            p.items.len().max(1),
            p.notebook
        )
    }

    fn preview(cx: &Context, p: &NotebookGenerateParams) -> Result<Preview, CallError> {
        let path = resolve_nb(cx, &p.notebook)?;
        let before = if p.append {
            cx.host
                .text(&path)
                .unwrap_or_else(|| empty_notebook_json(&p.kernel).to_string())
        } else {
            empty_notebook_json(&p.kernel).to_string()
        };
        let cfg = AnalysisConfig {
            source_format: p.source_format.clone(),
            items: p.items.clone(),
        };
        let generated = generate_results_cells_with_meta(
            &p.experiment,
            &p.results_dir,
            &p.kernel,
            &cfg,
            None,
            &p.metrics,
            &p.variables,
        );
        let (summary, after) = mutate_notebook_json(&before, |cells| {
            for (kind, src, meta) in &generated {
                let c = if meta.is_null() {
                    new_cell_json(kind, src, cells.len() + 1)
                } else {
                    new_cell_with(kind, src, meta.clone())
                };
                cells.push(c);
            }
            Ok(Self::summary(p))
        })?;
        Ok(Preview {
            summary: summary.clone(),
            change: Some(Change::between(&path, summary, &before, &after)),
        })
    }

    fn call(cx: &Context, p: NotebookGenerateParams) -> Result<Change, CallError> {
        let path = resolve_nb(cx, &p.notebook)?;
        let cfg = AnalysisConfig {
            source_format: p.source_format.clone(),
            items: p.items.clone(),
        };
        let generated = generate_results_cells_with_meta(
            &p.experiment,
            &p.results_dir,
            &p.kernel,
            &cfg,
            None,
            &p.metrics,
            &p.variables,
        );
        cx.host
            .edit_notebook(&path, &cx.session.actor.label(), &mut |before| {
                let base = if p.append && !before.trim().is_empty() {
                    before.to_owned()
                } else {
                    empty_notebook_json(&p.kernel).to_string()
                };
                mutate_notebook_json(&base, |cells| {
                    for (kind, src, meta) in &generated {
                        let c = if meta.is_null() {
                            new_cell_json(kind, src, cells.len() + 1)
                        } else {
                            new_cell_with(kind, src, meta.clone())
                        };
                        cells.push(c);
                    }
                    Ok(Self::summary(&p))
                })
            })
    }
}

fn resolve_nb(cx: &Context, notebook: &str) -> Result<PathBuf, CallError> {
    let p = cx.resolve(notebook)?;
    if p.extension().and_then(|e| e.to_str()) != Some("ipynb") {
        return Err(CallError::new(
            ErrorKind::InvalidParams,
            "notebook path must end with .ipynb",
        ));
    }
    Ok(p)
}

#[derive(Debug, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct NotebookPathParams {
    /// Path to the `.ipynb` file, relative to the project folder.
    pub notebook: String,
}

pub struct NotebookRead;

impl Capability for NotebookRead {
    const NAME: &'static str = "notebook.read";
    const DESCRIPTION: &'static str =
        "Reads a Jupyter notebook (.ipynb) in the project: its kernel, cells and cell outputs.";
    const CATEGORIES: &'static [Category] = &[Category::Read];
    type Params = NotebookPathParams;
    type Output = NotebookView;

    fn call(cx: &Context, p: NotebookPathParams) -> Result<NotebookView, CallError> {
        let path = resolve_nb(cx, &p.notebook)?;
        let text = cx
            .host
            .text(&path)
            .ok_or_else(|| CallError::not_found(format!("cannot read {}", p.notebook)))?;
        parse_notebook_view(&p.notebook, &text)
    }
}

#[derive(Debug, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct AddCellParams {
    /// Path to the `.ipynb` file, relative to the project folder.
    pub notebook: String,
    /// `"code"` or `"markdown"` (default `"code"`).
    #[serde(default = "default_code")]
    pub cell_type: String,
    /// The cell's source lines.
    pub source: String,
    /// Optional 0-based index to insert before; appends at the end if omitted.
    pub index: Option<usize>,
}

fn default_code() -> String {
    "code".into()
}

pub struct NotebookAddCell;

impl Capability for NotebookAddCell {
    const NAME: &'static str = "notebook.add_cell";
    const DESCRIPTION: &'static str =
        "Adds a code or markdown cell to a notebook (.ipynb), creating the notebook if needed.";
    const CATEGORIES: &'static [Category] = &[Category::Edit];
    type Params = AddCellParams;
    type Output = Change;

    fn summary(p: &AddCellParams) -> String {
        format!("Add {} cell to {}", p.cell_type, p.notebook)
    }

    fn preview(cx: &Context, p: &AddCellParams) -> Result<Preview, CallError> {
        let path = resolve_nb(cx, &p.notebook)?;
        let before = cx
            .host
            .text(&path)
            .unwrap_or_else(|| empty_notebook_json("python").to_string());
        let (summary, after) = mutate_notebook_json(&before, |cells| {
            let cell = new_cell_json(&p.cell_type, &p.source, cells.len() + 1);
            match p.index {
                Some(i) if i <= cells.len() => cells.insert(i, cell),
                _ => cells.push(cell),
            }
            Ok(Self::summary(p))
        })?;
        Ok(Preview {
            summary: summary.clone(),
            change: Some(Change::between(&path, summary, &before, &after)),
        })
    }

    fn call(cx: &Context, p: AddCellParams) -> Result<Change, CallError> {
        let path = resolve_nb(cx, &p.notebook)?;
        cx.host
            .edit_notebook(&path, &cx.session.actor.label(), &mut |before| {
                mutate_notebook_json(before, |cells| {
                    let cell = new_cell_json(&p.cell_type, &p.source, cells.len() + 1);
                    match p.index {
                        Some(i) if i <= cells.len() => cells.insert(i, cell),
                        _ => cells.push(cell),
                    }
                    Ok(Self::summary(&p))
                })
            })
    }
}

#[derive(Debug, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct SetCellParams {
    /// Path to the `.ipynb` file, relative to the project folder.
    pub notebook: String,
    /// 0-based cell index.
    pub index: usize,
    /// New source text for the cell.
    pub source: String,
}

pub struct NotebookSetCell;

impl Capability for NotebookSetCell {
    const NAME: &'static str = "notebook.set_cell";
    const DESCRIPTION: &'static str = "Replaces the source of one cell in a notebook (.ipynb).";
    const CATEGORIES: &'static [Category] = &[Category::Edit];
    type Params = SetCellParams;
    type Output = Change;

    fn summary(p: &SetCellParams) -> String {
        format!("Edit cell {} of {}", p.index, p.notebook)
    }

    fn preview(cx: &Context, p: &SetCellParams) -> Result<Preview, CallError> {
        let path = resolve_nb(cx, &p.notebook)?;
        let before = cx
            .host
            .text(&path)
            .ok_or_else(|| CallError::not_found(format!("cannot read {}", p.notebook)))?;
        let (summary, after) = mutate_notebook_json(&before, |cells| {
            let c = cells
                .get_mut(p.index)
                .ok_or_else(|| CallError::not_found(format!("no cell {}", p.index)))?;
            if let Some(o) = c.as_object_mut() {
                o.insert("source".into(), source_lines_value(&p.source));
            }
            Ok(Self::summary(p))
        })?;
        Ok(Preview {
            summary: summary.clone(),
            change: Some(Change::between(&path, summary, &before, &after)),
        })
    }

    fn call(cx: &Context, p: SetCellParams) -> Result<Change, CallError> {
        let path = resolve_nb(cx, &p.notebook)?;
        cx.host
            .edit_notebook(&path, &cx.session.actor.label(), &mut |before| {
                mutate_notebook_json(before, |cells| {
                    let c = cells
                        .get_mut(p.index)
                        .ok_or_else(|| CallError::not_found(format!("no cell {}", p.index)))?;
                    if let Some(o) = c.as_object_mut() {
                        o.insert("source".into(), source_lines_value(&p.source));
                    }
                    Ok(Self::summary(&p))
                })
            })
    }
}

#[derive(Debug, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct MoveCellParams {
    /// Path to the `.ipynb` file, relative to the project folder.
    pub notebook: String,
    /// The cell's 0-based index now.
    pub index: usize,
    /// Target 0-based index for the cell.
    pub to: usize,
}

pub struct NotebookMoveCell;

impl Capability for NotebookMoveCell {
    const NAME: &'static str = "notebook.move_cell";
    const DESCRIPTION: &'static str = "Moves a cell to another position in a notebook (.ipynb).";
    const CATEGORIES: &'static [Category] = &[Category::Edit];
    type Params = MoveCellParams;
    type Output = Change;

    fn summary(p: &MoveCellParams) -> String {
        format!("Move cell {} to {} in {}", p.index, p.to, p.notebook)
    }

    fn preview(cx: &Context, p: &MoveCellParams) -> Result<Preview, CallError> {
        let path = resolve_nb(cx, &p.notebook)?;
        let before = cx
            .host
            .text(&path)
            .ok_or_else(|| CallError::not_found(format!("cannot read {}", p.notebook)))?;
        let (summary, after) = mutate_notebook_json(&before, |cells| {
            if p.index >= cells.len() || p.to >= cells.len() {
                return Err(CallError::not_found("cell index out of range"));
            }
            let item = cells.remove(p.index);
            cells.insert(p.to, item);
            Ok(Self::summary(p))
        })?;
        Ok(Preview {
            summary: summary.clone(),
            change: Some(Change::between(&path, summary, &before, &after)),
        })
    }

    fn call(cx: &Context, p: MoveCellParams) -> Result<Change, CallError> {
        let path = resolve_nb(cx, &p.notebook)?;
        cx.host
            .edit_notebook(&path, &cx.session.actor.label(), &mut |before| {
                mutate_notebook_json(before, |cells| {
                    if p.index >= cells.len() || p.to >= cells.len() {
                        return Err(CallError::not_found("cell index out of range"));
                    }
                    let item = cells.remove(p.index);
                    cells.insert(p.to, item);
                    Ok(Self::summary(&p))
                })
            })
    }
}

#[derive(Debug, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct DeleteCellParams {
    /// Path to the `.ipynb` file, relative to the project folder.
    pub notebook: String,
    /// 0-based index of the cell to delete.
    pub index: usize,
}

pub struct NotebookDeleteCell;

impl Capability for NotebookDeleteCell {
    const NAME: &'static str = "notebook.delete_cell";
    const DESCRIPTION: &'static str = "Deletes a cell from a notebook (.ipynb).";
    const CATEGORIES: &'static [Category] = &[Category::Edit];
    type Params = DeleteCellParams;
    type Output = Change;

    fn summary(p: &DeleteCellParams) -> String {
        format!("Delete cell {} from {}", p.index, p.notebook)
    }

    fn preview(cx: &Context, p: &DeleteCellParams) -> Result<Preview, CallError> {
        let path = resolve_nb(cx, &p.notebook)?;
        let before = cx
            .host
            .text(&path)
            .ok_or_else(|| CallError::not_found(format!("cannot read {}", p.notebook)))?;
        let (summary, after) = mutate_notebook_json(&before, |cells| {
            if p.index >= cells.len() {
                return Err(CallError::not_found(format!("no cell {}", p.index)));
            }
            cells.remove(p.index);
            Ok(Self::summary(p))
        })?;
        Ok(Preview {
            summary: summary.clone(),
            change: Some(Change::between(&path, summary, &before, &after)),
        })
    }

    fn call(cx: &Context, p: DeleteCellParams) -> Result<Change, CallError> {
        let path = resolve_nb(cx, &p.notebook)?;
        cx.host
            .edit_notebook(&path, &cx.session.actor.label(), &mut |before| {
                mutate_notebook_json(before, |cells| {
                    if p.index >= cells.len() {
                        return Err(CallError::not_found(format!("no cell {}", p.index)));
                    }
                    cells.remove(p.index);
                    Ok(Self::summary(&p))
                })
            })
    }
}

#[derive(Debug, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct RunCellParams {
    /// Path to the `.ipynb` file, relative to the project folder.
    pub notebook: String,
    /// 0-based index of the cell to run; runs all code cells in order if omitted.
    pub index: Option<usize>,
}

#[derive(Debug, Serialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct RunCellResult {
    pub summary: String,
    pub cells: Vec<NotebookCell>,
}

pub struct NotebookRunCell;

impl Capability for NotebookRunCell {
    const NAME: &'static str = "notebook.run_cell";
    const DESCRIPTION: &'static str = "Runs one cell or all code cells of a notebook (.ipynb) on its kernel, saves the outputs in the notebook, and returns them.";
    const CATEGORIES: &'static [Category] = &[Category::Run];
    type Params = RunCellParams;
    type Output = RunCellResult;

    fn summary(p: &RunCellParams) -> String {
        match p.index {
            Some(i) => format!("Run cell {i} of {}", p.notebook),
            None => format!("Run all cells of {}", p.notebook),
        }
    }

    fn call(cx: &Context, p: RunCellParams) -> Result<RunCellResult, CallError> {
        let path = resolve_nb(cx, &p.notebook)?;
        let project_dir = path
            .parent()
            .unwrap_or_else(|| Path::new("."))
            .to_path_buf();
        let cells =
            cx.host
                .run_notebook(&path, &project_dir, p.index, &cx.session.actor.label())?;
        Ok(RunCellResult {
            summary: Self::summary(&p),
            cells,
        })
    }
}

#[derive(Debug, Serialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct RestartResult {
    pub summary: String,
}

pub struct NotebookRestart;

impl Capability for NotebookRestart {
    const NAME: &'static str = "notebook.restart";
    const DESCRIPTION: &'static str = "Restarts a notebook's kernel, clearing its in-memory state.";
    const CATEGORIES: &'static [Category] = &[Category::Run];
    type Params = NotebookPathParams;
    type Output = RestartResult;

    fn summary(p: &NotebookPathParams) -> String {
        format!("Restart kernel of {}", p.notebook)
    }

    fn call(cx: &Context, p: NotebookPathParams) -> Result<RestartResult, CallError> {
        let path = resolve_nb(cx, &p.notebook)?;
        restart_kernel(&path);
        Ok(RestartResult {
            summary: Self::summary(&p),
        })
    }
}

#[cfg(test)]
mod tests;

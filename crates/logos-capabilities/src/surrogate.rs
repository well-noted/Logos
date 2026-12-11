//! `analysis.surrogate`: a Gaussian-process surrogate of an experiment's results. It reports how
//! well the metric can be predicted between the runs and, on request, predicts it at given
//! parameter values.

use std::path::Path;

use logos_experiment::results::ResultsDir;
use logos_experiment::surrogate::{Gp, GpSummary, Kernel, Prediction, final_values};
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

use crate::{CallError, Capability, Category, Context, Entry, ErrorKind, entry};

pub(crate) fn entries() -> Vec<Entry> {
    vec![entry::<AnalysisSurrogate>()]
}

#[derive(Debug, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct SurrogateParams {
    /// A `.nlogox` path relative to the session's model folder; the session's model if left out.
    pub model: Option<String>,
    /// The results folder, as `experiment.results` lists it.
    pub folder: String,
    /// The metric to predict, one of the experiment's metrics.
    pub metric: String,
    /// The parameters to predict from; the experiment's variables that vary across the runs if
    /// left out.
    #[serde(default)]
    pub parameters: Option<Vec<String>>,
    /// `matern52` (the default) or `rbf`.
    #[serde(default)]
    #[schemars(with = "Option<String>")]
    pub kernel: Option<Kernel>,
    /// Parameter values to predict at, one list per point in the order of `parameters`.
    #[serde(default)]
    pub at: Vec<Vec<f64>>,
}

#[derive(Debug, Serialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct SurrogateOutput {
    pub metric: String,
    pub parameters: Vec<String>,
    #[schemars(with = "serde_json::Value")]
    pub summary: GpSummary,
    #[schemars(with = "Vec<serde_json::Value>")]
    pub predictions: Vec<Prediction>,
}

pub struct AnalysisSurrogate;

impl Capability for AnalysisSurrogate {
    const NAME: &'static str = "analysis.surrogate";
    const DESCRIPTION: &'static str = "Fits a Gaussian-process surrogate of a metric's final values to an experiment's runs: length scales per parameter, replicate noise, leave-one-out R², and predictions with uncertainty at given parameter values.";
    const CATEGORIES: &'static [Category] = &[Category::Read];
    type Params = SurrogateParams;
    type Output = SurrogateOutput;

    fn call(cx: &Context, p: SurrogateParams) -> Result<SurrogateOutput, CallError> {
        let model = cx.model(p.model.as_deref())?;
        let project = model.parent().unwrap_or(Path::new(""));
        let dir = project.join(&p.folder);
        let r = ResultsDir::open(&dir)
            .map_err(|e| CallError::not_found(format!("{}: {e}", p.folder)))?;
        let runs = r
            .saved_runs()
            .map_err(|e| CallError::failed(e.to_string()))?;
        let parameters = match p.parameters {
            Some(ps) => ps,
            None => r
                .meta
                .variables
                .iter()
                .filter(|v| {
                    let (x, _) = final_values(&runs, &r.meta.metrics, &p.metric, &[(*v).clone()])
                        .unwrap_or_default();
                    x.iter().any(|row| row[0] != x[0][0])
                })
                .cloned()
                .collect(),
        };
        if parameters.is_empty() {
            return Err(CallError::new(
                ErrorKind::InvalidParams,
                "no parameter varies across these runs",
            ));
        }
        let (x, y) = final_values(&runs, &r.meta.metrics, &p.metric, &parameters)
            .map_err(|e| CallError::new(ErrorKind::InvalidParams, e.to_string()))?;
        let gp = Gp::fit(p.kernel.unwrap_or_default(), &x, &y, &parameters)
            .map_err(|e| CallError::failed(e.to_string()))?;
        for point in &p.at {
            if point.len() != parameters.len() {
                return Err(CallError::new(
                    ErrorKind::InvalidParams,
                    format!(
                        "each point in `at` needs {} values ({})",
                        parameters.len(),
                        parameters.join(", ")
                    ),
                ));
            }
        }
        Ok(SurrogateOutput {
            summary: gp.summary(&y),
            predictions: p.at.iter().map(|pt| gp.predict(pt)).collect(),
            metric: p.metric,
            parameters,
        })
    }
}

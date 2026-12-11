//! The LLM call log: a results folder's recorded calls, run by run, with cost
//! estimates from the user's price table.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use logos_llm::{CallRecord, Prices, Store};
use serde::Serialize;
use serde_json::{Value as Json, json};

use crate::session::{AppError, AppResult};

fn prices() -> Prices {
    logos_secrets::config_dir()
        .map(|d| Prices::load(&d.join("llm-prices.toml")))
        .unwrap_or_default()
}

/// The price table's file, created with its template if missing.
pub fn prices_path() -> AppResult<PathBuf> {
    let p = logos_secrets::config_dir()
        .ok_or_else(|| AppError::new("no configuration folder for Logos"))?
        .join("llm-prices.toml");
    let _ = Prices::load(&p);
    Ok(p)
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct RunCalls {
    pub run: u64,
    pub calls: u64,
    pub input_tokens: u64,
    pub output_tokens: u64,
    pub cost: Option<f64>,
    pub errors: u64,
}

/// The runs of a results folder that have recorded calls (0 for calls outside runs).
pub fn runs(dir: &Path) -> AppResult<Json> {
    let store = Store::new(dir);
    let prices = prices();
    let mut out = Vec::new();
    for run in store.runs() {
        let calls = store.load(run).map_err(|e| AppError::new(e.to_string()))?;
        let costs: Vec<f64> = calls.iter().filter_map(|c| prices.cost(c)).collect();
        out.push(RunCalls {
            run,
            calls: calls.len() as u64,
            input_tokens: calls.iter().map(|c| c.tokens.input.unwrap_or(0)).sum(),
            output_tokens: calls.iter().map(|c| c.tokens.output.unwrap_or(0)).sum(),
            cost: (!costs.is_empty()).then(|| costs.iter().sum()),
            errors: calls.iter().filter(|c| is_error(c)).count() as u64,
        });
    }
    let skipped = std::fs::read_to_string(dir.join(logos_experiment::llm::SKIPPED_FILE))
        .ok()
        .and_then(|t| serde_json::from_str::<Json>(&t).ok());
    Ok(json!({ "runs": out, "currency": prices.currency, "skipped": skipped }))
}

fn is_error(c: &CallRecord) -> bool {
    c.error.is_some() || !(200..300).contains(&c.status)
}

/// One run's calls, each with its cost estimate and whether it was a retry, and totals per
/// provider and model.
pub fn calls(dir: &Path, run: u64) -> AppResult<Json> {
    let calls = Store::new(dir)
        .load(run)
        .map_err(|e| AppError::new(e.to_string()))?;
    let prices = prices();
    let mut totals: BTreeMap<String, (u64, u64, u64, f64, bool)> = BTreeMap::new();
    let mut rows = Vec::with_capacity(calls.len());
    for (i, c) in calls.iter().enumerate() {
        let cost = prices.cost(c);
        // A retry: the library says so, or the same request follows a failed one.
        let retried = c
            .request_headers
            .get("x-stainless-retry-count")
            .is_some_and(|n| n != "0")
            || (i > 0 && is_error(&calls[i - 1]) && calls[i - 1].request == c.request);
        let key = format!(
            "{}/{}",
            c.provider.as_str(),
            c.model.as_deref().unwrap_or("?")
        );
        let t = totals.entry(key).or_insert((0, 0, 0, 0.0, false));
        t.0 += 1;
        t.1 += c.tokens.input.unwrap_or(0);
        t.2 += c.tokens.output.unwrap_or(0);
        match cost {
            Some(x) => t.3 += x,
            None => t.4 = true,
        }
        let mut v = serde_json::to_value(c).map_err(|e| AppError::new(e.to_string()))?;
        v["cost"] = json!(cost);
        v["retried"] = json!(retried);
        v["ok"] = json!(!is_error(c));
        rows.push(v);
    }
    let totals: Vec<Json> = totals
        .into_iter()
        .map(|(k, (n, i, o, cost, unpriced))| {
            json!({ "provider": k, "calls": n, "inputTokens": i, "outputTokens": o,
                    "cost": cost, "unpriced": unpriced })
        })
        .collect();
    Ok(json!({ "run": run, "calls": rows, "totals": totals, "currency": prices.currency }))
}

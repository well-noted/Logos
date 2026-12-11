//! Counting tokens on every run whose model calls a language model,
//! whether or not the run records. A [`Counter`] is a proxy hook that keeps only
//! counts: for each run, and for each agent and tick where calls are tagged, how many
//! calls there were and the input, output and reasoning tokens the provider's usage block
//! reported. It stores no request and no reply.
//!
//! Counts are never estimated. A call whose reply carries no usage (a server that doesn't
//! report it, as some local servers don't) adds to the calls but to no tokens, and is counted
//! in `calls_without_usage`, so a report can say that the tokens are those of the calls that
//! reported them. A call answered from the cache or a recording ran no inference: it is
//! counted as `from_cache_or_recording` and adds no tokens, so a replay reports none of the
//! recorded run's load. A call that failed (an error, a refused call) is counted in `failed`.

use std::collections::BTreeMap;
use std::sync::{Arc, Mutex};

use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

use crate::proxy::Hooks;
use crate::record::{CallRecord, Provider};

/// What was counted for some calls.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Tally {
    /// Every call the model made, whatever became of it.
    pub calls: u64,
    /// Calls that reached a provider and were answered, which ran inference.
    pub answered: u64,
    /// Calls answered from the experiment's cache or a recording: no inference.
    pub from_cache_or_recording: u64,
    /// Calls that failed: the provider couldn't be reached, answered an error, or the proxy
    /// refused the call.
    pub failed: u64,
    /// Answered calls whose reply carried a usage block.
    pub with_usage: u64,
    pub input_tokens: u64,
    pub output_tokens: u64,
    /// Reasoning tokens, when the provider counts them separately (usually also in output).
    pub reasoning_tokens: u64,
}

impl Tally {
    /// Answered calls that reported no usage: their tokens are not in the totals.
    pub fn calls_without_usage(&self) -> u64 {
        self.answered - self.with_usage
    }

    fn add(&mut self, call: &CallRecord) {
        self.calls += 1;
        if call.cached || call.replayed {
            self.from_cache_or_recording += 1;
        } else if call.status >= 400 || call.status == 0 {
            self.failed += 1;
        } else {
            self.answered += 1;
            let t = &call.tokens;
            if t.input.is_some() || t.output.is_some() {
                self.with_usage += 1;
                self.input_tokens += t.input.unwrap_or(0);
                self.output_tokens += t.output.unwrap_or(0);
                self.reasoning_tokens += t.reasoning.unwrap_or(0);
            }
        }
    }

    fn merge(&mut self, other: &Tally) {
        self.calls += other.calls;
        self.answered += other.answered;
        self.from_cache_or_recording += other.from_cache_or_recording;
        self.failed += other.failed;
        self.with_usage += other.with_usage;
        self.input_tokens += other.input_tokens;
        self.output_tokens += other.output_tokens;
        self.reasoning_tokens += other.reasoning_tokens;
    }

    /// The tally as the usage file writes it: tokens are `null` when no answered call
    /// reported usage, never a zero that looks like a count.
    pub fn report(&self) -> Value {
        let n = |v: u64| {
            if self.with_usage == 0 {
                Value::Null
            } else {
                json!(v)
            }
        };
        json!({
            "calls": self.calls,
            "answered": self.answered,
            "fromCacheOrRecording": self.from_cache_or_recording,
            "failed": self.failed,
            "callsWithoutUsage": self.calls_without_usage(),
            "inputTokens": n(self.input_tokens),
            "outputTokens": n(self.output_tokens),
            "reasoningTokens": n(self.reasoning_tokens),
        })
    }

    /// `[calls, input, output, reasoning]` with `null` tokens when none were reported: the
    /// compact form of the per-agent, per-tick counts.
    fn compact(&self) -> Value {
        let n = |v: u64| {
            if self.with_usage == 0 {
                Value::Null
            } else {
                json!(v)
            }
        };
        json!([
            self.calls,
            n(self.input_tokens),
            n(self.output_tokens),
            n(self.reasoning_tokens)
        ])
    }
}

/// One run's counts.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct RunUsage {
    pub total: Tally,
    /// By the call's `agent` tag, then its `step` tag; calls with no tag are under `""`.
    pub by_agent_step: BTreeMap<String, BTreeMap<String, Tally>>,
    /// By provider and model: where the load went.
    pub by_model: BTreeMap<String, Tally>,
}

/// The proxy hook that counts, around the experiment's budgets and cache if it has them.
pub struct Counter {
    inner: Option<Arc<dyn Hooks>>,
    runs: Mutex<BTreeMap<u64, RunUsage>>,
}

impl Counter {
    pub fn new(inner: Option<Arc<dyn Hooks>>) -> Counter {
        Counter {
            inner,
            runs: Mutex::new(BTreeMap::new()),
        }
    }

    /// A run's counts so far (run 0 is calls outside any run).
    pub fn run(&self, run: u64) -> RunUsage {
        self.runs
            .lock()
            .unwrap()
            .get(&run)
            .cloned()
            .unwrap_or_default()
    }

    /// Every run's counts.
    pub fn all(&self) -> BTreeMap<u64, RunUsage> {
        self.runs.lock().unwrap().clone()
    }
}

impl Hooks for Counter {
    fn before_forward(&self, provider: Provider) -> Result<(), String> {
        match &self.inner {
            Some(h) => h.before_forward(provider),
            None => Ok(()),
        }
    }

    fn cached(&self, method: &str, path: &str, request: &Value) -> Option<CallRecord> {
        self.inner.as_ref()?.cached(method, path, request)
    }

    fn after_call(&self, call: &CallRecord) {
        if let Some(h) = &self.inner {
            h.after_call(call);
        }
        let mut runs = self.runs.lock().unwrap();
        let u = runs.entry(call.run).or_default();
        u.total.add(call);
        u.by_agent_step
            .entry(call.agent.clone().unwrap_or_default())
            .or_default()
            .entry(call.step.clone().unwrap_or_default())
            .or_default()
            .add(call);
        let model = format!(
            "{}/{}",
            call.provider.as_str(),
            call.model.as_deref().unwrap_or("?")
        );
        u.by_model.entry(model).or_default().add(call);
    }
}

/// The file in a results folder with the experiment's token counts.
pub const USAGE_FILE: &str = "llm-usage.json";

/// What `llm-usage.json` says about one run.
fn run_report(u: &RunUsage) -> Value {
    json!({
        "total": u.total.report(),
        "byModel": u.by_model.iter().map(|(m, t)| (m.clone(), t.report()))
            .collect::<serde_json::Map<_, _>>(),
        "byAgentStep": u.by_agent_step.iter().map(|(agent, steps)| {
            (agent.clone(), Value::Object(steps.iter()
                .map(|(step, t)| (step.clone(), t.compact())).collect()))
        }).collect::<serde_json::Map<_, _>>(),
    })
}

/// The experiment's usage file: the counts of every run in `runs`, merged with those of the
/// runs an earlier `logos run` of the same results folder wrote (`earlier`, the file's
/// contents), and the total over all of them. `mode` is how the calls were handled
/// (`count` or `record`).
pub fn usage_file(mode: &str, runs: &BTreeMap<u64, RunUsage>, earlier: Option<&Value>) -> Value {
    let mut all: serde_json::Map<String, Value> = earlier
        .and_then(|e| e.get("runs"))
        .and_then(Value::as_object)
        .cloned()
        .unwrap_or_default();
    for (n, u) in runs {
        all.insert(n.to_string(), run_report(u));
    }
    // The total is the sum of the runs' totals, in the same tokens-are-null-when-unreported
    // terms: rebuilt from the report so earlier and new runs add alike.
    let mut total = Tally::default();
    for r in all.values() {
        let t = &r["total"];
        let u = |k: &str| t[k].as_u64();
        let answered = u("answered").unwrap_or(0);
        let without = u("callsWithoutUsage").unwrap_or(0);
        total.merge(&Tally {
            calls: u("calls").unwrap_or(0),
            answered,
            from_cache_or_recording: u("fromCacheOrRecording").unwrap_or(0),
            failed: u("failed").unwrap_or(0),
            with_usage: answered - without.min(answered),
            input_tokens: u("inputTokens").unwrap_or(0),
            output_tokens: u("outputTokens").unwrap_or(0),
            reasoning_tokens: u("reasoningTokens").unwrap_or(0),
        });
    }
    json!({
        "format": 1,
        "mode": mode,
        "note": "Token counts are the provider's own usage figures, never estimates. A null \
                 count means no call reported usage. callsWithoutUsage are answered calls \
                 whose reply had no usage block: their tokens are in no total. Calls answered \
                 from a cache or a recording ran no inference and add no tokens. byAgentStep \
                 is {agent: {step: [calls, input, output, reasoning]}} from the calls' \
                 X-Logos-Tag; calls with no tag are under agent \"\" and step \"\".",
        "total": total.report(),
        "runs": all,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn call(
        run: u64,
        agent: &str,
        step: &str,
        input: Option<u64>,
        output: Option<u64>,
    ) -> CallRecord {
        serde_json::from_value(json!({
            "run": run, "seq": 1, "provider": "openai", "started": "t", "elapsedMs": 1.0,
            "method": "POST", "path": "/chat/completions", "upstream": "u", "request": {},
            "status": 200, "response": "{}", "model": "m", "agent": agent, "step": step,
            "tokens": {"input": input, "output": output, "reasoning": null},
        }))
        .unwrap()
    }

    #[test]
    fn counts_by_run_agent_and_step_and_never_estimates() {
        let c = Counter::new(None);
        c.after_call(&call(1, "herders 1", "0", Some(10), Some(2)));
        c.after_call(&call(1, "herders 1", "1", Some(12), Some(3)));
        c.after_call(&call(1, "herders 2", "1", None, None));
        let mut cached = call(1, "herders 2", "2", Some(99), Some(9));
        cached.cached = true;
        c.after_call(&cached);
        let mut failed = call(1, "herders 2", "3", None, None);
        failed.status = 429;
        c.after_call(&failed);
        let r = c.run(1);
        assert_eq!(r.total.calls, 5);
        assert_eq!((r.total.answered, r.total.with_usage), (3, 2));
        assert_eq!(r.total.calls_without_usage(), 1);
        assert_eq!((r.total.from_cache_or_recording, r.total.failed), (1, 1));
        // The cached call's tokens ran no inference, so they are in no total.
        assert_eq!((r.total.input_tokens, r.total.output_tokens), (22, 5));
        assert_eq!(r.by_agent_step["herders 1"]["1"].input_tokens, 12);
        assert_eq!(r.by_agent_step["herders 2"].len(), 3);
        assert_eq!(r.by_model["openai/m"].calls, 5);
        assert_eq!(c.run(2), RunUsage::default());
    }

    #[test]
    fn a_server_that_reports_no_usage_leaves_the_counts_null() {
        let c = Counter::new(None);
        c.after_call(&call(1, "a", "0", None, None));
        c.after_call(&call(1, "a", "1", None, None));
        let r = c.run(1).total.report();
        assert_eq!(r["calls"], 2);
        assert_eq!(r["inputTokens"], Value::Null);
        assert_eq!(r["outputTokens"], Value::Null);
        assert_eq!(r["callsWithoutUsage"], 2);
        let file = usage_file("count", &c.all(), None);
        assert_eq!(file["total"]["inputTokens"], Value::Null);
        assert_eq!(
            file["runs"]["1"]["byAgentStep"]["a"]["0"],
            json!([1, null, null, null])
        );
    }

    #[test]
    fn a_resumed_experiment_merges_its_runs_with_the_earlier_ones() {
        let first = Counter::new(None);
        first.after_call(&call(1, "a", "0", Some(10), Some(2)));
        let earlier = usage_file("count", &first.all(), None);
        let second = Counter::new(None);
        second.after_call(&call(2, "a", "0", Some(5), Some(1)));
        let merged = usage_file("count", &second.all(), Some(&earlier));
        assert_eq!(merged["total"]["calls"], 2);
        assert_eq!(merged["total"]["inputTokens"], 15);
        assert_eq!(merged["total"]["outputTokens"], 3);
        assert!(merged["runs"]["1"].is_object() && merged["runs"]["2"].is_object());
    }
}

//! Recording and replaying an experiment's language model calls, for
//! `logos run` and the app: one recording proxy per worker, each in front of that worker's own
//! NetLogo process, the seed each run starts from, the call store in the results
//! folder, and the experiment's budgets and cache.

use std::collections::{BTreeMap, HashMap};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};

use logos_bridge_client::EnvValue;
use logos_llm::{
    CallRecord, Controls, Counter, Hooks, Mismatch, Mode, Options, Proxy, Secrets, Store,
    USAGE_FILE, Upstreams,
};
use serde_json::Value;

use logos_bridge_client::protocol::LoadedExperiment;

use crate::provenance::LlmRun;
use crate::results::ResultsDir;
use crate::runner::{RunHooks, RunOutcome, RunStart};
#[cfg(feature = "llm-and-publishing")]
use logos_llm::{KEY_PLACEHOLDER, KeySource};
#[cfg(feature = "llm-and-publishing")]
use logos_syntax::SyntaxKind;

/// Whether a model probably calls a language model, so its runs count tokens: it uses
/// the Logos LLM bridge, NetLogo's LLM extension, or a provider's library or address in its
/// code or in a Python file next to it. A heuristic on the text of those files, so a model
/// that reaches a model server some other way isn't counted until its calls are tagged or it
/// records (`--record-llm`).
pub fn likely_calls_language_model(project_dir: &Path, model: &Path) -> bool {
    const MARKERS: &[&str] = &[
        "logos-llm.nls",
        "logos_llm",
        "llm:",
        "anthropic",
        "openai",
        "ollama",
        "generativelanguage.googleapis",
        "perplexity",
        "systemone",
        "vllm",
    ];
    // At most this much of a file is read.
    const LIMIT: u64 = 8 << 20;
    let mentions = |path: &Path| -> bool {
        use std::io::Read;
        let Ok(f) = std::fs::File::open(path) else {
            return false;
        };
        let mut text = String::new();
        if f.take(LIMIT).read_to_string(&mut text).is_err() {
            return false;
        }
        let text = text.to_ascii_lowercase();
        MARKERS.iter().any(|m| text.contains(m))
    };
    if project_dir.join("logos-llm.toml").is_file() || mentions(model) {
        return true;
    }
    // Python and NetLogo code files in the project folder itself.
    std::fs::read_dir(project_dir)
        .into_iter()
        .flatten()
        .flatten()
        .map(|e| e.path())
        .filter(|p| {
            p.extension()
                .is_some_and(|x| x == "py" || x == "nls" || x == "txt" || x == "toml")
        })
        .any(|p| mentions(&p))
}

/// The file in a results folder that lists runs a budget kept from starting.
pub const SKIPPED_FILE: &str = "skipped.json";

/// The provider keys Logos looks for in its own environment, to keep their values out of
/// recordings even when they don't come from the project's secrets.
pub(crate) const PROVIDER_KEYS: &[&str] = &[
    "ANTHROPIC_API_KEY",
    "ANTHROPIC_AUTH_TOKEN",
    "OPENAI_API_KEY",
    "GOOGLE_API_KEY",
    "GEMINI_API_KEY",
];

/// What a replay gives a provider key that has no value. It is not a key, and a replay never
/// sends it anywhere.
pub const REPLAY_PLACEHOLDER: &str = "replay-placeholder-not-a-key";

/// The provider key variables a replay may need to fill, besides the project's own.
const REPLAY_KEYS: &[&str] = &[
    "ANTHROPIC_API_KEY",
    "OPENAI_API_KEY",
    "GOOGLE_API_KEY",
    "GEMINI_API_KEY",
    "JEV_API_KEY",
    "MICROSOFT_FOUNDRY_KEY",
];

/// `env` for a replay: the same, and for each variable in `declared` and the provider keys
/// that is neither in `env` nor set in the process (`process` reads it), a placeholder. The
/// model's client library can then start without a key although nothing is sent. A variable
/// with a value is never changed.
pub fn with_replay_placeholders(
    env: &[(String, EnvValue)],
    declared: &[String],
    process: &dyn Fn(&str) -> Option<String>,
) -> Vec<(String, EnvValue)> {
    let mut out = env.to_vec();
    let names = declared
        .iter()
        .map(String::as_str)
        .chain(REPLAY_KEYS.iter().copied());
    for name in names {
        let has_value = out.iter().any(|(k, v)| k == name && !v.0.is_empty())
            || process(name).is_some_and(|v| !v.is_empty());
        if !has_value {
            out.retain(|(k, _)| k != name);
            out.push((name.to_owned(), EnvValue(REPLAY_PLACEHOLDER.into())));
        }
    }
    out
}

/// Why a replay that ran `done` of the `recorded` runs failed to replay the recording;
/// `None` when it replayed every one.
pub fn incomplete_replay(recorded: &[u64], done: &[u64], why: Option<&str>) -> Option<String> {
    let missing: Vec<String> = recorded
        .iter()
        .filter(|n| !done.contains(n))
        .map(u64::to_string)
        .collect();
    if missing.is_empty() && !recorded.is_empty() {
        return None;
    }
    Some(format!(
        "the replay is incomplete: {} of {} recorded run(s) replayed; not replayed: {}{}",
        recorded.len() - missing.len(),
        recorded.len(),
        missing.join(", "),
        why.map(|w| format!(" ({w})")).unwrap_or_default()
    ))
}

/// A recorded experiment being replayed.
pub struct Recorded {
    pub dir: PathBuf,
    store: Store,
    /// Each recorded run's seed, and its measurements to compare with.
    seeds: HashMap<u64, Option<i64>>,
    measurements: HashMap<u64, Value>,
}

impl Recorded {
    pub fn open(results: &ResultsDir) -> Result<Recorded, String> {
        let store = Store::new(results.path());
        if !store.dir().is_dir() {
            return Err(format!(
                "{} has no recorded language model calls; record them with logos run --record-llm",
                results.path().display()
            ));
        }
        let mut seeds = HashMap::new();
        let mut measurements = HashMap::new();
        for s in results.saved().map_err(|e| e.to_string())? {
            let n = s.result.run_number;
            complete(&store, n, s.record.as_ref().and_then(|r| r.llm.as_ref()))?;
            seeds.insert(n, s.record.as_ref().and_then(|r| r.seed));
            measurements.insert(
                n,
                s.result
                    .raw
                    .get("measurements")
                    .cloned()
                    .unwrap_or(Value::Null),
            );
        }
        if seeds.is_empty() {
            return Err(format!(
                "{} has no finished run, so there is nothing to replay",
                results.path().display()
            ));
        }
        Ok(Recorded {
            dir: results.path().to_owned(),
            store,
            seeds,
            measurements,
        })
    }

    /// The runs there are recordings of.
    pub fn runs(&self) -> Vec<u64> {
        let mut v: Vec<u64> = self.seeds.keys().copied().collect();
        v.sort_unstable();
        v
    }
}

/// Refuses a finished run whose calls can't be read, or aren't as many as its run record
/// says. A run that only counted its calls (`count`) has none to check.
fn complete(store: &Store, run: u64, recorded: Option<&LlmRun>) -> Result<(), String> {
    let calls = store
        .load(run)
        .map_err(|e| format!("the recording of run {run} is damaged: {e}"))?;
    match recorded {
        Some(r) if r.mode != "count" && r.calls != calls.len() as u64 => Err(format!(
            "the recording of run {run} is incomplete: its run record says {} language model \
             call(s), and {} are recorded",
            r.calls,
            calls.len()
        )),
        _ => Ok(()),
    }
}

/// The proxies and what they collected.
pub struct Llm {
    pub proxies: Vec<Proxy>,
    store: Store,
    replay: Option<Recorded>,
    controls: Option<Arc<Controls>>,
    /// Counts every call's tokens, recorded or not.
    counter: Arc<Counter>,
    /// Only counting: nothing is stored, runs aren't seeded and the proxy isn't the model's
    /// HTTP proxy.
    count_only: bool,
    results_dir: PathBuf,
    /// One writer of the usage file at a time.
    usage_lock: Mutex<()>,
    /// `PYTHONPATH` with the tag helper first.
    python_path: Option<String>,
    /// The seed each run was given.
    seeds: Mutex<HashMap<u64, Option<i64>>>,
    /// Whether the experiment sets `random-seed` itself, so Logos leaves the seed alone.
    experiment_seeds: AtomicBool,
    pub mismatch: Mutex<Option<Mismatch>>,
    /// Replayed runs whose results differ from the recorded ones.
    pub differing: Mutex<Vec<u64>>,
    /// Each finished run's seed and summary, for the caller's run records.
    summaries: Mutex<HashMap<u64, (Option<i64>, LlmRun)>>,
    /// Where the overlays of NetLogo's LLM extension's configuration files go, and the keys for
    /// their placeholders.
    #[cfg(feature = "llm-and-publishing")]
    overlays: PathBuf,
    #[cfg(feature = "llm-and-publishing")]
    overlay_keys: Arc<OverlayKeys>,
}

impl Llm {
    /// Starts one proxy per worker. `env` is what the bridges get besides the proxy's
    /// settings (the project's secrets), whose values are kept out of recordings.
    /// `controls` holds the budgets and cache (not used in replay); `helper_dir` is where the
    /// tag helper is written for the runs' Python.
    pub fn start(
        workers: usize,
        results_dir: &Path,
        env: &[(String, EnvValue)],
        replay: Option<Recorded>,
        controls: Option<Arc<Controls>>,
        helper_dir: Option<&Path>,
    ) -> Result<Llm, String> {
        Llm::start_with(
            workers,
            results_dir,
            env,
            replay,
            controls,
            helper_dir,
            false,
        )
    }

    /// Starts proxies that only count tokens: the run records no request and no reply,
    /// is not seeded, and nothing about it changes but the counts. `llm-usage.json` and the
    /// run records say how many calls and tokens each run used.
    pub fn start_counting(
        workers: usize,
        results_dir: &Path,
        env: &[(String, EnvValue)],
        helper_dir: Option<&Path>,
    ) -> Result<Llm, String> {
        Llm::start_with(workers, results_dir, env, None, None, helper_dir, true)
    }

    fn start_with(
        workers: usize,
        results_dir: &Path,
        env: &[(String, EnvValue)],
        replay: Option<Recorded>,
        controls: Option<Arc<Controls>>,
        helper_dir: Option<&Path>,
        count_only: bool,
    ) -> Result<Llm, String> {
        let counter = Arc::new(Counter::new(controls.clone().map(|c| c as Arc<dyn Hooks>)));
        let plain: Vec<(String, String)> =
            env.iter().map(|(k, v)| (k.clone(), v.0.clone())).collect();
        let mut secrets: Vec<(String, String)> = plain.clone();
        for k in PROVIDER_KEYS {
            if let Ok(v) = std::env::var(k) {
                secrets.push(((*k).to_owned(), v));
            }
        }
        let upstreams = Upstreams::from_env(&plain);
        let mode = if replay.is_some() {
            Mode::Replay
        } else {
            Mode::Record
        };
        #[cfg(feature = "llm-and-publishing")]
        let overlay_keys = Arc::new(OverlayKeys {
            secrets: secrets.clone(),
            files: Mutex::default(),
        });
        #[cfg(feature = "llm-and-publishing")]
        let keys: Option<Arc<dyn KeySource>> = Some(overlay_keys.clone());
        #[cfg(not(feature = "llm-and-publishing"))]
        let keys = None;
        let mut proxies = Vec::with_capacity(workers);
        for _ in 0..workers.max(1) {
            let proxy = Proxy::start(Options {
                mode,
                upstreams: upstreams.clone(),
                secrets: Secrets::new(secrets.clone()),
                hooks: Some(counter.clone() as Arc<dyn Hooks>),
                keys: keys.clone(),
            })
            .map_err(|e| format!("cannot start the recording proxy: {e}"))?;
            if count_only {
                // Counts only: the calls are not kept.
                proxy.store_through_hooks_only();
            }
            proxies.push(proxy);
        }
        let python_path = match helper_dir {
            Some(d) => {
                let existing = plain
                    .iter()
                    .find(|(k, _)| k == "PYTHONPATH")
                    .map(|(_, v)| v.as_str());
                Some(
                    logos_llm::helper_path(d, existing)
                        .map_err(|e| format!("cannot write the tag helper: {e}"))?,
                )
            }
            None => None,
        };
        let llm = Llm {
            proxies,
            store: Store::new(results_dir),
            replay,
            controls,
            counter,
            count_only,
            results_dir: results_dir.to_owned(),
            usage_lock: Mutex::new(()),
            python_path,
            seeds: Mutex::new(HashMap::new()),
            experiment_seeds: AtomicBool::new(false),
            mismatch: Mutex::new(None),
            differing: Mutex::new(Vec::new()),
            summaries: Mutex::new(HashMap::new()),
            #[cfg(feature = "llm-and-publishing")]
            overlays: results_dir.join(logos_llm::record::LLM_DIR).join("netlogo"),
            #[cfg(feature = "llm-and-publishing")]
            overlay_keys,
        };
        // Calls outside any run (pre-experiment commands) go through the first proxy.
        if let Some(r) = &llm.replay {
            let outside = r.store.load(0).map_err(|e| e.to_string())?;
            llm.proxies[0].begin_run(0, Some(outside));
        }
        Ok(llm)
    }

    pub fn mode(&self) -> &'static str {
        if self.replay.is_some() {
            "replay"
        } else if self.count_only {
            "count"
        } else {
            "record"
        }
    }

    /// Whether the proxies only count.
    pub fn counts_only(&self) -> bool {
        self.count_only
    }

    /// The counts of every run so far, for a report.
    pub fn counter(&self) -> &Arc<Counter> {
        &self.counter
    }

    /// One line for the end of an experiment: calls and tokens counted, and a warning when a
    /// provider reported no usage.
    pub fn usage_line(&self) -> String {
        let all = self.counter.all();
        let mut t = logos_llm::Tally::default();
        for u in all.values() {
            t.calls += u.total.calls;
            t.answered += u.total.answered;
            t.with_usage += u.total.with_usage;
            t.failed += u.total.failed;
            t.from_cache_or_recording += u.total.from_cache_or_recording;
            t.input_tokens += u.total.input_tokens;
            t.output_tokens += u.total.output_tokens;
            t.reasoning_tokens += u.total.reasoning_tokens;
        }
        let tokens = if t.answered > 0 && t.with_usage == 0 {
            "tokens not reported by the provider".to_owned()
        } else {
            format!(
                "{} input, {} output and {} reasoning tokens",
                t.input_tokens, t.output_tokens, t.reasoning_tokens
            )
        };
        let mut line = format!("Language model calls: {} ({tokens})", t.calls);
        if t.calls_without_usage() > 0 && t.with_usage > 0 {
            line.push_str(&format!(
                "; {} call(s) reported no usage and are not in the tokens",
                t.calls_without_usage()
            ));
        }
        if t.failed > 0 {
            line.push_str(&format!("; {} failed", t.failed));
        }
        line
    }

    /// Writes `llm-usage.json` into the results folder, merged with the runs an earlier
    /// `logos run` of it counted. Not for a replay, which makes no calls.
    fn write_usage(&self) -> Result<(), String> {
        if self.replay.is_some() {
            return Ok(());
        }
        let _one = self.usage_lock.lock().unwrap();
        let path = self.results_dir.join(USAGE_FILE);
        let earlier: Option<Value> = std::fs::read_to_string(&path)
            .ok()
            .and_then(|t| serde_json::from_str(&t).ok());
        let file =
            logos_llm::counts::usage_file(self.mode(), &self.counter.all(), earlier.as_ref());
        std::fs::write(
            &path,
            serde_json::to_vec_pretty(&file).expect("JSON serializes"),
        )
        .map_err(|e| format!("cannot write {}: {e}", path.display()))
    }

    /// The bridge environment for `worker`: the project's secrets and the proxy's settings.
    pub fn bridge_env(
        &self,
        worker: usize,
        secrets: &[(String, EnvValue)],
    ) -> Vec<(String, EnvValue)> {
        let proxy = if self.count_only {
            self.proxies[worker].count_env()
        } else {
            self.proxies[worker].env()
        };
        let mut env: Vec<(String, EnvValue)> = secrets
            .iter()
            .filter(|(k, _)| !proxy.iter().any(|(p, _)| p == k))
            .cloned()
            .collect();
        env.extend(proxy.into_iter().map(|(k, v)| (k, EnvValue(v))));
        if self.replay.is_some() {
            // Nothing is sent in a replay, so nothing needs the user's consent.
            env.push(("LOGOS_LLM_REPLAY".into(), EnvValue("1".into())));
        }
        if let Some(p) = &self.python_path {
            env.retain(|(k, _)| k != "PYTHONPATH");
            env.push(("PYTHONPATH".into(), EnvValue(p.clone())));
        }
        env
    }

    /// A finished run's seed and summary.
    pub fn summary(&self, run: u64) -> Option<(Option<i64>, LlmRun)> {
        self.summaries.lock().unwrap().get(&run).cloned()
    }

    pub fn controls(&self) -> Option<&Arc<Controls>> {
        self.controls.as_ref()
    }

    /// Notes whether the experiment sets `random-seed`, from its variables.
    pub fn experiment_loaded(&self, variables: &[String]) {
        let sets = variables
            .iter()
            .any(|v| v.eq_ignore_ascii_case("random-seed"));
        self.experiment_seeds.store(sets, Ordering::SeqCst);
    }

    /// Before `run` starts on `worker`: its seed, and in replay its recorded calls.
    pub fn before_run(&self, worker: usize, run: u64) -> Result<Option<i64>, String> {
        let seed = match &self.replay {
            Some(r) => {
                let calls = r.store.load(run).map_err(|e| e.to_string())?;
                self.proxies[worker].begin_run(run, Some(calls));
                r.seeds.get(&run).copied().flatten()
            }
            None => {
                // A budget used up starts no further run.
                if let Some(why) = self.controls.as_ref().and_then(|c| c.exhausted()) {
                    return Err(why);
                }
                self.proxies[worker].begin_run(run, None);
                // Counting changes nothing about a run, its seed included.
                (!self.count_only && !self.experiment_seeds.load(Ordering::SeqCst))
                    .then(|| new_seed(run))
            }
        };
        self.seeds.lock().unwrap().insert(run, seed);
        Ok(seed)
    }

    pub fn should_stop(&self, worker: usize) -> bool {
        self.proxies[worker].mismatched()
    }

    /// After a run on `worker`: stores its calls and gives its seed and summary for the run
    /// record. A replay that departed from its recording is kept in `mismatch`.
    pub fn after_run(
        &self,
        worker: usize,
        run: u64,
        measurements: Option<&Value>,
    ) -> Result<(Option<i64>, LlmRun), String> {
        let calls = self.proxies[worker].end_run();
        if !self.count_only {
            self.store
                .save(run, &calls.calls)
                .map_err(|e| format!("cannot save the run's language model calls: {e}"))?;
            self.store
                .append_abandoned(&calls.abandoned)
                .map_err(|e| format!("cannot save the run's abandoned calls: {e}"))?;
        }
        incomplete(
            run,
            &calls.lost,
            &calls.calls,
            self.replay.is_none() && !self.count_only,
        )?;
        if let Some(m) = calls.mismatch {
            self.mismatch.lock().unwrap().get_or_insert(m);
        } else if let (Some(r), Some(now)) = (&self.replay, measurements)
            && r.measurements.get(&run) != Some(now)
        {
            self.differing.lock().unwrap().push(run);
        }
        let seed = self.seeds.lock().unwrap().get(&run).copied().flatten();
        let mut s = if self.count_only {
            // Nothing was kept: the summary is the counter's.
            let t = self.counter.run(run).total;
            LlmRun {
                mode: self.mode().to_owned(),
                calls: t.calls,
                input_tokens: t.input_tokens,
                output_tokens: t.output_tokens,
                cached_calls: 0,
                caching: false,
                replay_of: None,
                python_random: "not seeded by Logos; unseeded unless the model seeds it".into(),
            }
        } else {
            summary(
                self.mode(),
                &calls.calls,
                self.replay.as_ref().map(|r| &r.dir),
            )
        };
        s.caching = self.controls.as_ref().is_some_and(|c| c.settings().cache);
        self.write_usage()?;
        self.summaries
            .lock()
            .unwrap()
            .insert(run, (seed, s.clone()));
        Ok((seed, s))
    }

    /// Stores the calls made outside any run, once the experiment is over.
    pub fn finish(&self) -> Result<(), String> {
        let outside = self.proxies[0].end_run();
        incomplete(0, &outside.lost, &outside.calls, false)?;
        if let Some(m) = outside.mismatch {
            self.mismatch.lock().unwrap().get_or_insert(m);
        }
        if !self.count_only {
            self.store
                .append_outside(&outside.calls)
                .map_err(|e| e.to_string())?;
            self.store
                .append_abandoned(&outside.abandoned)
                .map_err(|e| e.to_string())?;
        }
        self.write_usage()
    }
}

/// A recording with a gap is refused: a call the proxy took a place for but didn't record
/// (`lost`), or, in a recording, call numbers that skip one, would make a replay stop at the
/// gap, so the run fails now, naming the call, instead of leaving a silent hole.
fn incomplete(
    run: u64,
    lost: &[String],
    calls: &[CallRecord],
    recording: bool,
) -> Result<(), String> {
    if !lost.is_empty() {
        return Err(format!(
            "the recording of run {run} is incomplete: {}",
            lost.join("; ")
        ));
    }
    if recording {
        for (next, c) in (1u64..).zip(calls) {
            if c.seq != next {
                let numbers = format!(
                    "the calls are numbered {} to {}",
                    calls.first().map_or(1, |c| c.seq),
                    calls.last().map_or(0, |c| c.seq)
                );
                return Err(if c.seq > next && c.seq - next > 1 {
                    format!(
                        "the recording of run {run} is incomplete: language model calls {next} to {} are missing ({numbers})",
                        c.seq - 1
                    )
                } else if c.seq > next {
                    format!(
                        "the recording of run {run} is incomplete: language model call {next} is missing ({numbers})"
                    )
                } else {
                    format!(
                        "the recording of run {run} is inconsistent: language model call {} is recorded twice ({numbers})",
                        c.seq
                    )
                });
            }
        }
    }
    Ok(())
}

/// A seed in NetLogo's range (`random-seed` takes -2147483648 to 2147483647), different for
/// each run and each time.
fn new_seed(run: u64) -> i64 {
    use std::hash::{BuildHasher, Hasher};
    let mut h = std::collections::hash_map::RandomState::new().build_hasher();
    h.write_u64(run);
    h.write_u128(
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.as_nanos())
            .unwrap_or(0),
    );
    (h.finish() as u32 as i32) as i64
}

fn summary(mode: &str, calls: &[CallRecord], replay_of: Option<&PathBuf>) -> LlmRun {
    LlmRun {
        mode: mode.to_owned(),
        calls: calls.len() as u64,
        input_tokens: calls.iter().map(|c| c.tokens.input.unwrap_or(0)).sum(),
        output_tokens: calls.iter().map(|c| c.tokens.output.unwrap_or(0)).sum(),
        cached_calls: calls.iter().filter(|c| c.cached).count() as u64,
        caching: false,
        replay_of: replay_of.map(|p| p.display().to_string()),
        python_random: "not seeded by Logos; unseeded unless the model seeds it".into(),
    }
}

/// Totals for the end of an experiment.
pub fn totals(results_dir: &Path) -> BTreeMap<&'static str, u64> {
    let store = Store::new(results_dir);
    let mut t = BTreeMap::new();
    for run in store.runs() {
        for c in store.load(run).unwrap_or_default() {
            *t.entry("calls").or_insert(0) += 1;
            *t.entry("input tokens").or_insert(0) += c.tokens.input.unwrap_or(0);
            *t.entry("output tokens").or_insert(0) += c.tokens.output.unwrap_or(0);
        }
    }
    t
}

/// Lists the runs a budget kept from starting, and why, in the results folder.
pub fn write_skipped(results_dir: &Path, runs: &[u64], reason: &str) -> std::io::Result<()> {
    let v = serde_json::json!({ "reason": reason, "runs": runs });
    std::fs::write(
        results_dir.join(SKIPPED_FILE),
        serde_json::to_vec_pretty(&v).expect("JSON serializes"),
    )
}

/// Run hooks from a caller's callbacks, with the recording around them when `llm` is set:
/// seeds and recorded calls before each run, stopping a run that departs from its
/// recording, and storing the calls before `on_done`, which can then read
/// [`Llm::summary`]. Problems with the recording go to `on_error`.
pub struct WithLlm<'a> {
    pub llm: Option<&'a Llm>,
    pub on_started: &'a (dyn Fn(&LoadedExperiment, &[u64]) + Sync),
    pub on_done: &'a (dyn Fn(&LoadedExperiment, &RunOutcome) + Sync),
    pub on_error: &'a (dyn Fn(String) + Sync),
    /// Lines for the experiment's log ([`RunHooks::note`]).
    pub on_note: &'a (dyn Fn(&str) + Sync),
    /// The steps of a run in progress ([`RunHooks::progress`]): run, steps, milliseconds.
    pub on_progress: &'a (dyn Fn(u64, u64, f64) + Sync),
}

impl RunHooks for WithLlm<'_> {
    fn started(&self, e: &LoadedExperiment, runs: &[u64]) {
        if let Some(l) = self.llm {
            l.experiment_loaded(&e.variables);
        }
        (self.on_started)(e, runs)
    }

    fn before_run(&self, worker: usize, run: u64) -> Result<RunStart, String> {
        match self.llm {
            Some(l) => Ok(RunStart {
                seed: l.before_run(worker, run)?,
            }),
            None => Ok(RunStart::default()),
        }
    }

    fn should_stop(&self, worker: usize) -> bool {
        self.llm.is_some_and(|l| l.should_stop(worker))
    }

    #[cfg(feature = "llm-and-publishing")]
    fn netlogo_rewrite(&self, worker: usize, model: &Path) -> Result<Option<Rewrite>, String> {
        match self.llm {
            Some(l) => l.netlogo_rewrite(worker, model),
            None => Ok(None),
        }
    }

    fn note(&self, line: &str) {
        (self.on_note)(line)
    }

    fn progress(&self, _worker: usize, run: u64, steps: u64, elapsed_millis: f64) {
        (self.on_progress)(run, steps, elapsed_millis)
    }

    fn done(&self, e: &LoadedExperiment, o: &RunOutcome) {
        if let Some(l) = self.llm {
            let r = &o.result;
            if let Err(err) = l.after_run(o.worker, r.run_number, r.raw.get("measurements")) {
                (self.on_error)(err);
            }
            if let Some(m) = l.mismatch.lock().unwrap().clone() {
                (self.on_error)(format!("replay stopped: {m}"));
            }
        }
        (self.on_done)(e, o)
    }
}

// --- NetLogo's LLM extension on NetLogo ------------------------------------------------

/// The providers NetLogo's LLM extension knows: its name, its default address, and the
/// variables a host gives its key in (Logos's credential store, the project's secrets).
#[cfg(feature = "llm-and-publishing")]
const EXTENSION_PROVIDERS: &[(&str, &str, &[&str])] = &[
    (
        "anthropic",
        "https://api.anthropic.com/v1",
        &["ANTHROPIC_API_KEY"],
    ),
    (
        "gemini",
        "https://generativelanguage.googleapis.com/v1beta",
        &["GEMINI_API_KEY", "GOOGLE_API_KEY"],
    ),
    ("groq", "https://api.groq.com/openai/v1", &["GROQ_API_KEY"]),
    ("ollama", "http://localhost:11434", &[]),
    ("openai", "https://api.openai.com/v1", &["OPENAI_API_KEY"]),
    (
        "openrouter",
        "https://openrouter.ai/api/v1",
        &["OPENROUTER_API_KEY"],
    ),
    (
        "together",
        "https://api.together.xyz/v1",
        &["TOGETHER_API_KEY"],
    ),
    (
        "typesafe",
        "https://api.typesafe.ai",
        &["JEV_API_KEY", "TYPESAFE_API_KEY"],
    ),
];

/// Scheme and host of an address: where a key may go.
#[cfg(feature = "llm-and-publishing")]
fn origin(url: &str) -> String {
    match url.split_once("://") {
        Some((scheme, rest)) => format!("{scheme}://{}", rest.split('/').next().unwrap_or("")),
        None => url.to_owned(),
    }
}

/// A key a model's configuration file names, kept out of the overlay that replaces it: the
/// file to read it from when a call goes out, the line, and the provider whose address alone it
/// may go to.
#[cfg(feature = "llm-and-publishing")]
struct FileKey {
    file: PathBuf,
    line: String,
    provider: &'static str,
    origin: String,
}

/// The keys for the placeholders in the overlays: the host's key for the provider first,
/// then the model's own file's, each only to its provider's address. Nothing is written: the
/// overlay holds `logos-key:LLMKEY_<n>`, and the file is read when a call needs the key.
#[cfg(feature = "llm-and-publishing")]
#[derive(Default)]
pub struct OverlayKeys {
    secrets: Vec<(String, String)>,
    files: Mutex<Vec<FileKey>>,
}

#[cfg(feature = "llm-and-publishing")]
impl OverlayKeys {
    fn host_key(&self, provider: &str) -> Option<String> {
        let (_, _, vars) = EXTENSION_PROVIDERS.iter().find(|(p, ..)| *p == provider)?;
        vars.iter().find_map(|v| {
            self.secrets
                .iter()
                .find(|(k, _)| k == v)
                .map(|(_, value)| value.clone())
                .filter(|value| !value.trim().is_empty())
        })
    }

    /// The placeholder for a key line of `file`.
    fn register(&self, file: &Path, line: &str, provider: &'static str, origin: String) -> String {
        let mut files = self.files.lock().unwrap();
        files.push(FileKey {
            file: file.to_owned(),
            line: line.to_owned(),
            provider,
            origin,
        });
        format!("{KEY_PLACEHOLDER}LLMKEY_{}", files.len() - 1)
    }
}

#[cfg(feature = "llm-and-publishing")]
impl KeySource for OverlayKeys {
    fn key(&self, name: &str, upstream: &str) -> Option<String> {
        let n: usize = name.strip_prefix("LLMKEY_")?.parse().ok()?;
        let files = self.files.lock().unwrap();
        let k = files.get(n)?;
        if !upstream.eq_ignore_ascii_case(&k.origin) {
            return None;
        }
        if let Some(key) = self.host_key(k.provider) {
            return Some(key);
        }
        let text = std::fs::read_to_string(&k.file).ok()?;
        text.lines().find_map(|l| {
            let (key, value) = l.split_once('=')?;
            (key.trim() == k.line)
                .then(|| value.trim().to_owned())
                .filter(|v| !v.is_empty())
        })
    }
}

/// Code to install in a NetLogo workspace in place of the model's, and commands to run after
/// it (`RunHooks::netlogo_rewrite`).
#[cfg(feature = "llm-and-publishing")]
#[derive(Debug, Clone, PartialEq)]
pub struct Rewrite {
    pub source: String,
    pub commands: Vec<String>,
}

/// A NetLogo string literal's text.
#[cfg(feature = "llm-and-publishing")]
fn unquote(literal: &str) -> String {
    let inner = literal
        .strip_prefix('"')
        .and_then(|l| l.strip_suffix('"'))
        .unwrap_or(literal);
    let mut out = String::new();
    let mut chars = inner.chars();
    while let Some(c) = chars.next() {
        if c == '\\' {
            match chars.next() {
                Some('n') => out.push('\n'),
                Some('t') => out.push('\t'),
                Some(other) => out.push(other),
                None => {}
            }
        } else {
            out.push(c);
        }
    }
    out
}

/// The overlay of a model's configuration file for a proxy at `proxy`: its lines, but every
/// provider's address through the proxy's `/forward/` route and every key a placeholder.
#[cfg(feature = "llm-and-publishing")]
fn overlay(text: &str, file: &Path, proxy: &str, keys: &OverlayKeys, default: bool) -> String {
    let mut lines: Vec<(String, String)> = Vec::new();
    for l in text.lines() {
        let l = l.trim();
        if l.is_empty() || l.starts_with('#') {
            continue;
        }
        if let Some((k, v)) = l.split_once('=') {
            lines.push((k.trim().to_owned(), v.trim().to_owned()));
        }
    }
    let get = |key: &str| {
        lines
            .iter()
            .rev()
            .find(|(k, _)| k == key)
            .map(|(_, v)| v.as_str())
            .filter(|v| !v.is_empty())
    };
    let active = get("provider").unwrap_or("openai").to_ascii_lowercase();
    let base = |p: &str, default: &str| -> String {
        get(&format!("{p}_base_url"))
            .or_else(|| (p == active).then(|| get("base_url")).flatten())
            .unwrap_or(default)
            .trim_end_matches('/')
            .to_owned()
    };
    let mut out = vec![
        "# Written by Logos for a recorded run: the model's configuration file, with every"
            .to_owned(),
        "# provider's address through Logos's recording proxy and its keys left out.".to_owned(),
    ];
    let mut keyed = Vec::new();
    for (k, v) in &lines {
        let lower = k.to_ascii_lowercase();
        if lower == "base_url" || lower.ends_with("_base_url") {
            continue;
        }
        if lower == "api_key" || lower.ends_with("_api_key") {
            let p = if lower == "api_key" {
                active.as_str()
            } else {
                lower.trim_end_matches("_api_key")
            };
            match EXTENSION_PROVIDERS.iter().find(|(name, ..)| *name == p) {
                Some((name, default, _)) if !v.is_empty() => {
                    let placeholder = keys.register(file, k, name, origin(&base(name, default)));
                    out.push(format!("{k}={placeholder}"));
                    keyed.push(*name);
                }
                _ => out.push(format!("{k}={v}")),
            }
            continue;
        }
        out.push(format!("{k}={v}"));
    }
    // A key the host has for the active provider, when the file has none: the extension wants
    // one before it loads the file. The overlay of no file always has one, which a key the
    // model sets later (`llm:set-api-key`) replaces.
    if let Some((name, address, _)) = EXTENSION_PROVIDERS
        .iter()
        .find(|(name, ..)| **name == active)
        && !keyed.contains(name)
        && (default || keys.host_key(name).is_some())
    {
        let placeholder = keys.register(file, "", name, origin(&base(name, address)));
        out.push(format!("{name}_api_key={placeholder}"));
    }
    for (name, default, _) in EXTENSION_PROVIDERS {
        let target = base(name, default);
        let routed = match target.split_once("://") {
            Some((scheme, rest)) => format!("{proxy}/forward/{scheme}/{rest}"),
            None => target,
        };
        out.push(format!("{name}_base_url={routed}"));
    }
    out.join("\n") + "\n"
}

#[cfg(feature = "llm-and-publishing")]
impl Llm {
    /// For a model that uses NetLogo's LLM extension, its code with every configuration file
    /// it loads (`llm:load-config "file"`, `llm:load-profile "name" "file"`) replaced by an
    /// overlay that sends its calls through `worker`'s proxy. The model file isn't
    /// changed: the runner installs the code in the workspace, which keeps the model's folder.
    /// A model that loads no file gets an overlay loaded before its first run. `None` for a
    /// model that doesn't use the extension.
    pub fn netlogo_rewrite(&self, worker: usize, model: &Path) -> Result<Option<Rewrite>, String> {
        let text = std::fs::read_to_string(model)
            .map_err(|e| format!("cannot read {}: {e}", model.display()))?;
        let Some(code) = logos_nlogox::Nlogox::parse(text)
            .ok()
            .and_then(|m| m.code().ok())
        else {
            return Ok(None);
        };
        let structure = logos_syntax::structure_of([code.as_str()]);
        if !structure
            .extensions
            .iter()
            .any(|e| e.eq_ignore_ascii_case("llm"))
        {
            return Ok(None);
        }
        let folder = model.parent().unwrap_or(Path::new("."));
        // NetLogo sends its own prompts, where Logos can't read them first (the native engine
        // checks each one against the datasets' values). So a model that reads a dataset no
        // tool may ship, or any protected one, doesn't go to a provider this way.
        let inputs = crate::protected::ProtectedInputs::of_model_folder(folder);
        if !inputs.refusals().is_empty() {
            return Err(crate::protected::refusal_text(
                "A run with NetLogo's llm extension",
                inputs.refusals(),
            ));
        }
        if inputs.contains_protected_inputs() {
            let names: Vec<&str> = inputs
                .datasets()
                .iter()
                .filter(|d| d.is_protected())
                .map(|d| d.file.as_str())
                .collect();
            return Err(format!(
                concat!(
                    "A run with NetLogo's llm extension refused: the model reads protected data ({}), ",
                    "and NetLogo sends its prompts where Logos can't check them first. Run it on the ",
                    "native engine, which checks every prompt (docs/protected-data-spec.md)."
                ),
                names.join(", ")
            ));
        }
        let proxy = self.proxies[worker].url();
        let dir = self.overlays.join(format!("worker-{worker}"));
        std::fs::create_dir_all(&dir)
            .map_err(|e| format!("cannot write {}: {e}", dir.display()))?;
        let mut written: Vec<(PathBuf, PathBuf)> = Vec::new();
        let mut write = |file: &Path, text: &str, default: bool| -> Result<PathBuf, String> {
            if let Some((_, at)) = written.iter().find(|(f, _)| f == file) {
                return Ok(at.clone());
            }
            let name = file
                .file_name()
                .map(|n| n.to_string_lossy().into_owned())
                .unwrap_or_else(|| "config.txt".into());
            let at = dir.join(format!("{}-{name}", written.len()));
            std::fs::write(
                &at,
                overlay(text, file, &proxy, &self.overlay_keys, default),
            )
            .map_err(|e| format!("cannot write {}: {e}", at.display()))?;
            written.push((file.to_owned(), at.clone()));
            Ok(at)
        };
        let quoted = |p: &Path| format!("\"{}\"", p.to_string_lossy().replace('\\', "/"));
        let (tokens, _) = logos_syntax::lex(&code);
        let tokens: Vec<_> = tokens.into_iter().filter(|t| !t.kind.is_trivia()).collect();
        let mut edits: Vec<(std::ops::Range<usize>, String)> = Vec::new();
        for (i, t) in tokens.iter().enumerate() {
            let word = code[t.span.clone()].to_ascii_lowercase();
            let file_at = match word.as_str() {
                "llm:load-config" => i + 1,
                "llm:load-profile" => i + 2,
                _ => continue,
            };
            let Some(arg) = tokens.get(file_at).filter(|a| a.kind == SyntaxKind::STRING) else {
                return Err(format!(
                    "{word} is given something other than a file name in quotes, so Logos can't \
                     point the model's language model calls at its recording proxy; give the \
                     file's name in quotes"
                ));
            };
            let name = unquote(&code[arg.span.clone()]);
            let beside = folder.join(&name);
            let file = if beside.is_file() {
                beside
            } else {
                PathBuf::from(&name)
            };
            // A file NetLogo can't find either is left for NetLogo to report.
            let Ok(text) = std::fs::read_to_string(&file) else {
                continue;
            };
            let at = write(&file, &text, false)?;
            edits.push((arg.span.clone(), quoted(&at)));
        }
        let mut commands = Vec::new();
        if edits.is_empty()
            && !tokens.iter().any(|t| {
                matches!(
                    code[t.span.clone()].to_ascii_lowercase().as_str(),
                    "llm:load-config" | "llm:load-profile"
                )
            })
        {
            // The model sets the provider as it runs: an overlay of no file, so the extension
            // starts with every provider's address through the proxy.
            let at = write(&dir.join("logos-default.txt"), "provider=openai\n", true)?;
            commands.push(format!("llm:load-config {}", quoted(&at)));
        }
        let mut source = code.clone();
        for (span, text) in edits.into_iter().rev() {
            source.replace_range(span, &text);
        }
        Ok(Some(Rewrite { source, commands }))
    }
}

#[cfg(all(test, feature = "llm-and-publishing"))]
mod netlogo_tests {
    use super::*;

    const REAL: &str = "sk-test-NOTREAL-0123456789abcdef";

    fn model(dir: &Path, code: &str) -> PathBuf {
        let path = dir.join("agents.nlogox");
        let esc = code.replace("]]>", "]]]]><![CDATA[>");
        std::fs::write(
            &path,
            format!(
                "<?xml version=\"1.0\" encoding=\"utf-8\"?>\n<model version=\"NetLogo 7.0.4\" snapToGrid=\"true\">\n  <code><![CDATA[{esc}]]></code>\n  <widgets>\n  </widgets>\n  <info></info>\n  <turtleShapes></turtleShapes>\n  <linkShapes></linkShapes>\n</model>\n"
            ),
        )
        .unwrap();
        path
    }

    fn files_under(dir: &Path, out: &mut Vec<PathBuf>) {
        for e in std::fs::read_dir(dir).unwrap().flatten() {
            let p = e.path();
            if p.is_dir() {
                files_under(&p, out);
            } else {
                out.push(p);
            }
        }
    }

    #[test]
    fn the_overlay_routes_every_provider_and_keeps_keys_out() {
        let keys = OverlayKeys::default();
        let file = Path::new("C:/m/config.txt");
        let text = format!(
            "# mine\nprovider=openai\nopenai_api_key={REAL}\nmodel=gpt-4o-mini\nbase_url=http://127.0.0.1:9/v1\nanthropic_api_key=sk-ant-NOTREAL-1\n"
        );
        let o = overlay(&text, file, "http://127.0.0.1:5000", &keys, false);
        assert!(!o.contains("NOTREAL"), "{o}");
        assert!(o.contains("model=gpt-4o-mini"));
        assert!(o.contains("openai_api_key=logos-key:LLMKEY_0"), "{o}");
        assert!(o.contains("anthropic_api_key=logos-key:LLMKEY_1"), "{o}");
        // The legacy base_url belongs to the active provider.
        assert!(o.contains("openai_base_url=http://127.0.0.1:5000/forward/http/127.0.0.1:9/v1"));
        assert!(o.contains(
            "anthropic_base_url=http://127.0.0.1:5000/forward/https/api.anthropic.com/v1"
        ));
        assert_eq!(
            o.matches("_base_url=http://127.0.0.1:5000/forward/")
                .count(),
            8
        );
        assert!(!o.lines().any(|l| l.starts_with("base_url=")));
    }

    #[test]
    fn a_model_with_protected_data_is_not_run_on_netlogo_with_the_llm_extension() {
        let dir = tempfile::tempdir().unwrap();
        let path = model(
            dir.path(),
            "extensions [ llm ]
to go llm:chat \"hi\" end",
        );
        let llm = Llm::start(1, dir.path(), &[], None, None, None).unwrap();
        // Nothing protected: the overlay is made.
        assert!(llm.netlogo_rewrite(0, &path).unwrap().is_some());
        std::fs::create_dir_all(dir.path().join("data/private")).unwrap();
        std::fs::write(
            dir.path().join("data/private/sites.csv"),
            "site,x,y
Alpha Hollow,523417.82,3712345.1
",
        )
        .unwrap();
        for (class, word) in [
            ("site-location", "protected data"),
            ("unreviewed", "refused"),
        ] {
            std::fs::write(
                dir.path().join("data/sites.csv.dictionary.toml"),
                format!(
                    "description = \"Invented\"
[sensitivity]
class = \"{class}\"
"
                ),
            )
            .unwrap();
            let e = llm.netlogo_rewrite(0, &path).unwrap_err();
            assert!(e.contains(word), "{class}: {e}");
            assert!(!e.contains("523417"), "{e}");
        }
        // A public dataset is not in the way.
        std::fs::write(
            dir.path().join("data/sites.csv.dictionary.toml"),
            "description = \"Invented\"
[sensitivity]
class = \"public\"
",
        )
        .unwrap();
        assert!(llm.netlogo_rewrite(0, &path).unwrap().is_some());
    }

    #[test]
    fn keys_go_only_to_their_provider_and_the_hosts_come_first() {
        let dir = tempfile::tempdir().unwrap();
        let file = dir.path().join("config.txt");
        std::fs::write(&file, format!("provider=openai\nopenai_api_key={REAL}\n")).unwrap();
        let keys = OverlayKeys::default();
        let text = std::fs::read_to_string(&file).unwrap();
        overlay(&text, &file, "http://127.0.0.1:5000", &keys, false);
        assert_eq!(
            keys.key("LLMKEY_0", "https://api.openai.com").as_deref(),
            Some(REAL)
        );
        assert_eq!(keys.key("LLMKEY_0", "https://api.anthropic.com"), None);
        assert_eq!(keys.key("OPENAI_API_KEY", "https://api.openai.com"), None);
        let host = OverlayKeys {
            secrets: vec![("OPENAI_API_KEY".into(), "from-the-store".into())],
            files: Mutex::default(),
        };
        overlay(&text, &file, "http://127.0.0.1:5000", &host, false);
        assert_eq!(
            host.key("LLMKEY_0", "https://api.openai.com").as_deref(),
            Some("from-the-store")
        );
    }

    #[test]
    fn the_rewrite_points_the_models_files_at_overlays() {
        let dir = tempfile::tempdir().unwrap();
        let results = dir.path().join("results");
        std::fs::write(
            dir.path().join("config.txt"),
            format!("provider=openai\nopenai_api_key={REAL}\n"),
        )
        .unwrap();
        std::fs::write(
            dir.path().join("other.txt"),
            "provider=ollama\nollama_base_url=http://localhost:11434\n",
        )
        .unwrap();
        let llm = Llm::start(1, &results, &[], None, None, None).unwrap();
        let code = "extensions [ llm ]\nto setup\n  llm:load-config \"config.txt\"\n  llm:load-profile \"local\" \"other.txt\"\nend\n";
        let path = model(dir.path(), code);
        let r = llm.netlogo_rewrite(0, &path).unwrap().unwrap();
        assert!(r.commands.is_empty());
        assert!(!r.source.contains("\"config.txt\""), "{}", r.source);
        assert!(
            r.source.contains("llm:load-profile \"local\" \""),
            "{}",
            r.source
        );
        assert!(
            r.source.contains("/worker-0/0-config.txt\""),
            "{}",
            r.source
        );
        assert!(r.source.contains("/worker-0/1-other.txt\""), "{}", r.source);
        let mut written = Vec::new();
        files_under(&results, &mut written);
        assert_eq!(written.len(), 2, "{written:?}");
        for f in &written {
            let text = std::fs::read_to_string(f).unwrap();
            assert!(!text.contains("NOTREAL"), "{}: {text}", f.display());
            assert!(text.contains(&llm.proxies[0].url()));
        }
        // The model file itself is unchanged.
        assert!(
            std::fs::read_to_string(&path)
                .unwrap()
                .contains("\"config.txt\"")
        );
    }

    #[test]
    fn other_models_are_left_alone_or_refused_or_given_a_default() {
        let dir = tempfile::tempdir().unwrap();
        let llm = Llm::start(1, &dir.path().join("results"), &[], None, None, None).unwrap();
        let plain = model(dir.path(), "to setup\n  clear-all\nend\n");
        assert_eq!(llm.netlogo_rewrite(0, &plain).unwrap(), None);
        let computed = model(
            dir.path(),
            "extensions [ llm ]\nto setup\n  llm:load-config (word \"con\" \"fig.txt\")\nend\n",
        );
        let e = llm.netlogo_rewrite(0, &computed).unwrap_err();
        assert!(e.contains("file name in quotes"), "{e}");
        let runtime = model(
            dir.path(),
            "extensions [ llm ]\nto setup\n  llm:set-provider \"openai\"\nend\n",
        );
        let r = llm.netlogo_rewrite(0, &runtime).unwrap().unwrap();
        assert_eq!(r.commands.len(), 1, "{r:?}");
        assert!(r.commands[0].starts_with("llm:load-config \""), "{r:?}");
    }
}

#[cfg(test)]
mod incomplete_tests {
    use super::*;

    fn call(seq: u64) -> CallRecord {
        serde_json::from_value(serde_json::json!({
            "run": 1, "seq": seq, "provider": "openai", "started": "t", "elapsedMs": 1.0,
            "method": "POST", "path": "/p", "upstream": "u", "request": {}, "status": 200,
            "response": "{}",
        }))
        .unwrap()
    }

    #[test]
    fn a_recording_with_a_gap_or_a_lost_call_fails_loudly() {
        let whole: Vec<CallRecord> = (1..=4).map(call).collect();
        assert!(incomplete(1, &[], &whole, true).is_ok());
        // Call numbers 1 to 89, then 91: call 90 is missing.
        let gap: Vec<CallRecord> = (1..=89).chain(91..=124).map(call).collect();
        let e = incomplete(1, &[], &gap, true).unwrap_err();
        assert!(
            e.contains("run 1") && e.contains("call 90 is missing"),
            "{e}"
        );
        let e = incomplete(1, &[], &[call(2), call(3)], true).unwrap_err();
        assert!(e.contains("call 1 is missing"), "{e}");
        let e = incomplete(1, &[], &[call(1), call(5)], true).unwrap_err();
        assert!(e.contains("calls 2 to 4 are missing"), "{e}");
        // A replay or a counting run keeps nothing to number, and a lost call always fails.
        assert!(incomplete(1, &[], &gap, false).is_ok());
        let e = incomplete(1, &["call 3 was lost".to_owned()], &whole, false).unwrap_err();
        assert!(
            e.contains("incomplete") && e.contains("call 3 was lost"),
            "{e}"
        );
    }
}

#[cfg(test)]
mod replay_placeholder_tests {
    use super::*;

    fn value<'a>(env: &'a [(String, EnvValue)], name: &str) -> Option<&'a str> {
        env.iter()
            .find(|(k, _)| k == name)
            .map(|(_, v)| v.0.as_str())
    }

    fn none(_: &str) -> Option<String> {
        None
    }

    #[test]
    fn keys_with_no_value_get_a_placeholder() {
        let env = vec![("OPENAI_API_KEY".to_owned(), EnvValue(String::new()))];
        let declared = vec!["ASU_AIR_API_KEY".to_owned()];
        let out = with_replay_placeholders(&env, &declared, &none);
        for name in ["OPENAI_API_KEY", "ASU_AIR_API_KEY", "ANTHROPIC_API_KEY"] {
            assert_eq!(value(&out, name), Some(REPLAY_PLACEHOLDER), "{name}");
        }
        // An empty value is replaced, not repeated.
        assert_eq!(out.iter().filter(|(k, _)| k == "OPENAI_API_KEY").count(), 1);
    }

    #[test]
    fn a_key_with_a_value_is_left_alone() {
        let env = vec![("OPENAI_API_KEY".to_owned(), EnvValue("real-value".into()))];
        let process = |n: &str| (n == "ANTHROPIC_API_KEY").then(|| "from-the-process".to_owned());
        let out = with_replay_placeholders(&env, &[], &process);
        assert_eq!(value(&out, "OPENAI_API_KEY"), Some("real-value"));
        assert_eq!(value(&out, "ANTHROPIC_API_KEY"), None);
    }

    #[test]
    fn an_empty_process_value_counts_as_unset() {
        let process = |n: &str| (n == "GEMINI_API_KEY").then(String::new);
        let out = with_replay_placeholders(&[], &[], &process);
        assert_eq!(value(&out, "GEMINI_API_KEY"), Some(REPLAY_PLACEHOLDER));
    }
}

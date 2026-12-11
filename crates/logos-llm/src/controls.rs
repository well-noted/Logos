//! Budgets and caching: an experiment's settings in
//! `<model name>.experiments.toml`, the price table the user edits, the limits on
//! tokens, estimated cost and calls per minute, and the cache of identical requests within an
//! experiment. Logos estimates cost; it doesn't claim exact billing.

use std::collections::{BTreeMap, HashMap, VecDeque};
use std::path::Path;
use std::sync::Mutex;
use std::time::{Duration, Instant};

use serde::Serialize;
use serde_json::Value;
use toml_edit::{DocumentMut, Item};

use crate::proxy::Hooks;
use crate::record::{CallRecord, Provider};

/// An experiment's language model settings: `[experiments."NAME".llm]`.
#[derive(Debug, Clone, Default, PartialEq, Serialize, serde::Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct LlmSettings {
    /// Record the runs' calls.
    pub record: bool,
    /// Answer identical requests within the experiment from earlier answers (off by default,
    /// for development runs).
    pub cache: bool,
    /// Stop starting runs once this many tokens (input and output) are used.
    pub max_tokens: Option<u64>,
    /// Stop starting runs once the estimated cost reaches this, in the price table's currency.
    pub max_cost: Option<f64>,
    /// Calls per minute at most, per provider; calls wait for their turn.
    pub calls_per_minute: BTreeMap<String, u32>,
}

impl LlmSettings {
    /// Whether any limit or the cache needs the proxy, which needs recording.
    pub fn needs_proxy(&self) -> bool {
        self.record
            || self.cache
            || self.max_tokens.is_some()
            || self.max_cost.is_some()
            || !self.calls_per_minute.is_empty()
    }

    /// Reads them from `<model name>.experiments.toml` next to the model, defaults when the
    /// file or the table is absent.
    pub fn load(model: &Path, experiment: &str) -> LlmSettings {
        let stem = model
            .file_stem()
            .map(|s| s.to_string_lossy().into_owned())
            .unwrap_or_else(|| "model".into());
        let path = model.with_file_name(format!("{stem}.experiments.toml"));
        std::fs::read_to_string(path)
            .ok()
            .and_then(|t| t.parse::<DocumentMut>().ok())
            .map(|d| LlmSettings::from_doc(&d, experiment))
            .unwrap_or_default()
    }

    /// Reads them from a settings document, defaults where absent.
    pub fn from_doc(doc: &DocumentMut, experiment: &str) -> LlmSettings {
        let mut s = LlmSettings::default();
        let Some(t) = doc
            .get("experiments")
            .and_then(|e| e.get(experiment))
            .and_then(|e| e.get("llm"))
            .and_then(Item::as_table_like)
        else {
            return s;
        };
        s.record = t.get("record").and_then(Item::as_bool).unwrap_or(false);
        s.cache = t.get("cache").and_then(Item::as_bool).unwrap_or(false);
        if let Some(b) = t.get("budget").and_then(Item::as_table_like) {
            s.max_tokens = b
                .get("tokens")
                .and_then(Item::as_integer)
                .filter(|n| *n > 0)
                .map(|n| n as u64);
            s.max_cost = b
                .get("cost")
                .and_then(|v| v.as_float().or_else(|| v.as_integer().map(|i| i as f64)))
                .filter(|c| *c > 0.0);
            if let Some(cpm) = b.get("calls_per_minute").and_then(Item::as_table_like) {
                for (k, v) in cpm.iter() {
                    if let Some(n) = v.as_integer().filter(|n| *n > 0) {
                        s.calls_per_minute.insert(k.to_owned(), n as u32);
                    }
                }
            }
        }
        s
    }

    /// Writes them into a settings document, keeping its other keys.
    pub fn to_doc(&self, doc: &mut DocumentMut, experiment: &str) {
        use toml_edit::{Table, value};
        if !doc.contains_key("experiments") {
            let mut t = Table::new();
            t.set_implicit(true);
            doc["experiments"] = Item::Table(t);
        }
        let exps = doc["experiments"].as_table_mut().expect("a table");
        if !exps.contains_key(experiment) {
            exps.insert(experiment, Item::Table(Table::new()));
        }
        let e = exps[experiment].as_table_mut().expect("a table");
        if !e.contains_key("llm") {
            e.insert("llm", Item::Table(Table::new()));
        }
        let t = e["llm"].as_table_mut().expect("a table");
        t["record"] = value(self.record);
        t["cache"] = value(self.cache);
        let mut b = Table::new();
        if let Some(n) = self.max_tokens {
            b["tokens"] = value(n as i64);
        }
        if let Some(c) = self.max_cost {
            b["cost"] = value(c);
        }
        if !self.calls_per_minute.is_empty() {
            let mut cpm = Table::new();
            for (k, v) in &self.calls_per_minute {
                cpm[k.as_str()] = value(*v as i64);
            }
            b["calls_per_minute"] = Item::Table(cpm);
        }
        if b.is_empty() {
            t.remove("budget");
        } else {
            t["budget"] = Item::Table(b);
        }
    }
}

/// The price table: `llm-prices.toml` in Logos's configuration folder, which the user edits.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Prices {
    pub currency: String,
    /// Per million tokens.
    pub entries: Vec<Price>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Price {
    pub provider: String,
    /// A model name; `*` matches any characters.
    pub model: String,
    pub input: f64,
    pub output: f64,
}

/// What a new price table holds: no prices, since they change; the user adds their own.
pub const PRICES_TEMPLATE: &str = "\
# Prices Logos uses to estimate the cost of language model calls, per million tokens.
# Logos ships no prices, because they change: add the ones on your provider's price page.
# Estimates only; they are not your bill. In `model`, * matches any characters, and the
# first entry that matches is used.
currency = \"USD\"

# [[price]]
# provider = \"anthropic\"      # anthropic, openai, google or ollama
# model = \"claude-sonnet-4*\"
# input = 0.0                 # per million input tokens
# output = 0.0                # per million output tokens
";

impl Prices {
    /// Reads the table, writing the template first if there is none.
    pub fn load(path: &Path) -> Prices {
        if !path.exists() {
            if let Some(dir) = path.parent() {
                let _ = std::fs::create_dir_all(dir);
            }
            let _ = std::fs::write(path, PRICES_TEMPLATE);
        }
        std::fs::read_to_string(path)
            .ok()
            .map(|t| Prices::parse(&t))
            .unwrap_or_default()
    }

    pub fn parse(text: &str) -> Prices {
        let Ok(doc) = text.parse::<DocumentMut>() else {
            return Prices::default();
        };
        let currency = doc
            .get("currency")
            .and_then(Item::as_str)
            .unwrap_or("USD")
            .to_owned();
        let mut entries = Vec::new();
        if let Some(a) = doc.get("price").and_then(Item::as_array_of_tables) {
            for t in a.iter() {
                let num = |k: &str| {
                    t.get(k)
                        .and_then(|v| v.as_float().or_else(|| v.as_integer().map(|i| i as f64)))
                };
                let (Some(provider), Some(model), Some(input), Some(output)) = (
                    t.get("provider").and_then(Item::as_str),
                    t.get("model").and_then(Item::as_str),
                    num("input"),
                    num("output"),
                ) else {
                    continue;
                };
                entries.push(Price {
                    provider: provider.to_owned(),
                    model: model.to_owned(),
                    input,
                    output,
                });
            }
        }
        Prices { currency, entries }
    }

    /// The estimated cost of a call, or `None` when the table has no price for its model.
    pub fn cost(&self, call: &CallRecord) -> Option<f64> {
        let model = call.model.as_deref()?;
        let p = self
            .entries
            .iter()
            .find(|p| p.provider == call.provider.as_str() && glob(&p.model, model))?;
        Some(
            (call.tokens.input.unwrap_or(0) as f64 * p.input
                + call.tokens.output.unwrap_or(0) as f64 * p.output)
                / 1_000_000.0,
        )
    }
}

/// `*` matches any characters; everything else matches itself.
fn glob(pattern: &str, text: &str) -> bool {
    let parts: Vec<&str> = pattern.split('*').collect();
    if parts.len() == 1 {
        return pattern == text;
    }
    let mut rest = text;
    for (i, part) in parts.iter().enumerate() {
        if i == 0 {
            let Some(r) = rest.strip_prefix(part) else {
                return false;
            };
            rest = r;
        } else if i == parts.len() - 1 {
            return rest.ends_with(part);
        } else {
            let Some(at) = rest.find(part) else {
                return false;
            };
            rest = &rest[at + part.len()..];
        }
    }
    true
}

/// What an experiment has used so far.
#[derive(Debug, Clone, Default, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Usage {
    pub calls: u64,
    pub input_tokens: u64,
    pub output_tokens: u64,
    pub cost: f64,
    /// Calls with no price in the table, whose cost isn't in `cost`.
    pub unpriced_calls: u64,
    pub cached_calls: u64,
}

/// Told every call with the experiment's usage so far.
pub type OnCall = Box<dyn Fn(&CallRecord, &Usage) + Send + Sync>;

/// An experiment's limits and cache, shared by its workers' proxies.
pub struct Controls {
    settings: LlmSettings,
    prices: Prices,
    used: Mutex<Usage>,
    recent: Mutex<HashMap<Provider, VecDeque<Instant>>>,
    cache: Mutex<HashMap<String, CallRecord>>,
    /// Told every call, for a live call log or status bar.
    on_call: Option<OnCall>,
}

impl Controls {
    pub fn new(settings: LlmSettings, prices: Prices, on_call: Option<OnCall>) -> Controls {
        Controls {
            settings,
            prices,
            used: Mutex::new(Usage::default()),
            recent: Mutex::new(HashMap::new()),
            cache: Mutex::new(HashMap::new()),
            on_call,
        }
    }

    pub fn settings(&self) -> &LlmSettings {
        &self.settings
    }

    pub fn usage(&self) -> Usage {
        self.used.lock().unwrap().clone()
    }

    pub fn currency(&self) -> &str {
        &self.prices.currency
    }

    pub fn cost(&self, call: &CallRecord) -> Option<f64> {
        self.prices.cost(call)
    }

    /// Why no further run may start, if a limit is reached.
    pub fn exhausted(&self) -> Option<String> {
        let u = self.used.lock().unwrap();
        let tokens = u.input_tokens + u.output_tokens;
        if let Some(max) = self.settings.max_tokens
            && tokens >= max
        {
            return Some(format!(
                "the token budget of {max} is used up ({tokens} tokens)"
            ));
        }
        if let Some(max) = self.settings.max_cost
            && u.cost >= max
        {
            return Some(format!(
                "the cost budget of {max:.2} {} is used up (estimated {:.2})",
                self.prices.currency, u.cost
            ));
        }
        None
    }

    fn key(method: &str, path: &str, request: &Value) -> String {
        format!("{method} {path} {request}")
    }
}

impl Hooks for Controls {
    fn before_forward(&self, provider: Provider) -> Result<(), String> {
        let Some(&limit) = self.settings.calls_per_minute.get(provider.as_str()) else {
            return Ok(());
        };
        let minute = Duration::from_secs(60);
        loop {
            let wait = {
                let mut recent = self.recent.lock().unwrap();
                let q = recent.entry(provider).or_default();
                let now = Instant::now();
                while q.front().is_some_and(|t| now.duration_since(*t) >= minute) {
                    q.pop_front();
                }
                if (q.len() as u32) < limit {
                    q.push_back(now);
                    return Ok(());
                }
                minute - now.duration_since(*q.front().expect("not empty"))
            };
            std::thread::sleep(wait.min(Duration::from_secs(1)));
        }
    }

    fn cached(&self, method: &str, path: &str, request: &Value) -> Option<CallRecord> {
        if !self.settings.cache {
            return None;
        }
        self.cache
            .lock()
            .unwrap()
            .get(&Controls::key(method, path, request))
            .cloned()
    }

    fn after_call(&self, call: &CallRecord) {
        let usage = {
            let mut u = self.used.lock().unwrap();
            u.calls += 1;
            if call.cached {
                u.cached_calls += 1;
            } else if !call.replayed {
                u.input_tokens += call.tokens.input.unwrap_or(0);
                u.output_tokens += call.tokens.output.unwrap_or(0);
                match self.prices.cost(call) {
                    Some(c) => u.cost += c,
                    None if call.error.is_none() => u.unpriced_calls += 1,
                    None => {}
                }
            }
            u.clone()
        };
        if self.settings.cache
            && !call.cached
            && call.error.is_none()
            && (200..300).contains(&call.status)
        {
            self.cache
                .lock()
                .unwrap()
                .entry(Controls::key(&call.method, &call.path, &call.request))
                .or_insert_with(|| call.clone());
        }
        if let Some(f) = &self.on_call {
            f(call, &usage);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn settings_round_trip() {
        let mut doc: DocumentMut = "format = 1\n[experiments.N3]\nworkers = 4\n"
            .parse()
            .unwrap();
        assert_eq!(LlmSettings::from_doc(&doc, "N3"), LlmSettings::default());
        let s = LlmSettings {
            record: true,
            cache: true,
            max_tokens: Some(1000),
            max_cost: Some(2.5),
            calls_per_minute: [("anthropic".to_owned(), 50)].into(),
        };
        s.to_doc(&mut doc, "N3");
        let text = doc.to_string();
        assert!(text.contains("workers = 4"), "{text}");
        let back: DocumentMut = text.parse().unwrap();
        assert_eq!(LlmSettings::from_doc(&back, "N3"), s);
        assert!(s.needs_proxy());
    }

    #[test]
    fn prices_and_globs() {
        assert!(glob("claude-sonnet-4*", "claude-sonnet-4-6"));
        assert!(glob("*mini*", "gpt-4o-mini-2024"));
        assert!(!glob("gpt-4o", "gpt-4o-mini"));
        let p = Prices::parse(
            "currency = \"EUR\"\n[[price]]\nprovider = \"anthropic\"\nmodel = \"claude-*\"\ninput = 3\noutput = 15.0\n",
        );
        assert_eq!(p.currency, "EUR");
        let mut c: CallRecord = serde_json::from_value(serde_json::json!({
            "run": 1, "seq": 1, "provider": "anthropic", "started": "", "elapsedMs": 0.0,
            "method": "POST", "path": "/v1/messages", "upstream": "", "request": {}, "status": 200,
            "response": "", "model": "claude-sonnet-4-6", "tokens": {"input": 1000000, "output": 100000}
        }))
        .unwrap();
        assert_eq!(p.cost(&c), Some(3.0 + 1.5));
        c.model = Some("gpt-4o".into());
        assert_eq!(p.cost(&c), None);
        assert!(Prices::parse(PRICES_TEMPLATE).entries.is_empty());
    }

    #[test]
    fn budgets_count_and_stop() {
        let s = LlmSettings {
            record: true,
            max_tokens: Some(100),
            ..LlmSettings::default()
        };
        let c = Controls::new(s, Prices::default(), None);
        let mut call: CallRecord = serde_json::from_value(serde_json::json!({
            "run": 1, "seq": 1, "provider": "openai", "started": "", "elapsedMs": 0.0,
            "method": "POST", "path": "/chat/completions", "upstream": "", "request": {"a": 1},
            "status": 200, "response": "", "tokens": {"input": 40, "output": 20}
        }))
        .unwrap();
        c.after_call(&call);
        assert!(c.exhausted().is_none());
        c.after_call(&call);
        assert!(c.exhausted().unwrap().contains("token budget of 100"));
        assert_eq!(c.usage().unpriced_calls, 2);
        // Replayed and cached calls cost nothing.
        call.replayed = true;
        c.after_call(&call);
        assert_eq!(c.usage().input_tokens, 80);
    }

    #[test]
    fn caches_identical_requests_when_on() {
        let call: CallRecord = serde_json::from_value(serde_json::json!({
            "run": 1, "seq": 1, "provider": "openai", "started": "", "elapsedMs": 0.0,
            "method": "POST", "path": "/chat/completions", "upstream": "", "request": {"a": 1},
            "status": 200, "response": "{}"
        }))
        .unwrap();
        let off = Controls::new(LlmSettings::default(), Prices::default(), None);
        off.after_call(&call);
        assert!(
            off.cached("POST", "/chat/completions", &serde_json::json!({"a": 1}))
                .is_none()
        );
        let on = Controls::new(
            LlmSettings {
                cache: true,
                ..LlmSettings::default()
            },
            Prices::default(),
            None,
        );
        on.after_call(&call);
        assert!(
            on.cached("POST", "/chat/completions", &serde_json::json!({"a": 1}))
                .is_some()
        );
        assert!(
            on.cached("POST", "/chat/completions", &serde_json::json!({"a": 2}))
                .is_none()
        );
    }

    #[test]
    fn calls_per_minute_admit_up_to_the_limit() {
        let c = Controls::new(
            LlmSettings {
                calls_per_minute: [("openai".to_owned(), 2)].into(),
                ..LlmSettings::default()
            },
            Prices::default(),
            None,
        );
        let t = Instant::now();
        c.before_forward(Provider::Openai).unwrap();
        c.before_forward(Provider::Openai).unwrap();
        c.before_forward(Provider::Anthropic).unwrap();
        assert!(t.elapsed() < Duration::from_secs(1));
        assert_eq!(c.recent.lock().unwrap()[&Provider::Openai].len(), 2);
    }
}

//! A configuration: the settings a configuration file or `llm:set-*` gives, and what they
//! mean for the provider, model, address and key.

use super::*;

/// One configuration: the global one, or a profile's. The values are the configuration file's
/// `key=value` lines (and what the setters add), in the order they were set, as `llm:config`
/// shows them.
#[derive(Debug, Clone)]
pub(super) struct Settings {
    pub(super) values: Vec<(String, String)>,
    pub(super) thinking: bool,
    pub(super) effort: Option<String>,
    pub(super) budget: Option<f64>,
}

impl Settings {
    /// The configuration before any is loaded (NetLogo 7.0.4: `llm:config` shows these).
    pub(super) fn unconfigured() -> Settings {
        Settings {
            values: [
                ("provider", "openai"),
                ("max_tokens", "1000"),
                ("temperature", "0.7"),
                ("model", default_model(Provider::Openai)),
                ("timeout_seconds", "30"),
            ]
            .into_iter()
            .map(|(k, v)| (k.to_owned(), v.to_owned()))
            .collect(),
            thinking: false,
            effort: None,
            budget: None,
        }
    }

    pub(super) fn get(&self, key: &str) -> Option<&str> {
        self.values
            .iter()
            .find(|(k, _)| k == key)
            .map(|(_, v)| v.as_str())
    }

    pub(super) fn set(&mut self, key: &str, value: &str) {
        match self.values.iter_mut().find(|(k, _)| k == key) {
            Some((_, v)) => *v = value.to_owned(),
            None => self.values.push((key.to_owned(), value.to_owned())),
        }
    }

    /// The provider, which the configuration names or OpenAI.
    pub(super) fn provider(&self) -> std::result::Result<Provider, String> {
        let name = self.get("provider").unwrap_or("openai");
        Provider::from_name(name).ok_or_else(|| {
            format!(
                "Unknown provider '{name}' in config. Supported: {}",
                PROVIDERS.map(Provider::name).join(", ")
            )
        })
    }

    pub(super) fn model(&self, p: Provider) -> String {
        self.get("model")
            .filter(|m| !m.trim().is_empty())
            .map_or_else(|| default_model(p).to_owned(), str::to_owned)
    }

    pub(super) fn number(&self, key: &str) -> Option<f64> {
        self.get(key).and_then(|v| v.trim().parse::<f64>().ok())
    }

    pub(super) fn base_url(&self, p: Provider) -> String {
        self.get(&format!("{}_base_url", p.name()))
            .or_else(|| self.get("base_url"))
            .filter(|u| !u.trim().is_empty())
            .unwrap_or(p.default_base_url())
            .trim()
            .trim_end_matches('/')
            .to_owned()
    }

    /// The key the configuration gives the provider.
    pub(super) fn key(&self, p: Provider) -> Option<String> {
        self.get(&format!("{}_api_key", p.name()))
            .or_else(|| self.get("api_key"))
            .map(str::trim)
            .filter(|k| !k.is_empty())
            .map(str::to_owned)
    }

    /// `llm:config`: every value, keys masked to their first and last four characters and
    /// values of keys the extension doesn't know hidden.
    pub(super) fn summary(&self) -> String {
        const SHOWN: &[&str] = &[
            "provider",
            "model",
            "temperature",
            "max_tokens",
            "timeout_seconds",
            "retry_max_retries",
            "retry_max_elapsed_seconds",
            "max_concurrent_requests",
            "min_request_interval_ms",
            "base_url",
            "embedding_model",
        ];
        self.values
            .iter()
            .map(|(k, v)| {
                let shown = if k.ends_with("api_key") {
                    mask(v)
                } else if SHOWN.contains(&k.as_str()) || k.ends_with("_base_url") {
                    v.clone()
                } else {
                    "***".to_owned()
                };
                format!("{k}={shown}")
            })
            .collect::<Vec<_>>()
            .join(", ")
    }
}

pub(super) fn mask(key: &str) -> String {
    let chars: Vec<char> = key.chars().collect();
    if chars.len() <= 8 {
        return "****".to_owned();
    }
    let head: String = chars[..4].iter().collect();
    let tail: String = chars[chars.len() - 4..].iter().collect();
    format!("{head}...{tail}")
}

/// Reads a configuration file: `key=value` lines, `#` comments and blank lines skipped.
pub(super) fn parse_config(text: &str) -> Vec<(String, String)> {
    let mut out: Vec<(String, String)> = Vec::new();
    for line in text.lines() {
        let line = line.trim();
        if line.is_empty() || line.starts_with('#') {
            continue;
        }
        if let Some((k, v)) = line.split_once('=') {
            let (k, v) = (k.trim().to_owned(), v.trim().to_owned());
            match out.iter_mut().find(|(key, _)| *key == k) {
                Some((_, old)) => *old = v,
                None => out.push((k, v)),
            }
        }
    }
    out
}

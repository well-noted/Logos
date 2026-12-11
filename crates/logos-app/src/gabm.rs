//! Language model calls of models running in the app: a
//! recording proxy in front of the app's NetLogo process. NetLogo and Python get placeholder
//! keys; the proxy puts the real key from the credential store into calls to that key's own
//! provider only. Each call is stored with the model that last started a command or run, in
//! `results/interactive-<start>/llm/` next to it, and counted for the status bar.

use std::path::PathBuf;
use std::sync::{Arc, Mutex, Weak};

use logos_llm::{
    CallRecord, Hooks, KeySource, Mode, Options, Prices, Proxy, Secrets, Store, Upstreams, Usage,
};
use serde_json::json;

use crate::session::Emit;
use crate::state::Core;

/// The key names models may use: every provider's default and those set in the provider
/// settings.
pub(crate) fn key_names(core: &Core) -> Vec<String> {
    let mut names: Vec<String> = [
        "ANTHROPIC_API_KEY",
        "OPENAI_API_KEY",
        "JEV_API_KEY",
        "MICROSOFT_FOUNDRY_KEY",
        "GOOGLE_API_KEY",
        "GEMINI_API_KEY",
    ]
    .iter()
    .map(|s| s.to_string())
    .collect();
    for p in core.settings.lock().unwrap().ai().providers {
        if let Some(k) = p.key_name()
            && !names.contains(&k)
        {
            names.push(k);
        }
    }
    names
}

/// Scheme and host of an address.
fn origin(address: &str) -> String {
    let a = address.trim().trim_end_matches('/');
    match a.split_once("://") {
        Some((scheme, rest)) => format!("{scheme}://{}", rest.split('/').next().unwrap_or("")),
        None => a.to_owned(),
    }
}

/// The real keys, from the credential store (user scope) or the environment, for their own
/// providers' addresses: the provider's own, or the endpoint set for it in Logos's settings.
struct AppKeys {
    core: Weak<Core>,
}

impl KeySource for AppKeys {
    fn key(&self, name: &str, upstream: &str) -> Option<String> {
        let core = self.core.upgrade()?;
        let mut allowed: Vec<String> = match name {
            "ANTHROPIC_API_KEY" => vec!["https://api.anthropic.com".into()],
            "OPENAI_API_KEY" => vec!["https://api.openai.com".into()],
            "JEV_API_KEY" => vec!["https://api.typesafe.ai".into()],
            "GOOGLE_API_KEY" | "GEMINI_API_KEY" => {
                vec!["https://generativelanguage.googleapis.com".into()]
            }
            _ => Vec::new(),
        };
        for p in core.settings.lock().unwrap().ai().providers {
            if p.key_name().as_deref() == Some(name)
                && let Some(e) = p.endpoint.as_deref().filter(|e| !e.trim().is_empty())
            {
                allowed.push(origin(e));
            }
        }
        if !allowed.iter().any(|a| a.eq_ignore_ascii_case(upstream)) {
            return None;
        }
        let passphrase = core.passphrase.lock().unwrap().clone();
        // A locked or missing credential store still leaves the environment's values.
        let store = crate::workspace::project::open_store(passphrase.as_deref())
            .unwrap_or_else(|_| Box::new(logos_secrets::MemoryStore::default()));
        logos_secrets::resolve(store.as_ref(), None, &[name.to_owned()])
            .ok()?
            .remove(name)
            .map(|(v, _)| v.reveal().to_owned())
    }
}

/// Stores each call with its model and counts it for the status bar.
struct Interactive {
    owner: Arc<Mutex<Option<PathBuf>>>,
    folder: String,
    prices: Prices,
    usage: Mutex<Usage>,
    emit: Emit,
}

impl Hooks for Interactive {
    fn after_call(&self, call: &CallRecord) {
        let usage = {
            let mut u = self.usage.lock().unwrap();
            u.calls += 1;
            u.input_tokens += call.tokens.input.unwrap_or(0);
            u.output_tokens += call.tokens.output.unwrap_or(0);
            match self.prices.cost(call) {
                Some(c) => u.cost += c,
                None if call.error.is_none() => u.unpriced_calls += 1,
                None => {}
            }
            u.clone()
        };
        let owner = self.owner.lock().unwrap().clone();
        let dir = owner
            .as_ref()
            .and_then(|m| m.parent())
            .map(|d| d.join("results").join(&self.folder));
        if let Some(dir) = &dir {
            let _ = Store::new(dir).append(1, std::slice::from_ref(call));
        }
        (self.emit)(
            "llm-call",
            json!({ "study": 0, "run": call.run, "provider": call.provider, "model": call.model,
                    "tokens": call.tokens, "cost": self.prices.cost(call), "usage": usage,
                    "currency": self.prices.currency, "dir": dir }),
        );
    }
}

/// Starts the proxy for the app's NetLogo process; returns it and the environment the process
/// gets. `None` while GABM features are off.
pub fn start(
    core: &Arc<Core>,
    owner: Arc<Mutex<Option<PathBuf>>>,
) -> Option<(Proxy, Vec<(String, String)>)> {
    if !core.settings.lock().unwrap().ai().gabm_features {
        return None;
    }
    let prices = logos_secrets::config_dir()
        .map(|d| Prices::load(&d.join("llm-prices.toml")))
        .unwrap_or_default();
    let mut upstreams = Upstreams::default();
    for p in core.settings.lock().unwrap().ai().providers {
        if p.kind == logos_capabilities::ProviderKind::MicrosoftDecision
            && let Some(e) = p.endpoint.filter(|e| !e.trim().is_empty())
        {
            upstreams.microsoft = e.trim_end_matches('/').to_owned();
        }
    }
    let names = key_names(core);
    let proxy = Proxy::start(Options {
        mode: Mode::Record,
        upstreams,
        secrets: Secrets::default(),
        hooks: Some(Arc::new(Interactive {
            owner,
            folder: format!(
                "interactive-{}",
                chrono::Local::now().format("%Y%m%d-%H%M%S")
            ),
            prices,
            usage: Mutex::new(Usage::default()),
            emit: core.emit.clone(),
        })),
        keys: Some(Arc::new(AppKeys {
            core: Arc::downgrade(core),
        })),
    })
    .ok()?;
    proxy.store_through_hooks_only();
    let mut env = proxy.env();
    env.extend(logos_llm::placeholder_env(&names));
    // The tag helper on Python's path.
    if let Some(dir) = logos_secrets::config_dir().map(|d| d.join("python"))
        && let Ok(path) = logos_llm::helper_path(&dir, None)
    {
        env.push(("PYTHONPATH".into(), path));
    }
    Some((proxy, env))
}

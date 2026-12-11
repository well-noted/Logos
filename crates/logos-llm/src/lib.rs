//! Recording, replay and budgets for models that call language models.
//!
//! A run's calls go through a proxy on `127.0.0.1` ([`proxy`]), which records each one
//! ([`record`]) with what its provider's format says ([`provider`]), keeps secrets out
//! ([`redact`]), and in replay answers from the recording.

pub mod agreement;
pub mod bridge;
pub mod controls;
pub mod counts;
pub mod http;
pub mod provider;
pub mod proxy;
pub mod record;
pub mod redact;
#[cfg(feature = "stand-in")]
pub mod standin;

pub use controls::{Controls, LlmSettings, Prices, Usage};
pub use counts::{Counter, RunUsage, Tally, USAGE_FILE};
pub use proxy::{
    Abandoned, Hooks, KEY_PLACEHOLDER, KeySource, Mismatch, Mode, Options, Proxy, RunCalls,
    Upstreams, placeholder_env,
};
pub use record::{CallRecord, Provider, Reasoning, ReasoningStatus, Store, Tokens};
pub use redact::Secrets;

/// The header that tags a call with its agent and step: `X-Logos-Tag: agent=3; step=12`.
/// The proxy removes it before forwarding.
pub const TAG_HEADER: &str = "x-logos-tag";

/// The Python helper that tags calls, `logos_tag.py`.
pub const TAG_HELPER: &str = include_str!("../python/logos_tag.py");

/// Writes `logos_tag.py` into `dir` and returns the `PYTHONPATH` that puts it first, keeping
/// the path the run would otherwise have (`existing`, or this process's).
pub fn helper_path(dir: &std::path::Path, existing: Option<&str>) -> std::io::Result<String> {
    std::fs::create_dir_all(dir)?;
    let file = dir.join("logos_tag.py");
    if std::fs::read_to_string(&file).ok().as_deref() != Some(TAG_HELPER) {
        std::fs::write(&file, TAG_HELPER)?;
    }
    let sep = if cfg!(windows) { ";" } else { ":" };
    let rest = existing
        .map(str::to_owned)
        .or_else(|| std::env::var("PYTHONPATH").ok())
        .filter(|p| !p.is_empty());
    Ok(match rest {
        Some(r) => format!("{}{sep}{r}", dir.display()),
        None => dir.display().to_string(),
    })
}

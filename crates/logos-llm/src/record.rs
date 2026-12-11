//! What is stored for each call, and the call store: one
//! JSON Lines file per run in the results folder's `llm` folder.

use std::collections::BTreeMap;
use std::io::{BufRead, Write};
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};
use serde_json::Value;

/// The folder in a results folder that holds the recorded calls.
pub const LLM_DIR: &str = "llm";

/// Who a call went to, recognized from its path.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, PartialOrd, Ord)]
#[serde(rename_all = "lowercase")]
pub enum Provider {
    /// Anthropic's Messages API.
    Anthropic,
    /// OpenAI's API, or an endpoint compatible with it (Ollama's `/v1` included).
    Openai,
    /// Google's Gemini API.
    Google,
    /// Ollama's own API (`/api/chat`, `/api/generate`).
    Ollama,
    /// TypeSafe AI's Jev decision API (`/v1/systemone`).
    Typesafe,
    /// Microsoft-Decision-1 in Microsoft Foundry.
    Microsoft,
    /// Perplexity's decision API (`/v1/decisions` at api.perplexity.ai): the path is OpenAI's,
    /// the request is Jev's (`state` and a `questions` object).
    Perplexity,
}

impl Provider {
    pub fn as_str(self) -> &'static str {
        match self {
            Provider::Anthropic => "anthropic",
            Provider::Openai => "openai",
            Provider::Google => "google",
            Provider::Ollama => "ollama",
            Provider::Typesafe => "typesafe",
            Provider::Microsoft => "microsoft",
            Provider::Perplexity => "perplexity",
        }
    }
}

/// Whether the model's reasoning is in the record, so an analysis never takes a
/// missing trace for an empty one.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum ReasoningStatus {
    /// The provider returned the reasoning; it is in `reasoning.text`.
    Returned,
    /// The provider returned a summary of the reasoning, not the reasoning itself.
    SummarizedByProvider,
    /// The provider returned the reasoning redacted or encrypted.
    RedactedOrEncrypted,
    /// No reasoning came back: the model doesn't reason, it wasn't asked to, or the provider
    /// keeps it hidden.
    NotProvided,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Reasoning {
    pub status: ReasoningStatus,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub text: Option<String>,
}

impl Default for Reasoning {
    fn default() -> Self {
        Reasoning {
            status: ReasoningStatus::NotProvided,
            text: None,
        }
    }
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Tokens {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub input: Option<u64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub output: Option<u64>,
    /// Reasoning tokens, when the provider counts them separately (they are usually also in
    /// `output`).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub reasoning: Option<u64>,
}

impl Tokens {
    pub fn total(&self) -> u64 {
        self.input.unwrap_or(0) + self.output.unwrap_or(0)
    }
}

/// One piece of a streamed response, as it arrived.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Chunk {
    /// Milliseconds after the request was sent.
    pub ms: f64,
    pub data: String,
}

/// One recorded call. Authentication is never stored.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CallRecord {
    /// The run that made the call; 0 for calls outside any run (pre- and post-experiment
    /// commands).
    pub run: u64,
    /// Its position among the run's calls, from 1.
    pub seq: u64,
    pub provider: Provider,
    /// Local time with offset, RFC 3339.
    pub started: String,
    pub elapsed_ms: f64,
    pub method: String,
    /// The path and query as the provider received them, with keys in the query removed.
    pub path: String,
    /// Where it went: the provider's address without path.
    pub upstream: String,
    /// The request body: JSON when it was JSON, otherwise text.
    pub request: Value,
    /// The request headers that say something about the call; authentication and the
    /// connection's own headers are left out.
    #[serde(default)]
    pub request_headers: BTreeMap<String, String>,
    pub status: u16,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub content_type: Option<String>,
    /// The response body as text, exactly as received (for a stream, all chunks joined).
    pub response: String,
    /// For a streamed response, the chunks with their arrival times.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub stream: Option<Vec<Chunk>>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub model: Option<String>,
    /// Request settings other than the prompt (temperature, token limits, thinking, ...).
    #[serde(default)]
    pub settings: BTreeMap<String, Value>,
    /// The response's text, assembled from a stream when streamed.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub text: Option<String>,
    #[serde(default)]
    pub tokens: Tokens,
    #[serde(default)]
    pub reasoning: Reasoning,
    /// From the `X-Logos-Tag` header.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub agent: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub step: Option<String>,
    /// Answered from the experiment's cache instead of the provider.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub cached: bool,
    /// Answered from a recording (replay).
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub replayed: bool,
    /// The provider couldn't be reached, or the proxy refused the call.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub error: Option<String>,
}

impl CallRecord {
    /// Whether `other` is the same request: method, path and body (not headers, which carry
    /// library versions and retry counts).
    pub fn same_request(&self, method: &str, path: &str, request: &Value) -> bool {
        self.method == method && self.path == path && self.request == *request
    }
}

/// The calls of one results folder.
pub struct Store {
    dir: PathBuf,
}

impl Store {
    pub fn new(results_dir: &Path) -> Store {
        Store {
            dir: results_dir.join(LLM_DIR),
        }
    }

    pub fn dir(&self) -> &Path {
        &self.dir
    }

    fn file(&self, run: u64) -> PathBuf {
        if run == 0 {
            self.dir.join("outside-runs.jsonl")
        } else {
            self.dir.join(format!("run-{run:06}.jsonl"))
        }
    }

    /// Writes a run's calls, replacing any earlier file for it.
    pub fn save(&self, run: u64, calls: &[CallRecord]) -> std::io::Result<()> {
        std::fs::create_dir_all(&self.dir)?;
        let path = self.file(run);
        let tmp = path.with_extension("jsonl.tmp");
        let mut f = std::io::BufWriter::new(std::fs::File::create(&tmp)?);
        for c in calls {
            serde_json::to_writer(&mut f, c)?;
            f.write_all(b"\n")?;
        }
        f.flush()?;
        drop(f);
        std::fs::rename(tmp, path)
    }

    /// Adds calls to a run's file, as they happen (interactive runs in the app).
    pub fn append(&self, run: u64, calls: &[CallRecord]) -> std::io::Result<()> {
        std::fs::create_dir_all(&self.dir)?;
        let mut f = std::fs::OpenOptions::new()
            .create(true)
            .append(true)
            .open(self.file(run))?;
        for c in calls {
            serde_json::to_writer(&mut f, c)?;
            f.write_all(b"\n")?;
        }
        Ok(())
    }

    /// Adds calls made outside any run.
    pub fn append_outside(&self, calls: &[CallRecord]) -> std::io::Result<()> {
        if calls.is_empty() {
            return Ok(());
        }
        std::fs::create_dir_all(&self.dir)?;
        let mut f = std::fs::OpenOptions::new()
            .create(true)
            .append(true)
            .open(self.file(0))?;
        for c in calls {
            serde_json::to_writer(&mut f, c)?;
            f.write_all(b"\n")?;
        }
        Ok(())
    }

    /// Notes the calls whose client gave up before any answer reached it, in
    /// `abandoned-calls.jsonl`. They are not part of any run's numbered calls, and replay
    /// never reads this file; it only shows where a client's wait was lost.
    pub fn append_abandoned(&self, calls: &[crate::proxy::Abandoned]) -> std::io::Result<()> {
        if calls.is_empty() {
            return Ok(());
        }
        std::fs::create_dir_all(&self.dir)?;
        let mut f = std::fs::OpenOptions::new()
            .create(true)
            .append(true)
            .open(self.dir.join("abandoned-calls.jsonl"))?;
        for c in calls {
            serde_json::to_writer(&mut f, c)?;
            f.write_all(
                b"
",
            )?;
        }
        Ok(())
    }

    /// A run's calls, in order; empty if none were recorded.
    pub fn load(&self, run: u64) -> std::io::Result<Vec<CallRecord>> {
        let path = self.file(run);
        let f = match std::fs::File::open(&path) {
            Ok(f) => f,
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(Vec::new()),
            Err(e) => return Err(e),
        };
        let mut out = Vec::new();
        for line in std::io::BufReader::new(f).lines() {
            let line = line?;
            if line.trim().is_empty() {
                continue;
            }
            out.push(serde_json::from_str(&line).map_err(|e| {
                std::io::Error::new(
                    std::io::ErrorKind::InvalidData,
                    format!("{}: {e}", path.display()),
                )
            })?);
        }
        Ok(out)
    }

    /// Every run with recorded calls, in order (0 for calls outside runs).
    pub fn runs(&self) -> Vec<u64> {
        let Ok(d) = std::fs::read_dir(&self.dir) else {
            return Vec::new();
        };
        let mut runs: Vec<u64> = d
            .filter_map(Result::ok)
            .filter_map(|e| {
                let name = e.file_name().to_string_lossy().into_owned();
                if name == "outside-runs.jsonl" {
                    return Some(0);
                }
                name.strip_prefix("run-")?
                    .strip_suffix(".jsonl")?
                    .parse()
                    .ok()
            })
            .collect();
        runs.sort_unstable();
        runs
    }
}

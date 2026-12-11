//! The `llm` extension's primitives: NetLogo's LLM extension 1.1.0 (BSD-3-Clause),
//! which NetLogo 7.0.4 doesn't ship, reimplemented so a model written with it runs here and its
//! calls go through Logos's recording proxy: recorded, replayed and budgeted
//! like the calls of Logos's own LLM bridge.
//!
//! What each primitive does is the extension's documentation (`docs/API-REFERENCE.md`,
//! `docs/CONFIGURATION.md`, `docs/PROVIDER-GUIDE.md`) and what NetLogo 7.0.4 with the extension
//! installed does, watched against a fake provider that logs what it is sent: the requests'
//! bodies, the history kept, the usage counted and the messages (the extension's notes list
//! the differences). No code is taken from the extension.
//!
//! - **Where calls go.** A provider's own address, or the base URL a configuration file gives,
//!   as in NetLogo. When the host gives the model a recording proxy (`LOGOS_LLM_PROXY` among the
//!   variables it gives the model's outside programs, [`super::PythonSetting::env`], as a
//!   recorded run's worker gets), every call goes through it instead, by its `/forward/` route,
//!   tagged with the agent and the step.
//! - **Keys.** A key the host gives (Logos's credential store, or the project's secrets in
//!   `logos run`: `OPENAI_API_KEY` and the like) comes first, then the configuration file's or
//!   `llm:set-api-key`'s. Nothing is written into the model.
//! - **Order.** `llm:chat-all` and `llm:decide-all` send one request at a time, in the
//!   agentset's order, where NetLogo sends them together: a replay answers calls by their
//!   place in the run, so the order must not depend on timing. The results are the same.
//! - **Randomness.** The extension draws no random numbers for a model (NetLogo 7.0.4: the
//!   model's generator is where it was after `llm:chat-all`): `llm:decide` reports the
//!   provider's probabilities and its top answer, and drawing from them is the model's own
//!   code, with the model's generator.

use std::collections::{BTreeMap, HashMap};
use std::path::PathBuf;
use std::sync::Arc;
use std::time::Duration;

use crate::platform::Instant;

use crate::code::{Lambda, LambdaBody, Node};
use crate::dump::{dump, java_double};
use crate::eval::{Env, Error, Io, Machine, Result, UserAnswer, UserRequest};
use crate::value::{Agent, Closure, Value};

use super::Prim;

mod config;
mod embed;
mod json;
mod providers;
mod requests;
mod sending;
mod templates;

use config::{Settings, parse_config};
use json::{J, jnum, jobj, jstr, parse, schema, to_netlogo};
use providers::{
    LISTED, PROVIDERS, Provider, Wire, anthropic_temperature, catalog, default_model,
    openai_reasoning,
};
use requests::{
    Ask, CHOOSE_SYSTEM, Format, JSON_SYSTEM, Reply, Request, Spec, chat_request, content_text,
    decision_request, read_reply,
};
use sending::{
    Host, is_loopback, limit, listed, not_ready, ollama_reachable, origin_of, send, server_of,
};
use templates::{render, template_value, yaml};

/// An `llm:` primitive the engine runs.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LlmOp {
    LoadConfig,
    SetProvider,
    SetApiKey,
    SetModel,
    Chat,
    ChatAsync,
    ChatAll,
    ChatWithTemplate,
    ChatWithThinking,
    Choose,
    Decide,
    DecideAll,
    ChatWithSchema,
    ChatJson,
    Get,
    CompileError,
    SetThinking,
    SetReasoningEffort,
    SetThinkingBudget,
    Usage,
    UsageTotal,
    History,
    SetHistory,
    ClearHistory,
    LoadProfile,
    UseProfile,
    Profile,
    Profiles,
    Providers,
    ProvidersAll,
    ProviderStatus,
    ProviderHelp,
    ListModels,
    Active,
    Config,
    /// Logos's own: NetLogo's extension has no embeddings (`docs/llm-embeddings.md`).
    Embed,
    EmbedAll,
    SetEmbeddingModel,
    Cosine,
    Nearest,
}

const NAMES: &[(&str, LlmOp)] = &[
    ("llm:load-config", LlmOp::LoadConfig),
    ("llm:set-provider", LlmOp::SetProvider),
    ("llm:set-api-key", LlmOp::SetApiKey),
    ("llm:set-model", LlmOp::SetModel),
    ("llm:chat", LlmOp::Chat),
    ("llm:chat-async", LlmOp::ChatAsync),
    ("llm:chat-all", LlmOp::ChatAll),
    ("llm:chat-with-template", LlmOp::ChatWithTemplate),
    ("llm:chat-with-thinking", LlmOp::ChatWithThinking),
    ("llm:choose", LlmOp::Choose),
    ("llm:decide", LlmOp::Decide),
    ("llm:decide-all", LlmOp::DecideAll),
    ("llm:chat-with-schema", LlmOp::ChatWithSchema),
    ("llm:chat-json", LlmOp::ChatJson),
    ("llm:get", LlmOp::Get),
    ("llm:compile-error", LlmOp::CompileError),
    ("llm:set-thinking", LlmOp::SetThinking),
    ("llm:set-reasoning-effort", LlmOp::SetReasoningEffort),
    ("llm:set-thinking-budget", LlmOp::SetThinkingBudget),
    ("llm:usage", LlmOp::Usage),
    ("llm:usage-total", LlmOp::UsageTotal),
    ("llm:history", LlmOp::History),
    ("llm:set-history", LlmOp::SetHistory),
    ("llm:clear-history", LlmOp::ClearHistory),
    ("llm:load-profile", LlmOp::LoadProfile),
    ("llm:use-profile", LlmOp::UseProfile),
    ("llm:profile", LlmOp::Profile),
    ("llm:profiles", LlmOp::Profiles),
    ("llm:providers", LlmOp::Providers),
    ("llm:providers-all", LlmOp::ProvidersAll),
    ("llm:provider-status", LlmOp::ProviderStatus),
    ("llm:provider-help", LlmOp::ProviderHelp),
    ("llm:list-models", LlmOp::ListModels),
    ("llm:active", LlmOp::Active),
    ("llm:config", LlmOp::Config),
    ("llm:embed", LlmOp::Embed),
    ("llm:embed-all", LlmOp::EmbedAll),
    ("llm:set-embedding-model", LlmOp::SetEmbeddingModel),
    ("llm:cosine", LlmOp::Cosine),
    ("llm:nearest", LlmOp::Nearest),
];

impl LlmOp {
    /// The `llm:` primitive with this name (lower case), if the engine has it.
    pub fn from_name(name: &str) -> Option<LlmOp> {
        NAMES.iter().find(|(n, _)| *n == name).map(|(_, op)| *op)
    }

    pub fn name(self) -> &'static str {
        NAMES
            .iter()
            .find(|(_, op)| *op == self)
            .map(|(n, _)| *n)
            .expect("every op has a name")
    }
}

/// A call's failure under the primitive's own prefix ("LLM chat failed: ..."), except for the
/// messages the extension gives as they are: its own checks (`llm:...`) and the ones about a
/// provider that can't answer the call at all.
fn call_failed(prefix: &str, why: String) -> Error {
    failed(call_message(prefix, why))
}

fn call_message(prefix: &str, why: String) -> String {
    if why.starts_with("llm:")
        || why.starts_with("typesafe (Jev)")
        || why.starts_with("provider \"")
    {
        why
    } else {
        format!("{prefix}{why}")
    }
}

/// The extension's errors read "Extension exception: ...".
fn failed(message: impl Into<String>) -> Error {
    Error::runtime(format!("Extension exception: {}", message.into()))
}

// --- Usage ----------------------------------------------------------------------------------

/// Token accounting, for an agent or the run (`llm:usage`, `llm:usage-total`).
#[derive(Debug, Clone, Default, PartialEq)]
struct Usage {
    input: f64,
    output: f64,
    total: f64,
    reasoning: f64,
    cache_read: f64,
    cache_write: f64,
    /// Dollars, when a provider reports them (OpenRouter) or the extension knows the price
    /// (TypeSafe).
    cost: Option<f64>,
    latency_ms: f64,
    calls: f64,
}

impl Usage {
    fn add(&mut self, u: &Usage) {
        self.input += u.input;
        self.output += u.output;
        self.total += u.total;
        self.reasoning += u.reasoning;
        self.cache_read += u.cache_read;
        self.cache_write += u.cache_write;
        if let Some(c) = u.cost {
            self.cost = Some(self.cost.unwrap_or(0.0) + c);
        }
        self.latency_ms += u.latency_ms;
        self.calls += u.calls;
    }

    fn to_value(&self) -> Value {
        let n = Value::Number;
        let pairs = [
            ("input-tokens", n(self.input)),
            ("output-tokens", n(self.output)),
            ("total-tokens", n(self.total)),
            ("reasoning-tokens", n(self.reasoning)),
            ("cache-read-tokens", n(self.cache_read)),
            ("cache-write-tokens", n(self.cache_write)),
            ("cost", self.cost.map_or_else(|| Value::string(""), n)),
            ("latency-ms", n(self.latency_ms)),
            ("calls", n(self.calls)),
        ];
        list(
            pairs
                .into_iter()
                .map(|(k, v)| list(vec![Value::string(k), v]))
                .collect(),
        )
    }
}

fn list(items: Vec<Value>) -> Value {
    Value::List(items.into())
}

// --- State ----------------------------------------------------------------------------------

/// The extension's state for a model: the configurations, which agent uses which profile, and
/// each agent's conversation and usage. The configurations and profiles survive `clear-all`;
/// the rest doesn't (NetLogo 7.0.4 with the extension).
#[derive(Debug)]
pub(crate) struct Llm {
    global: Settings,
    /// By lower-case name.
    profiles: BTreeMap<String, Settings>,
    bound: HashMap<Agent, String>,
    history: HashMap<Agent, Vec<(String, Value)>>,
    usage: HashMap<Agent, Usage>,
    total: Usage,
    /// The protected-data gate, read from the model's folder at the first call.
    egress: Option<super::llm_egress::Egress>,
    /// Calls sent and tokens used since the model was opened: what the user's limits count
    /// (`LOGOS_LLM_MAX_CALLS`, `LOGOS_LLM_MAX_TOKENS`). `clear-all` doesn't reset them.
    calls_made: u64,
    tokens_used: u64,
    /// Servers (host and port) the user approved during this run.
    approved: Vec<String>,
}

impl Default for Llm {
    fn default() -> Llm {
        Llm {
            global: Settings::unconfigured(),
            profiles: BTreeMap::new(),
            bound: HashMap::new(),
            history: HashMap::new(),
            usage: HashMap::new(),
            total: Usage::default(),
            egress: None,
            calls_made: 0,
            tokens_used: 0,
            approved: Vec::new(),
        }
    }
}

impl Llm {
    /// The configuration the agent's calls use.
    fn settings(&self, agent: Agent) -> &Settings {
        self.bound
            .get(&agent)
            .and_then(|p| self.profiles.get(p))
            .unwrap_or(&self.global)
    }

    fn history_of(&self, agent: Agent) -> Vec<(String, Value)> {
        self.history.get(&agent).cloned().unwrap_or_default()
    }

    fn count(&mut self, agent: Agent, u: &Usage) {
        self.usage.entry(agent).or_default().add(u);
        self.total.add(u);
    }
}

impl Io {
    /// `clear-all` (`all`) or `clear-turtles`: the agents that are gone lose their
    /// conversations and profiles; `clear-all` also starts the usage again. The engine numbers
    /// turtles from 0 again after both, so a new turtle doesn't take an old one's.
    pub(crate) fn llm_cleared(&mut self, all: bool) {
        let Some(llm) = self.llm.as_deref_mut() else {
            return;
        };
        if all {
            llm.bound.clear();
            llm.history.clear();
            llm.usage.clear();
            llm.total = Usage::default();
        } else {
            let gone = |a: &Agent| matches!(a, Agent::Turtle(_) | Agent::Link(_));
            llm.bound.retain(|a, _| !gone(a));
            llm.history.retain(|a, _| !gone(a));
            llm.usage.retain(|a, _| !gone(a));
        }
    }
}

// --- The primitives -------------------------------------------------------------------------

/// What a chat primitive commits to the agent's history on success: the prompt as the model
/// gave it, then the reply.
struct Turn {
    user: String,
    assistant: String,
}

impl Machine<'_> {
    fn llm(&mut self) -> &mut Llm {
        self.io.llm.get_or_insert_with(Default::default)
    }

    /// The agent and step a call is tagged with: `agent=3; step=12`.
    fn llm_tag(&self, agent: Agent) -> String {
        let who = match agent {
            Agent::Observer => "observer".to_owned(),
            Agent::Turtle(w) => w.0.to_string(),
            other => dump(self.world, &agent_value(other), false)
                .trim_matches(|c| c == '(' || c == ')')
                .to_owned(),
        };
        match self.world.ticks() {
            Some(t) => format!("agent={who}; step={}", crate::dump::number(t)),
            None => format!("agent={who}"),
        }
    }

    /// A file the extension reads (a configuration or a template): beside the model first,
    /// then as given.
    fn llm_file(&self, name: &str) -> Option<PathBuf> {
        let beside = self.path(name);
        if beside.is_file() {
            return Some(beside);
        }
        let given = PathBuf::from(name);
        given.is_file().then_some(given)
    }

    /// Whether the model may send to the server `url` names. The user's list comes from the
    /// host (Settings in the app, `--allow-llm-host` on the command line); otherwise the app
    /// asks, and the answer is kept for the run (the app keeps it in Settings). Without a
    /// window the call fails and says how to allow the server.
    fn llm_consent(&mut self, p: Provider, url: &str) -> std::result::Result<(), String> {
        let server = server_of(url);
        let (replay, listed_by_host) = {
            let host = Host {
                env: &self.io.python.env,
            };
            (
                host.var("LOGOS_LLM_REPLAY").is_some(),
                host.var("LOGOS_LLM_ALLOW_HOSTS")
                    .is_some_and(|l| listed(l, &server)),
            )
        };
        if replay
            || listed_by_host
            || is_loopback(&origin_of(url))
            || self.llm().approved.contains(&server)
        {
            return Ok(());
        }
        let Some(dialog) = self.io.user_dialog.as_mut() else {
            return Err(format!(
                "This run has not approved sending to {server} ({}). Allow it with --allow-llm-host {server} on the command line; the Logos app asks instead.",
                p.title()
            ));
        };
        let what = format!(
            "This model wants to send text to {server} ({}).\n\nWhat goes: the prompt the model builds, the conversation so far, and anything the model read from a file into them (Logos can't tell which); and your {} key, if one is set.\n\nSend to {server}? Yes is remembered in your Settings, never in the model's folder.",
            p.title(),
            p.title()
        );
        match (dialog.0)(UserRequest::LlmServer(server.clone(), what)) {
            UserAnswer::YesOrNo(true) => {
                self.llm().approved.push(server);
                Ok(())
            }
            UserAnswer::Halt => Err("halted".into()),
            _ => Err(format!(
                "You did not approve sending to {server}, so the call was not sent. The model asks again the next time it calls."
            )),
        }
    }

    /// Sends one request for the agent with its configuration, and counts the reply's usage.
    fn llm_send(
        &mut self,
        agent: Agent,
        s: &Settings,
        p: Provider,
        req: Request,
    ) -> std::result::Result<Reply, String> {
        // Nothing leaves the computer that the protected-data rules keep out of a package.
        if let Some(dir) = self.io.model_dir.clone() {
            let egress = self
                .llm()
                .egress
                .get_or_insert_with(|| super::llm_egress::Egress::of(&dir));
            egress.check(&req.body)?;
        }
        // The user's consent to the server this call goes to, asked once per server and checked
        // at every send, so a model that changes its configuration while it runs can't send
        // anywhere the user didn't approve. A replay makes no call, and this computer is the
        // user's own.
        self.llm_consent(p, &req.url)?;
        // The user's limits on a run's calls and tokens (default none; Settings, or
        // `--max-llm-calls` and `--max-llm-tokens`). The call that would pass one is not sent.
        let (max_calls, max_tokens) = {
            let host = Host {
                env: &self.io.python.env,
            };
            (
                limit(&host, "LOGOS_LLM_MAX_CALLS"),
                limit(&host, "LOGOS_LLM_MAX_TOKENS"),
            )
        };
        if max_calls.is_some() || max_tokens.is_some() {
            let (calls, tokens) = {
                let l = self.llm();
                (l.calls_made, l.tokens_used)
            };
            if let Some(m) = max_calls.filter(|m| calls >= *m) {
                return Err(format!(
                    "LLM call limit reached: {calls} of {m} calls used in this run. Raise \"Most language model calls per run\" in Settings (AI features), or --max-llm-calls on the command line."
                ));
            }
            if let Some(m) = max_tokens.filter(|m| tokens >= *m) {
                return Err(format!(
                    "LLM token limit reached: {tokens} of {m} tokens used in this run. Raise \"Most language model tokens per run\" in Settings (AI features), or --max-llm-tokens on the command line."
                ));
            }
            self.llm().calls_made += 1;
        }
        let tag = self.llm_tag(agent);
        let halt = self.io.halt.clone();
        let host = Host {
            env: &self.io.python.env,
        };
        let sent = send(&host, s, p, &req, &tag, halt.as_deref());
        if halt.is_some_and(|h| h.load(std::sync::atomic::Ordering::Relaxed)) {
            return Err("halted".into());
        }
        let (body, elapsed) = sent?;
        let mut reply = if embed::is_embedding_url(&req.url) {
            embed::read(p, &body)?
        } else {
            read_reply(p, &body)?
        };
        reply.usage.latency_ms = elapsed.round();
        self.llm().count(agent, &reply.usage);
        if max_calls.is_some() || max_tokens.is_some() {
            let total = reply.usage.total.max(0.0) as u64;
            let (calls, tokens) = {
                let l = self.llm();
                l.tokens_used += total;
                (l.calls_made, l.tokens_used)
            };
            // The counter, in the Command Center, only while a limit is set.
            let mut line = format!("llm: call {calls}");
            if let Some(m) = max_calls {
                line.push_str(&format!(" of {m}"));
            }
            line.push_str(&format!(", {tokens} tokens"));
            if let Some(m) = max_tokens {
                line.push_str(&format!(" of {m}"));
            }
            line.push('\n');
            self.io.print(&line, false);
        }
        Ok(reply)
    }

    /// One chat call for the agent. The reply's usage is counted whether or not the caller
    /// then accepts the reply; nothing is written to the history here.
    fn llm_chat(&mut self, agent: Agent, ask: &Ask) -> std::result::Result<Reply, String> {
        let s = self.llm().settings(agent).clone();
        let p = s.provider()?;
        if p == Provider::Typesafe {
            return Err(
                "typesafe (Jev) returns decisions, not text; use llm:decide, llm:decide-all or llm:choose"
                    .into(),
            );
        }
        let host = Host {
            env: &self.io.python.env,
        };
        let key = host.key(p, &s);
        if p.needs_key() && key.is_none() {
            return Err(host
                .withheld(p, &s)
                .unwrap_or_else(|| format!("{} requires an API key", p.name())));
        }
        let history: Vec<(String, String)> = self
            .llm()
            .history_of(agent)
            .into_iter()
            .map(|(r, c)| {
                let text = content_text(self.world, &c);
                (r, text)
            })
            .collect();
        let req = chat_request(&s, p, key.as_deref(), &history, ask);
        self.llm_send(agent, &s, p, req)
    }

    /// One embedding call for the agent: the vector for `text`. Nothing is written to the
    /// history. The reply's usage is counted like a chat call's.
    fn llm_embed(&mut self, agent: Agent, text: &str) -> std::result::Result<Vec<f64>, String> {
        let s = self.llm().settings(agent).clone();
        let p = s.provider()?;
        if let Some(why) = embed::unsupported(p) {
            return Err(why);
        }
        let host = Host {
            env: &self.io.python.env,
        };
        let key = host.key(p, &s);
        if p.needs_key() && key.is_none() {
            return Err(host
                .withheld(p, &s)
                .unwrap_or_else(|| format!("{} requires an API key", p.name())));
        }
        let req = embed::request(&s, p, key.as_deref(), text);
        Ok(self.llm_send(agent, &s, p, req)?.vector)
    }

    /// A list of numbers as a vector.
    fn number_list(&self, who: &str, v: &Value) -> std::result::Result<Vec<f64>, String> {
        let Value::List(items) = v else {
            return Err(format!(
                "{who} expects a list of numbers, but got: {}",
                dump(self.world, v, false)
            ));
        };
        items
            .iter()
            .map(|x| match x {
                Value::Number(n) => Ok(*n),
                other => Err(format!(
                    "{who} expects a list of numbers, but it holds: {}",
                    dump(self.world, other, false)
                )),
            })
            .collect()
    }

    fn llm_commit(&mut self, agent: Agent, turn: Turn) {
        let h = self.llm().history.entry(agent).or_default();
        h.push(("user".into(), Value::string(&turn.user)));
        h.push(("assistant".into(), Value::string(&turn.assistant)));
    }

    /// `llm:chat` and its kin: the reply's text, committed to the history with the prompt.
    fn llm_say(
        &mut self,
        agent: Agent,
        ask: Ask,
        kept: Option<String>,
    ) -> std::result::Result<Reply, String> {
        let reply = self.llm_chat(agent, &ask)?;
        self.llm_commit(
            agent,
            Turn {
                user: kept.unwrap_or(ask.prompt),
                assistant: reply.text.clone(),
            },
        );
        Ok(reply)
    }

    /// `llm:chat-with-schema`'s call: the reply as NetLogo values.
    fn llm_schema(
        &mut self,
        agent: Agent,
        prompt: &str,
        schema: J,
    ) -> std::result::Result<Value, String> {
        let ask = Ask {
            system: Vec::new(),
            prompt: prompt.to_owned(),
            format: Format::Schema(schema),
        };
        let reply = self.llm_chat(agent, &ask)?;
        let v = parse(reply.text.trim()).map_err(|e| {
            format!(
                "llm:chat-with-schema: Response was not valid JSON: {e}. Response text: {}",
                reply.text
            )
        })?;
        self.llm_commit(
            agent,
            Turn {
                user: prompt.to_owned(),
                assistant: reply.text.clone(),
            },
        );
        Ok(to_netlogo(&v))
    }

    /// `llm:choose`: one of the options, as given.
    fn llm_choose(
        &mut self,
        agent: Agent,
        prompt: &str,
        options: &[String],
    ) -> std::result::Result<String, String> {
        let s = self.llm().settings(agent).clone();
        if s.provider()? == Provider::Typesafe {
            check_choice(options, "llm:choose")?;
            let (answer, _, _) = self.llm_decide(agent, prompt, &Spec::Choice(options.to_vec()))?;
            return match answer {
                Value::String(a) => Ok(a.to_string()),
                _ => Err("llm:choose: the provider gave no option".into()),
            };
        }
        let schema = jobj([
            ("type", jstr("object")),
            (
                "properties",
                jobj([(
                    "choice",
                    jobj([
                        ("type", jstr("string")),
                        ("enum", J::Array(options.iter().map(|o| jstr(o)).collect())),
                    ]),
                )]),
            ),
            ("required", J::Array(vec![jstr("choice")])),
            ("additionalProperties", J::Bool(false)),
        ]);
        let ask = Ask {
            system: vec![CHOOSE_SYSTEM.to_owned()],
            prompt: format!(
                "{prompt}\n\nOptions:\n{}\n\nYour choice as {{\"choice\": \"<option>\"}}:",
                options.join("\n")
            ),
            format: Format::Schema(schema),
        };
        let reply = self.llm_chat(agent, &ask)?;
        let text = reply.text.trim();
        let picked = parse(text)
            .ok()
            .and_then(|v| v.get("choice").and_then(J::as_str).map(str::to_owned))
            .unwrap_or_else(|| text.trim_matches('"').to_owned());
        let Some(option) = options
            .iter()
            .find(|o| o.trim().eq_ignore_ascii_case(picked.trim()))
        else {
            return Err(format!(
                "llm:choose: response '{}' did not match any choice. Choices: {}",
                reply.text,
                options.join(", ")
            ));
        };
        let option = option.clone();
        self.llm_commit(
            agent,
            Turn {
                user: prompt.to_owned(),
                assistant: option.clone(),
            },
        );
        Ok(option)
    }

    /// `llm:decide`'s call: `[answer probability distribution]`, as values.
    fn llm_decide(
        &mut self,
        agent: Agent,
        state: &str,
        spec: &Spec,
    ) -> std::result::Result<(Value, Value, Value), String> {
        let s = self.llm().settings(agent).clone();
        let p = s.provider()?;
        if p != Provider::Typesafe {
            return Err(format!(
                "provider \"{}\" has no decision API; use llm:choose, or llm:set-provider \"typesafe\"",
                p.name()
            ));
        }
        let host = Host {
            env: &self.io.python.env,
        };
        let key = host.key(p, &s);
        if key.is_none() {
            return Err(host
                .withheld(p, &s)
                .unwrap_or_else(|| format!("{} requires an API key", p.name())));
        }
        let req = decision_request(&s, key.as_deref(), state, spec);
        let reply = self.llm_send(agent, &s, p, req)?;
        let answer = reply.answers.unwrap_or(J::Null);
        let probability = |m: Option<&J>, k: &str| m.and_then(|m| m.get(k)).and_then(J::as_f64);
        let pair = |a: Value, b: f64| list(vec![a, Value::Number(b)]);
        match spec {
            Spec::YesNo => {
                let yes = answer
                    .get("noul")
                    .and_then(J::as_f64)
                    .ok_or("the decision has no noul")?;
                let (a, pa) = if yes >= 0.5 {
                    (true, yes)
                } else {
                    (false, 1.0 - yes)
                };
                Ok((
                    Value::Boolean(a),
                    Value::Number(pa),
                    list(vec![
                        pair(Value::Boolean(true), yes),
                        pair(Value::Boolean(false), 1.0 - yes),
                    ]),
                ))
            }
            Spec::Choice(options) => {
                let probs = answer.get("probabilities");
                let picked = answer
                    .get("choice")
                    .and_then(J::as_str)
                    .ok_or("the decision has no choice")?;
                if !options.iter().any(|o| o == picked) {
                    return Err(format!(
                        "provider picked \"{picked}\", which is not one of the options: {}",
                        options.join(", ")
                    ));
                }
                Ok((
                    Value::string(picked),
                    Value::Number(probability(probs, picked).unwrap_or(0.0)),
                    list(
                        options
                            .iter()
                            .map(|o| pair(Value::string(o), probability(probs, o).unwrap_or(0.0)))
                            .collect(),
                    ),
                ))
            }
            Spec::Score(levels) => {
                let probs = answer.get("probabilities");
                Ok((
                    Value::Number(answer.get("score").and_then(J::as_f64).unwrap_or(0.0)),
                    Value::Number(answer.get("confidence").and_then(J::as_f64).unwrap_or(0.0)),
                    list(
                        levels
                            .iter()
                            .enumerate()
                            .map(|(i, l)| {
                                pair(
                                    Value::string(l),
                                    probability(probs, &i.to_string()).unwrap_or(0.0),
                                )
                            })
                            .collect(),
                    ),
                ))
            }
        }
    }

    /// Runs the prompt reporter as each agent, before any request is sent.
    fn llm_prompts(&mut self, op: LlmOp, args: &[Node], env: Env) -> Result<Vec<(Agent, String)>> {
        let prim = Prim::Llm(op);
        let set = self.agentset_arg(prim, args, 0, env)?;
        let reporter = self.closure_arg(prim, args, 1, env)?;
        let mut out = Vec::new();
        for agent in self.world.members(&set) {
            let v = self.report_closure(&reporter, &[], env.with_agent(agent))?;
            match v {
                Value::String(s) => out.push((agent, s.to_string())),
                other => {
                    return Err(failed(format!(
                        "{}: the prompt reporter must report a string, but for {} it reported {}",
                        op.name(),
                        dump(self.world, &agent_value(agent), true),
                        dump(self.world, &other, true)
                    )));
                }
            }
        }
        Ok(out)
    }

    fn llm_spec(&mut self, op: LlmOp, args: &[Node], i: usize, env: Env) -> Result<Spec> {
        let items = self.list_arg(Prim::Llm(op), args, i, env)?;
        spec(&items.to_vec(), op.name()).map_err(failed)
    }

    fn llm_load(&mut self, name: &str) -> std::result::Result<Settings, String> {
        let path = self.llm_file(name).ok_or_else(|| {
            format!(
                "Failed to load configuration from '{name}': Configuration file not found: {name}. Place the file in the same directory as your NetLogo model or in the current working directory."
            )
        })?;
        let text = std::fs::read_to_string(&path)
            .map_err(|e| format!("Failed to load configuration from '{name}': {e}"))?;
        let s = Settings {
            values: parse_config(&text),
            ..Settings::unconfigured()
        };
        let p = s.provider()?;
        let host = Host {
            env: &self.io.python.env,
        };
        if let Some(why) = not_ready(&host, &s, p, true) {
            return Err(why);
        }
        Ok(s)
    }

    pub(super) fn exec_llm(&mut self, op: LlmOp, args: &[Node], env: Env) -> Result<()> {
        let prim = Prim::Llm(op);
        let agent = env.agent;
        match op {
            LlmOp::LoadConfig => {
                let name = self.string_arg(prim, args, 0, env)?;
                // The file replaces the whole configuration, the thinking settings too (NetLogo
                // 7.0.4 with the extension).
                let s = self.llm_load(&name).map_err(failed)?;
                self.llm().global = s;
            }
            LlmOp::LoadProfile => {
                let name = self.string_arg(prim, args, 0, env)?;
                let file = self.string_arg(prim, args, 1, env)?;
                if name.trim().eq_ignore_ascii_case("default") {
                    return Err(failed(
                        "llm:load-profile: 'default' is reserved for the global configuration. Choose another name.",
                    ));
                }
                let s = self
                    .llm_load(&file)
                    .map_err(|e| failed(format!("llm:load-profile: {e}")))?;
                self.llm()
                    .profiles
                    .insert(name.trim().to_ascii_lowercase(), s);
            }
            LlmOp::UseProfile => {
                let name = self.string_arg(prim, args, 0, env)?;
                let name = name.trim().to_ascii_lowercase();
                let llm = self.llm();
                if name == "default" {
                    llm.bound.remove(&agent);
                } else if llm.profiles.contains_key(&name) {
                    llm.bound.insert(agent, name);
                } else {
                    let loaded: Vec<&str> = llm.profiles.keys().map(String::as_str).collect();
                    return Err(failed(format!(
                        "llm:use-profile: no profile named '{}'. Loaded profiles: {}",
                        name,
                        if loaded.is_empty() {
                            "(none)".to_owned()
                        } else {
                            loaded.join(", ")
                        }
                    )));
                }
            }
            LlmOp::SetProvider => {
                let name = self.string_arg(prim, args, 0, env)?;
                let p = Provider::from_name(&name).ok_or_else(|| {
                    failed(format!(
                        "Unknown provider: '{name}'. Supported providers: {LISTED}"
                    ))
                })?;
                // NetLogo 7.0.4 switches the provider and its defaults before it checks that
                // the provider can be used, and keeps them when it can't.
                let g = &mut self.llm().global;
                // The legacy `base_url` belongs to the provider it was given for.
                if let Some(url) = g.get("base_url").map(str::to_owned) {
                    let old = g.provider().unwrap_or(Provider::Openai);
                    g.values.retain(|(k, _)| k != "base_url");
                    let key = format!("{}_base_url", old.name());
                    if g.get(&key).is_none() {
                        g.set(&key, &url);
                    }
                }
                g.set("provider", p.name());
                g.set("model", default_model(p));
                // The embedding model belongs to the provider too.
                g.values.retain(|(k, _)| k != "embedding_model");
                g.set("max_tokens", &crate::dump::number(p.default_max_tokens()));
                g.set("temperature", "0.7");
                let s = g.clone();
                let host = Host {
                    env: &self.io.python.env,
                };
                if let Some(why) = not_ready(&host, &s, p, false) {
                    return Err(failed(why));
                }
            }
            LlmOp::SetApiKey => {
                let key = self.string_arg(prim, args, 0, env)?;
                let g = &mut self.llm().global;
                let p = g.provider().unwrap_or(Provider::Openai);
                g.set(&format!("{}_api_key", p.name()), &key);
                g.set("api_key", &key);
            }
            LlmOp::SetEmbeddingModel => {
                let model = self.string_arg(prim, args, 0, env)?;
                self.llm().global.set("embedding_model", model.trim());
            }
            LlmOp::SetModel => {
                let model = self.string_arg(prim, args, 0, env)?;
                self.llm().global.set("model", model.trim());
            }
            LlmOp::SetThinking => {
                let on = self.bool_arg(prim, args, 0, env)?;
                self.llm().global.thinking = on;
            }
            LlmOp::SetReasoningEffort => {
                let level = self.string_arg(prim, args, 0, env)?;
                let level = level.trim().to_ascii_lowercase();
                const LEVELS: [&str; 5] = ["high", "low", "medium", "none", "xhigh"];
                if !LEVELS.contains(&level.as_str()) {
                    let p = self
                        .llm()
                        .global
                        .provider()
                        .unwrap_or(Provider::Openai)
                        .name();
                    return Err(failed(format!(
                        "Invalid reasoning effort: '{level}' for provider '{p}'. Must be one of: {}",
                        LEVELS.join(", ")
                    )));
                }
                self.llm().global.effort = Some(level);
            }
            LlmOp::SetThinkingBudget => {
                let n = self.number_arg(prim, args, 0, env)?;
                if n < 1024.0 {
                    return Err(failed(format!(
                        "Thinking budget must be at least 1024 tokens, got: {}",
                        crate::dump::number(n)
                    )));
                }
                self.llm().global.budget = Some(n.floor());
            }
            LlmOp::SetHistory => {
                let items = self.list_arg(prim, args, 0, env)?;
                let mut history = Vec::new();
                for item in items.iter() {
                    match item {
                        Value::List(pair) if pair.len() == 2 => {
                            let role = match &pair[0] {
                                Value::String(r) => r.to_string(),
                                other => dump(self.world, other, false),
                            };
                            history.push((role, pair[1].clone()));
                        }
                        _ => {
                            return Err(failed(
                                "History items must be lists of [role content] pairs",
                            ));
                        }
                    }
                }
                self.llm().history.insert(agent, history);
            }
            LlmOp::ClearHistory => {
                self.llm().history.remove(&agent);
            }
            _ => {
                return Err(Error::runtime(format!(
                    "{} is a reporter, not a command",
                    op.name().to_ascii_uppercase()
                )));
            }
        }
        Ok(())
    }

    pub(super) fn eval_llm(&mut self, op: LlmOp, args: &[Node], env: Env) -> Result<Value> {
        let prim = Prim::Llm(op);
        let agent = env.agent;
        match op {
            LlmOp::Chat | LlmOp::ChatAsync => self.chat(prim, op, agent, args, env),
            LlmOp::ChatWithThinking => self.chat_with_thinking(prim, agent, args, env),
            LlmOp::ChatJson => self.chat_json(prim, agent, args, env),
            LlmOp::ChatWithSchema => {
                let prompt = self.string_arg(prim, args, 0, env)?;
                let text = self.string_arg(prim, args, 1, env)?;
                let schema = schema(&text, "llm:chat-with-schema").map_err(failed)?;
                self.llm_schema(agent, &prompt, schema)
                    .map_err(|e| call_failed("llm:chat-with-schema failed: ", e))
            }
            LlmOp::ChatWithTemplate => self.chat_with_template(prim, agent, args, env),
            LlmOp::Choose => self.choose(prim, agent, args, env),
            LlmOp::ChatAll => self.chat_all(prim, op, args, env),
            LlmOp::Decide => {
                let prompt = self.string_arg(prim, args, 0, env)?;
                let spec = self.llm_spec(op, args, 1, env)?;
                let (a, p, d) = self
                    .llm_decide(agent, &prompt, &spec)
                    .map_err(|e| call_failed("llm:decide failed: ", e))?;
                Ok(list(vec![a, p, d]))
            }
            LlmOp::DecideAll => self.decide_all(op, args, env),
            LlmOp::Embed => {
                let text = self.string_arg(prim, args, 0, env)?;
                let vector = self
                    .llm_embed(agent, &text)
                    .map_err(|e| call_failed("LLM embedding failed: ", e))?;
                Ok(list(vector.into_iter().map(Value::Number).collect()))
            }
            LlmOp::EmbedAll => self.embed_all(prim, agent, args, env),
            LlmOp::Cosine => {
                let a = self.arg(args, 0, env)?;
                let b = self.arg(args, 1, env)?;
                let a = self.number_list("llm:cosine", &a).map_err(failed)?;
                let b = self.number_list("llm:cosine", &b).map_err(failed)?;
                Ok(Value::Number(embed::cosine(&a, &b).map_err(failed)?))
            }
            LlmOp::Nearest => self.nearest_embedded(prim, args, env),
            LlmOp::Get => {
                let items = self.list_arg(prim, args, 0, env)?;
                let key = self.string_arg(prim, args, 1, env)?;
                get(self.world, &items.to_vec(), &key).map_err(failed)
            }
            LlmOp::CompileError => self.compile_error(prim, args, env),
            LlmOp::Usage => {
                let u = self.llm().usage.get(&agent).cloned().unwrap_or_default();
                Ok(u.to_value())
            }
            LlmOp::UsageTotal => Ok(self.llm().total.to_value()),
            LlmOp::History => {
                let h = self.llm().history_of(agent);
                Ok(list(
                    h.into_iter()
                        .map(|(r, c)| list(vec![Value::string(&r), c]))
                        .collect(),
                ))
            }
            LlmOp::Profile => {
                let llm = self.llm();
                let name = llm
                    .bound
                    .get(&agent)
                    .cloned()
                    .unwrap_or_else(|| "default".into());
                Ok(Value::string(&name))
            }
            LlmOp::Profiles => Ok(list(
                self.llm()
                    .profiles
                    .keys()
                    .map(|k| Value::string(k))
                    .collect(),
            )),
            LlmOp::ProvidersAll => Ok(list(
                PROVIDERS.iter().map(|p| Value::string(p.name())).collect(),
            )),
            LlmOp::Providers | LlmOp::ProviderStatus => self.providers(op, agent),
            LlmOp::ProviderHelp => {
                let name = self.string_arg(prim, args, 0, env)?;
                Ok(Value::string(&match Provider::from_name(&name) {
                    Some(p) => p.help().trim_end().to_owned(),
                    None => format!("Unknown provider: {name}. Supported: {LISTED}"),
                }))
            }
            LlmOp::ListModels => self.list_models(agent),
            LlmOp::Active => {
                let s = self.llm().settings(agent).clone();
                let p = s.provider().unwrap_or(Provider::Openai);
                Ok(list(vec![
                    Value::string(p.name()),
                    Value::string(&s.model(p)),
                ]))
            }
            LlmOp::Config => Ok(Value::string(&self.llm().settings(agent).summary())),
            _ => Err(Error::runtime(format!(
                "{} is a command, not a reporter",
                op.name().to_ascii_uppercase()
            ))),
        }
    }

    fn chat(
        &mut self,
        prim: Prim,
        op: LlmOp,
        agent: Agent,
        args: &[Node],
        env: Env,
    ) -> Result<Value> {
        let prompt = self.string_arg(prim, args, 0, env)?;
        let reply = self
            .llm_say(
                agent,
                Ask {
                    system: Vec::new(),
                    prompt: prompt.to_string(),
                    format: Format::Text,
                },
                None,
            )
            .map_err(|e| call_failed("LLM chat failed: ", e))?;
        if op == LlmOp::Chat {
            return Ok(Value::string(&reply.text));
        }
        // The call is made now, so its place among the run's calls doesn't depend on
        // when `runresult` asks for it; the reporter reports the reply.
        Ok(Value::Anonymous(Arc::new(Closure {
            lambda: Arc::new(Lambda::new(
                0,
                0,
                LambdaBody::Reporter(Node::Const(Value::string(&reply.text))),
                "llm:chat-async".to_owned(),
                0,
            )),
            frames: Vec::new(),
        })))
    }

    fn chat_with_thinking(
        &mut self,
        prim: Prim,
        agent: Agent,
        args: &[Node],
        env: Env,
    ) -> Result<Value> {
        let prompt = self.string_arg(prim, args, 0, env)?;
        let reply = self
            .llm_say(
                agent,
                Ask {
                    system: Vec::new(),
                    prompt: prompt.to_string(),
                    format: Format::Text,
                },
                None,
            )
            .map_err(|e| call_failed("LLM chat-with-thinking failed: ", e))?;
        Ok(list(vec![
            Value::string(&reply.text),
            Value::string(&reply.thinking),
        ]))
    }

    fn chat_json(&mut self, prim: Prim, agent: Agent, args: &[Node], env: Env) -> Result<Value> {
        let prompt = self.string_arg(prim, args, 0, env)?;
        let ask = Ask {
            system: vec![JSON_SYSTEM.to_owned()],
            prompt: prompt.to_string(),
            format: Format::Json,
        };
        let reply = self
            .llm_chat(agent, &ask)
            .map_err(|e| call_failed("llm:chat-json failed: ", e))?;
        if let Err(e) = parse(reply.text.trim()) {
            return Err(failed(format!(
                "llm:chat-json: Response was not valid JSON: {e}. Response text: {}",
                reply.text
            )));
        }
        self.llm_commit(
            agent,
            Turn {
                user: prompt.to_string(),
                assistant: reply.text.clone(),
            },
        );
        Ok(Value::string(&reply.text))
    }

    fn chat_with_template(
        &mut self,
        prim: Prim,
        agent: Agent,
        args: &[Node],
        env: Env,
    ) -> Result<Value> {
        let file = self.string_arg(prim, args, 0, env)?;
        let vars = self.list_arg(prim, args, 1, env)?;
        let (system, template) = self.llm_template(&file).map_err(failed)?;
        let mut pairs = Vec::new();
        for v in vars.iter() {
            match v {
                Value::List(p) if p.len() == 2 => {
                    let k = match &p[0] {
                        Value::String(s) => s.to_string(),
                        other => dump(self.world, other, false),
                    };
                    pairs.push((k, template_value(self.world, &p[1])));
                }
                _ => return Err(failed("Variables must be lists of [key value] pairs")),
            }
        }
        let prompt = render(&template, &pairs);
        let ask = Ask {
            system: system.into_iter().collect(),
            prompt,
            format: Format::Text,
        };
        let reply = self
            .llm_say(agent, ask, None)
            .map_err(|e| call_failed("LLM chat failed: ", e))?;
        Ok(Value::string(&reply.text))
    }

    fn choose(&mut self, prim: Prim, agent: Agent, args: &[Node], env: Env) -> Result<Value> {
        let prompt = self.string_arg(prim, args, 0, env)?;
        let options = self.list_arg(prim, args, 1, env)?;
        if options.is_empty() {
            return Err(failed("Choice list cannot be empty"));
        }
        let options: Vec<String> = options
            .iter()
            .map(|o| match o {
                Value::String(s) => s.to_string(),
                other => dump(self.world, other, false),
            })
            .collect();
        let picked = self
            .llm_choose(agent, &prompt, &options)
            .map_err(|e| call_failed("LLM choice failed: ", e))?;
        Ok(Value::string(&picked))
    }

    fn chat_all(&mut self, prim: Prim, op: LlmOp, args: &[Node], env: Env) -> Result<Value> {
        let schema_text = if args.len() > 2 {
            Some(self.string_arg(prim, args, 2, env)?)
        } else {
            None
        };
        let schema = match &schema_text {
            Some(t) => Some(schema(t, "llm:chat-all").map_err(failed)?),
            None => None,
        };
        let prompts = self.llm_prompts(op, args, env)?;
        if let Some((a, _)) = prompts.first()
            && self.llm().settings(*a).provider().ok() == Some(Provider::Typesafe)
        {
            return Err(failed(
                "typesafe (Jev) returns decisions, not text; use llm:decide, llm:decide-all or llm:choose",
            ));
        }
        let mut out = Vec::new();
        for (a, prompt) in prompts {
            let result = match &schema {
                Some(s) => self
                    .llm_schema(a, &prompt, s.clone())
                    .map_err(|e| call_message("llm:chat-with-schema failed: ", e)),
                None => self
                    .llm_say(
                        a,
                        Ask {
                            system: Vec::new(),
                            prompt,
                            format: Format::Text,
                        },
                        None,
                    )
                    .map(|r| Value::string(&r.text))
                    .map_err(|e| call_message("LLM chat failed: ", e)),
            };
            if self
                .io
                .halt
                .as_ref()
                .is_some_and(|h| h.load(std::sync::atomic::Ordering::Relaxed))
            {
                return Err(Error::Halted);
            }
            let (value, ok) = match result {
                Ok(v) => (v, true),
                Err(e) => (Value::string(&e), false),
            };
            out.push(list(vec![agent_value(a), value, Value::Boolean(ok)]));
        }
        Ok(list(out))
    }

    fn decide_all(&mut self, op: LlmOp, args: &[Node], env: Env) -> Result<Value> {
        let spec = self.llm_spec(op, args, 2, env)?;
        let prompts = self.llm_prompts(op, args, env)?;
        for (a, _) in &prompts {
            let p = self.llm().settings(*a).provider().map_err(failed)?;
            if p != Provider::Typesafe {
                return Err(failed(format!(
                    "provider \"{}\" has no decision API; use llm:choose, or llm:set-provider \"typesafe\"",
                    p.name()
                )));
            }
        }
        let mut out = Vec::new();
        for (a, prompt) in prompts {
            let (value, ok) = match self.llm_decide(a, &prompt, &spec) {
                Ok((x, p, d)) => (list(vec![x, p, d]), true),
                Err(e) => (
                    Value::string(&call_message("llm:decide failed: ", e)),
                    false,
                ),
            };
            out.push(list(vec![agent_value(a), value, Value::Boolean(ok)]));
        }
        Ok(list(out))
    }

    fn embed_all(&mut self, prim: Prim, agent: Agent, args: &[Node], env: Env) -> Result<Value> {
        let texts = self.list_arg(prim, args, 0, env)?;
        let mut out = Vec::with_capacity(texts.len());
        for t in texts.iter() {
            let Value::String(text) = t else {
                return Err(failed(format!(
                    "llm:embed-all expects a list of strings, but it holds: {}",
                    dump(self.world, t, false)
                )));
            };
            let vector = self
                .llm_embed(agent, text)
                .map_err(|e| call_failed("LLM embedding failed: ", e))?;
            out.push(list(vector.into_iter().map(Value::Number).collect()));
        }
        Ok(list(out))
    }

    fn nearest_embedded(&mut self, prim: Prim, args: &[Node], env: Env) -> Result<Value> {
        let q = self.arg(args, 0, env)?;
        let query = self.number_list("llm:nearest", &q).map_err(failed)?;
        let candidates = self.list_arg(prim, args, 1, env)?;
        let k = self.number_arg(prim, args, 2, env)?;
        if k < 0.0 || k.fract() != 0.0 {
            return Err(failed(format!(
                "llm:nearest expects a whole number of neighbors, 0 or more, but got: {}",
                crate::dump::number(k)
            )));
        }
        let mut rows = Vec::with_capacity(candidates.len());
        for c in candidates.iter() {
            rows.push(self.number_list("llm:nearest", c).map_err(failed)?);
        }
        let found = embed::nearest(&query, &rows, k as usize).map_err(failed)?;
        Ok(list(
            found
                .into_iter()
                .map(|(i, score)| list(vec![Value::Number(i as f64), Value::Number(score)]))
                .collect(),
        ))
    }

    fn compile_error(&mut self, prim: Prim, args: &[Node], env: Env) -> Result<Value> {
        let code = self.string_arg(prim, args, 0, env)?;
        let banned = if args.len() > 1 {
            let items = self.list_arg(prim, args, 1, env)?;
            let mut names = Vec::new();
            for i in items.iter() {
                match i {
                    Value::String(s) => names.push(s.to_ascii_lowercase()),
                    other => {
                        return Err(failed(format!(
                            "llm:compile-error expects a list of primitive names as strings, but got: {}",
                            dump(self.world, other, false)
                        )));
                    }
                }
            }
            names
        } else {
            Vec::new()
        };
        if code.trim().is_empty() {
            return Ok(Value::string(""));
        }
        if let Err(e) = self.compile_text(&code, false, &[]) {
            return Ok(Value::string(&e.to_string()));
        }
        let used = tokens(&code);
        let mut found: Vec<&str> = Vec::new();
        for b in &banned {
            if used.iter().any(|t| t == b) && !found.contains(&b.as_str()) {
                found.push(b);
            }
        }
        Ok(Value::string(&if found.is_empty() {
            String::new()
        } else {
            format!("Disallowed primitive(s) used: {}", found.join(", "))
        }))
    }

    fn providers(&mut self, op: LlmOp, agent: Agent) -> Result<Value> {
        let s = self.llm().settings(agent).clone();
        let host = Host {
            env: &self.io.python.env,
        };
        let mut out = Vec::new();
        for p in PROVIDERS {
            let (ready, row) = if p.needs_key() {
                let has = host.key(p, &s).is_some();
                (
                    has,
                    vec![
                        list(vec![Value::string("ready"), Value::Boolean(has)]),
                        list(vec![Value::string("has-key"), Value::Boolean(has)]),
                    ],
                )
            } else {
                let reachable = ollama_reachable(&host, &s);
                (
                    reachable,
                    vec![
                        list(vec![Value::string("ready"), Value::Boolean(reachable)]),
                        list(vec![Value::string("reachable"), Value::Boolean(reachable)]),
                        list(vec![
                            Value::string("base-url"),
                            Value::string(&s.base_url(p)),
                        ]),
                    ],
                )
            };
            if op == LlmOp::Providers {
                if ready {
                    out.push(Value::string(p.name()));
                }
            } else {
                let mut entry = vec![Value::string(p.name())];
                entry.extend(row);
                out.push(list(entry));
            }
        }
        Ok(list(out))
    }

    fn list_models(&mut self, agent: Agent) -> Result<Value> {
        let s = self.llm().settings(agent).clone();
        let active = s.provider().unwrap_or(Provider::Openai);
        let model = s.model(active);
        let mut out = String::from("=== Available Models ===\n");
        for p in PROVIDERS {
            out.push_str(&format!("\n--- {} ---\n", p.name()));
            let mut models = catalog(p);
            if p == active && !models.iter().any(|(m, _)| *m == model) {
                models.push((model.as_str(), false));
            }
            models.sort_by(|a, b| a.0.cmp(b.0));
            for (m, reasoning) in models {
                out.push_str("  ");
                out.push_str(m);
                if p == active && m == model {
                    out.push_str(" [ACTIVE]");
                }
                if reasoning {
                    out.push_str(" [reasoning]");
                }
                out.push('\n');
            }
        }
        out.push_str(&format!("\nCurrently using: {} / {model}\n", active.name()));
        Ok(Value::string(&out))
    }

    /// A template file's system text and template (`llm:chat-with-template`).
    fn llm_template(&self, name: &str) -> std::result::Result<(Option<String>, String), String> {
        let path = self.llm_file(name).ok_or_else(|| {
            format!(
                "Failed to load template '{name}': Template file not found: {name}. Place the file in the same directory as your NetLogo model or in the current working directory."
            )
        })?;
        let text = std::fs::read_to_string(&path)
            .map_err(|e| format!("Failed to load template '{name}': {e}"))?;
        let fields = yaml(&text);
        let get = |k: &str| fields.iter().find(|(f, _)| f == k).map(|(_, v)| v.clone());
        let template = get("template").ok_or_else(|| {
            format!(
                "Failed to load template '{name}': Template file '{name}' is missing required 'template' field"
            )
        })?;
        Ok((get("system").filter(|s| !s.is_empty()), template))
    }
}

/// An agent as a value.
fn agent_value(a: Agent) -> Value {
    match a {
        Agent::Observer => Value::Nobody,
        Agent::Turtle(w) => Value::Turtle(w),
        Agent::Patch(p) => Value::Patch(p),
        Agent::Link(l) => Value::Link(l),
    }
}

/// The words of NetLogo code, lower case, without its strings and comments, for
/// `llm:compile-error`'s list of primitives not allowed.
fn tokens(code: &str) -> Vec<String> {
    let mut out = Vec::new();
    let mut word = String::new();
    let mut chars = code.chars().peekable();
    let flush = |word: &mut String, out: &mut Vec<String>| {
        if !word.is_empty() {
            out.push(word.to_lowercase());
            word.clear();
        }
    };
    while let Some(c) = chars.next() {
        match c {
            ';' => {
                flush(&mut word, &mut out);
                for c in chars.by_ref() {
                    if c == '\n' {
                        break;
                    }
                }
            }
            '"' => {
                flush(&mut word, &mut out);
                while let Some(c) = chars.next() {
                    if c == '\\' {
                        chars.next();
                    } else if c == '"' {
                        break;
                    }
                }
            }
            c if c.is_whitespace() || "[](){},".contains(c) => flush(&mut word, &mut out),
            c => word.push(c),
        }
    }
    flush(&mut word, &mut out);
    out
}

/// `llm:get`: the value at the key in a list of `[key value]` pairs, the first if there are
/// several.
fn get(
    world: &crate::world::World,
    items: &[Value],
    key: &str,
) -> std::result::Result<Value, String> {
    let mut keys = Vec::new();
    let mut pairs = true;
    for item in items {
        match item {
            Value::List(p) if p.len() == 2 => {
                if let Value::String(k) = &p[0] {
                    if &**k == key {
                        return Ok(p[1].clone());
                    }
                    keys.push(k.to_string());
                } else {
                    keys.push(dump(world, &p[0], false));
                }
            }
            _ => pairs = false,
        }
    }
    if items.is_empty() {
        return Err(format!(
            "llm:get: key \"{key}\" not found. The list is empty."
        ));
    }
    if !pairs || keys.is_empty() {
        return Err(format!(
            "llm:get: key \"{key}\" not found. Available keys: (none - the list is not a list of [key value] pairs)"
        ));
    }
    Err(format!(
        "llm:get: key \"{key}\" not found. Available keys: {}",
        keys.join(", ")
    ))
}

/// A decision's spec: `["choice" [options]]`, `["score" [levels]]` or `["yes-no"]`, checked
/// before anything is sent (NetLogo 7.0.4 with the extension gives these messages).
fn spec(items: &[Value], who: &str) -> std::result::Result<Spec, String> {
    let shape = || {
        format!("{who}: spec must be [\"choice\" [options]], [\"score\" [levels]] or [\"yes-no\"]")
    };
    let Some(Value::String(kind)) = items.first() else {
        return Err(shape());
    };
    let strings = |v: Option<&Value>| -> Option<Vec<String>> {
        match v {
            Some(Value::List(xs)) => xs
                .iter()
                .map(|x| match x {
                    Value::String(s) if !s.is_empty() => Some(s.to_string()),
                    _ => None,
                })
                .collect(),
            _ => None,
        }
    };
    match &**kind {
        "yes-no" => {
            if items.len() > 1 {
                return Err(format!("{who}: \"yes-no\" takes no list"));
            }
            Ok(Spec::YesNo)
        }
        "choice" => {
            if !matches!(items.get(1), Some(Value::List(_))) || items.len() != 2 {
                return Err(shape());
            }
            let options = strings(items.get(1))
                .ok_or_else(|| format!("{who}: \"choice\" options must be non-empty strings"))?;
            check_choice(&options, who)?;
            Ok(Spec::Choice(options))
        }
        "score" => {
            if !matches!(items.get(1), Some(Value::List(_))) || items.len() != 2 {
                return Err(shape());
            }
            let levels = strings(items.get(1))
                .ok_or_else(|| format!("{who}: \"score\" levels must be non-empty strings"))?;
            if !(2..=10).contains(&levels.len()) {
                return Err(format!("{who}: \"score\" needs a list of 2 to 10 levels"));
            }
            Ok(Spec::Score(levels))
        }
        other => Err(format!(
            "{who}: unknown decision type \"{other}\"; use \"choice\", \"score\" or \"yes-no\""
        )),
    }
}

fn check_choice(options: &[String], who: &str) -> std::result::Result<(), String> {
    if options.iter().any(String::is_empty) {
        return Err(format!(
            "{who}: \"choice\" options must be non-empty strings"
        ));
    }
    if !(1..=255).contains(&options.len()) {
        return Err(format!("{who}: \"choice\" needs 1 to 255 options"));
    }
    for (i, o) in options.iter().enumerate() {
        if options[..i].contains(o) {
            return Err(format!(
                "{who}: \"choice\" options must be distinct, but \"{o}\" appears more than once"
            ));
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn numbers_are_written_as_the_extension_sends_them() {
        assert_eq!(jnum(0.7).to_string(), "0.7");
        assert_eq!(jnum(4000.0).to_string(), "4000");
        assert!(parse("not json").is_err());
        assert!(parse("[1] 2").is_err());
    }

    #[test]
    fn schemas_are_checked_and_made_strict() {
        let s = schema(
            r#"{"type":"object","properties":{"a":{"type":"string"},"b":{"type":"object","properties":{"c":{"type":"number"}}}}}"#,
            "w",
        )
        .unwrap();
        assert_eq!(
            s.to_string(),
            r#"{"additionalProperties":false,"properties":{"a":{"type":"string"},"b":{"additionalProperties":false,"properties":{"c":{"type":"number"}},"required":["c"],"type":"object"}},"required":["a","b"],"type":"object"}"#
        );
        assert!(
            schema(r#"{"type":"object"}"#, "w")
                .unwrap_err()
                .contains("missing 'properties'")
        );
        assert!(schema("[1]", "w").unwrap_err().contains("but got an array"));
        assert!(schema(r#"{"type":"array"}"#, "w").is_err());
    }

    #[test]
    fn templates_fill_in() {
        let fields = yaml(
            "system: \"You are a forager.\"\ntemplate: |\n  At {x}, {y}.\n  Food: {food} {missing}\n",
        );
        assert_eq!(fields[0], ("system".into(), "You are a forager.".into()));
        let t = &fields[1].1;
        let vars = [
            ("x".to_owned(), java_double(1.0)),
            ("y".to_owned(), java_double(2.5)),
            ("food".to_owned(), "true".to_owned()),
        ];
        assert_eq!(render(t, &vars), "At 1.0, 2.5.\nFood: true {missing}\n");
    }

    #[test]
    fn the_catalog_has_the_defaults() {
        assert_eq!(default_model(Provider::Openai), "gpt-6-luna");
        assert_eq!(default_model(Provider::Anthropic), "claude-haiku-5-5");
        assert_eq!(default_model(Provider::Gemini), "gemini-3.5-flash-lite");
        assert_eq!(default_model(Provider::Ollama), "llama3.2");
        assert_eq!(default_model(Provider::Groq), "openai/gpt-oss-20b");
        assert_eq!(default_model(Provider::Openrouter), "openai/gpt-oss-20b");
        assert_eq!(default_model(Provider::Together), "Qwen/Qwen3.8-Flash");
        assert_eq!(default_model(Provider::Typesafe), "jev-latest");
        assert!(openai_reasoning("gpt-6-luna"));
        assert!(openai_reasoning("o3-mini"));
        assert!(!openai_reasoning("gpt-4o"));
        assert!(!openai_reasoning("gpt-4o-mini"));
        assert!(!anthropic_temperature("claude-haiku-5-5"));
        assert!(anthropic_temperature("claude-sonnet-4-6"));
    }

    #[test]
    fn words_skip_strings_and_comments() {
        assert_eq!(
            tokens("DIE ; die\nprint \"die\" diehard [fd 1]"),
            ["die", "print", "diehard", "fd", "1"]
        );
    }
}

//! What Logos can do to a project, described once.
//!
//! Each capability has a name, typed parameters and result with JSON Schemas generated from
//! the Rust types, the categories of what it does and a one-line description.
//! The app, the local API, the MCP server and the assistant all call capabilities through a
//! [`Layer`], in a [`Session`] whose actor is recorded with every write.
//!
//! The layer doesn't know where it runs. What it needs from its surroundings (the text Logos
//! holds for a file, NetLogo's primitive table and compiler, secret state) comes from a
//! [`Host`]: the app's open buffers and bridges, or the files on disk for `logos serve`.

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::Mutex;
use std::sync::atomic::{AtomicU64, Ordering};

use schemars::JsonSchema;
use serde::de::DeserializeOwned;
use serde::{Deserialize, Serialize};
use serde_json::Value;

pub mod activity;
pub mod analysis;
pub mod behavior;
pub mod bridge;
pub mod calibrate;
pub mod data;
pub mod derived;
pub mod diff;
pub mod ecology;
pub mod economics;
pub mod edit;
pub mod engine;
pub mod equation;
pub mod export;
pub mod features;
pub mod fire_spread;
pub mod flow;
pub mod host;
pub mod ideext;
pub mod interface;
pub mod library;
pub mod llm_agreement;
pub mod llm_and_publishing;
pub mod memetics;
pub mod names;
pub mod native_engine;
pub mod noise_color;
pub mod notebook;
pub mod outline;
pub mod policy;
pub mod proposals;
#[cfg(feature = "llm-and-publishing")]
pub mod publish;
pub mod python;
pub mod quantwealth;
pub mod rainmodel;
pub(crate) mod read;
pub mod reading;
pub mod reference;
pub mod replies;
pub mod resilience_indicators;
pub mod settings;
pub mod surrogate;
pub mod target;
pub mod trial;
pub mod view_hints;
pub mod view_hover;

pub use activity::{ActivityEntry, Outcome};
pub use diff::{Action, DiffLine, ElementChange, ElementPart, LineKind};
pub use edit::Change;
pub use engine::Engine;
pub use host::{ApprovalRequest, ChartEdited, DiskHost, Host, NoEnvironment};
pub use outline::OutlineEntry;
pub use policy::{Approval, Decision, Mode, Permissions};
pub use settings::{
    AiSettings, ApprovalChoice, Approve, ChartApproval, PdfSetting, ProviderConfig, ProviderKind,
};

/// What a capability does, for the approval policy. A capability may
/// have more than one.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "lowercase")]
pub enum Category {
    /// Reads the project or the model; changes nothing.
    Read,
    /// Changes a file in the project.
    Edit,
    /// Runs model code in a workspace.
    Run,
    /// Starts runs on experiment workers.
    Experiment,
    /// Can cost money through a provider.
    Spend,
    /// Can reach a host outside the machine.
    Network,
}

impl Category {
    pub fn as_str(self) -> &'static str {
        match self {
            Category::Read => "read",
            Category::Edit => "edit",
            Category::Run => "run",
            Category::Experiment => "experiment",
            Category::Spend => "spend",
            Category::Network => "network",
        }
    }
}

/// Who a session acts for. Every write records it (Activity log, undo history, run records).
#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "lowercase", tag = "kind", content = "name")]
pub enum Actor {
    /// The person using the app.
    User,
    /// The in-app assistant.
    Assistant,
    /// A notebook's kernel.
    Notebook,
    /// An external client of the local API or the MCP server, by the name it gives.
    Client(String),
}

impl Actor {
    /// The label shown in the Activity log and the undo history.
    pub fn label(&self) -> String {
        match self {
            Actor::User => "user".into(),
            Actor::Assistant => "assistant".into(),
            Actor::Notebook => "notebook".into(),
            Actor::Client(name) => name.clone(),
        }
    }
}

/// How a session reaches the layer.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "lowercase")]
pub enum Channel {
    /// The app itself: its screens, the assistant, notebooks.
    App,
    /// The local API (scripts, the Python client).
    Api,
    /// The MCP server (coding assistants and other agents).
    Mcp,
    /// A paired phone, through the mobile companion: the user, limited to the categories the
    /// user gave that phone (its level, as the session's `granted`).
    Companion,
}

pub type SessionId = u64;

/// One client's connection to the layer.
#[derive(Debug, Clone)]
pub struct Session {
    pub id: SessionId,
    pub actor: Actor,
    pub channel: Channel,
    /// The folder the session may work in, when it is limited to one project.
    pub root: Option<PathBuf>,
    /// The model the session works on, set by `project.open`.
    pub model: Option<PathBuf>,
    pub permissions: Permissions,
    /// For the assistant, which keeps several conversations in one session: the one whose
    /// turn is running, with its title. Proposed chart edits are kept for each conversation.
    pub conversation: Option<(String, String)>,
    /// For the assistant: the provider of the turn now running is on this computer, as the app
    /// sets it for each turn. A project whose data may go only to local
    /// providers gives data to the assistant only when this is set, and to a client of the
    /// local API or MCP only with a local agent's key (`Permissions::local`).
    pub local_provider: bool,
}

impl Session {
    /// Whether the session is one the AI features switch covers: the assistant, and
    /// agents connected through the MCP server. Scripts on the local API are not.
    pub fn is_ai(&self) -> bool {
        self.actor == Actor::Assistant || self.channel == Channel::Mcp
    }

    /// Whether what this session reads stays on this computer, as far as Logos knows: the
    /// user, notebooks and the companion in the app, the assistant with a local provider this
    /// turn, and a client of the local API or MCP that gave a local agent's key.
    /// A client's channel is only what its handshake says, so a script (`api`) needs the key as
    /// an agent (`mcp`) does.
    pub fn is_local(&self) -> bool {
        match self.channel {
            Channel::Api | Channel::Mcp => self.permissions.local.is_some(),
            Channel::App | Channel::Companion => {
                self.actor != Actor::Assistant || self.local_provider
            }
        }
    }
}

/// Why a call failed. The kinds map to the local API's error codes.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error, Serialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
#[error("{message}")]
pub struct CallError {
    pub kind: ErrorKind,
    pub message: String,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub enum ErrorKind {
    /// No capability has that name.
    UnknownCapability,
    /// The parameters don't match the capability's schema.
    InvalidParams,
    /// No such session, model, file, name or experiment.
    NotFound,
    /// The approval policy refuses the call.
    Refused,
    /// NetLogo or the bridge reported an error.
    Engine,
    /// Anything else, with its message.
    Failed,
}

impl CallError {
    pub fn new(kind: ErrorKind, message: impl Into<String>) -> CallError {
        CallError {
            kind,
            message: message.into(),
        }
    }

    pub fn not_found(message: impl Into<String>) -> CallError {
        CallError::new(ErrorKind::NotFound, message)
    }

    pub fn failed(message: impl Into<String>) -> CallError {
        CallError::new(ErrorKind::Failed, message)
    }
}

/// A capability: its description and its implementation.
pub trait Capability {
    /// Dotted, lower case: `model.code`, `project.check`.
    const NAME: &'static str;
    /// One line, shown in the API reference, the MCP tool list and approval cards.
    const DESCRIPTION: &'static str;
    const CATEGORIES: &'static [Category];
    type Params: DeserializeOwned + JsonSchema;
    type Output: Serialize + JsonSchema;

    fn call(cx: &Context, params: Self::Params) -> Result<Self::Output, CallError>;

    /// What this call does, in a few words, from its parameters alone: for the Activity log
    /// and approval cards.
    fn summary(_params: &Self::Params) -> String {
        Self::DESCRIPTION.into()
    }

    /// What the call would do, for an approval card, without doing it. Edits show the change
    /// they would make.
    fn preview(_cx: &Context, params: &Self::Params) -> Result<Preview, CallError> {
        Ok(Preview {
            summary: Self::summary(params),
            change: None,
        })
    }
}

/// What a call would do, shown on an approval card.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct Preview {
    pub summary: String,
    /// For an edit, the change it would make.
    pub change: Option<Change>,
}

/// What a capability call can use: the layer's host and the calling session.
pub struct Context<'a> {
    pub host: &'a dyn Host,
    pub session: Session,
    layer: &'a Layer,
}

impl Context<'_> {
    /// Sets the model the session works on.
    pub fn set_model(&self, model: PathBuf) {
        if let Some(s) = self
            .layer
            .sessions
            .lock()
            .unwrap()
            .get_mut(&self.session.id)
        {
            s.model = Some(model);
        }
    }

    /// Resolves a path a client gave (relative to the session's model folder or root) and
    /// checks that it is inside the session's root.
    pub fn resolve(&self, path: &str) -> Result<PathBuf, CallError> {
        let p = Path::new(path);
        let base = self
            .session
            .model
            .as_deref()
            .and_then(Path::parent)
            .or(self.session.root.as_deref());
        let full = match base {
            Some(b) if p.is_relative() => b.join(p),
            _ => p.to_path_buf(),
        };
        let full = logos_lsp::program::normalize(&full);
        // Judged where links lead, so a junction or symlink inside the root doesn't reach
        // another folder.
        let resolved = |p: &Path| PathBuf::from(logos_project::confirmed::resolve(p));
        if let Some(root) = &self.session.root
            && !(full.starts_with(logos_lsp::program::normalize(root))
                && resolved(&full).starts_with(resolved(root)))
        {
            return Err(CallError::new(
                ErrorKind::Refused,
                format!("{path} is outside the project this session may use"),
            ));
        }
        Ok(full)
    }

    /// The model a call is about: `model` if given, otherwise the session's.
    pub fn model(&self, model: Option<&str>) -> Result<PathBuf, CallError> {
        match model {
            Some(m) => self.resolve(m),
            None => self.session.model.clone().ok_or_else(|| {
                CallError::not_found("no model is open in this session; call project.open first")
            }),
        }
    }
}

/// A capability as clients see it: the row of the table.
#[derive(Debug, Clone, Serialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct Info {
    pub name: String,
    pub description: String,
    pub categories: Vec<Category>,
    /// JSON Schema of the parameters (an object).
    pub params: Value,
    /// JSON Schema of the result.
    pub result: Value,
}

type Call = fn(&Context, Value) -> Result<Value, CallError>;
type PreviewFn = fn(&Context, &Value) -> Result<Preview, CallError>;
type SummaryFn = fn(&Value) -> Option<String>;

pub(crate) struct Entry {
    info: Info,
    call: Call,
    preview: PreviewFn,
    summary: SummaryFn,
    chart: ChartRule,
}

/// How the approval setting for the assistant on the flowchart applies to a
/// capability.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum ChartRule {
    None,
    /// Changes the model (Build code, Fill in): under Manual it asks even when the session's
    /// mode would not, so the stricter of the two holds.
    Card(logos_project::flow::proposal::ChangeKind),
    /// Edits the concept chart: on a host that shows proposals, the capability itself makes
    /// them or applies the edits as the setting says, so no approval card is shown.
    Canvas,
}

/// The parameters of a call, typed; a call without parameters sends nothing or null.
fn params<P: DeserializeOwned>(params: &Value) -> Result<P, CallError> {
    let params = if params.is_null() {
        Value::Object(Default::default())
    } else {
        params.clone()
    };
    serde_json::from_value(params)
        .map_err(|e| CallError::new(ErrorKind::InvalidParams, e.to_string()))
}

fn schema<T: JsonSchema>() -> Value {
    serde_json::to_value(schemars::schema_for!(T)).expect("schemas serialize")
}

pub(crate) fn entry<C: Capability>() -> Entry {
    Entry {
        info: Info {
            name: C::NAME.into(),
            description: C::DESCRIPTION.into(),
            categories: C::CATEGORIES.to_vec(),
            params: schema::<C::Params>(),
            result: schema::<C::Output>(),
        },
        call: |cx, value| {
            let out = C::call(cx, params(&value)?)?;
            serde_json::to_value(out).map_err(|e| CallError::failed(e.to_string()))
        },
        preview: |cx, value| C::preview(cx, &params(value)?),
        summary: |value| params::<C::Params>(value).ok().map(|p| C::summary(&p)),
        chart: ChartRule::None,
    }
}

/// The entry for a capability the flowchart approval setting applies to.
pub(crate) fn chart_entry<C: Capability>(rule: ChartRule) -> Entry {
    Entry {
        chart: rule,
        ..entry::<C>()
    }
}

/// The capability table, in the order the reference lists it.
fn entries() -> Vec<Entry> {
    use read::*;
    vec![
        entry::<CapabilitiesList>(),
        entry::<ProjectOpen>(),
        entry::<ProjectInfo>(),
        entry::<ProjectCheck>(),
        entry::<ModelCode>(),
        entry::<ModelInfo>(),
        entry::<ModelExportNlogox>(),
        entry::<ModelWidgets>(),
        entry::<WidgetInferUnbound>(),
        entry::<ModelExperiments>(),
        entry::<ModelOutline>(),
        entry::<ModelDiagnostics>(),
        entry::<trial::ModelTryRun>(),
        entry::<target::ModelCheckTarget>(),
        entry::<ModelReferences>(),
        entry::<SecretsState>(),
        entry::<SettingsAi>(),
        entry::<activity::ActivityRead>(),
    ]
    .into_iter()
    .chain(edit::entries())
    .chain(view_hints::entries())
    .chain(view_hover::entries())
    .chain(bridge::entries())
    .chain(behavior::entries())
    .chain(ecology::entries())
    .chain(fire_spread::entries())
    .chain(noise_color::entries())
    .chain(resilience_indicators::entries())
    .chain(quantwealth::entries())
    .chain(economics::entries())
    .chain(memetics::entries())
    .chain(equation::entries())
    .chain(engine::entries())
    .chain(replies::entries())
    .chain(calibrate::entries())
    .chain(analysis::entries())
    .chain(flow::entries())
    .chain(notebook::entries())
    .chain(surrogate::entries())
    .chain(data::entries())
    .chain(derived::entries())
    .chain(llm_and_publishing::entries())
    .collect()
}

/// The capabilities, their sessions and the host they run on.
pub struct Layer {
    host: Box<dyn Host>,
    table: Vec<Entry>,
    sessions: Mutex<HashMap<SessionId, Session>>,
    next_session: AtomicU64,
}

impl Layer {
    pub fn new(host: Box<dyn Host>) -> Layer {
        Layer {
            host,
            table: entries(),
            sessions: Mutex::new(HashMap::new()),
            next_session: AtomicU64::new(1),
        }
    }

    /// Every capability, in table order.
    pub fn table(&self) -> Vec<Info> {
        self.table.iter().map(|e| e.info.clone()).collect()
    }

    /// Starts a session for an actor on a channel, limited to `root` if given.
    pub fn open_session(&self, actor: Actor, channel: Channel, root: Option<PathBuf>) -> SessionId {
        let id = self.next_session.fetch_add(1, Ordering::Relaxed);
        self.sessions.lock().unwrap().insert(
            id,
            Session {
                id,
                actor,
                channel,
                root,
                model: None,
                permissions: Permissions::default(),
                conversation: None,
                local_provider: false,
            },
        );
        id
    }

    /// Says whether the provider of the assistant's turn now running is on this computer
    /// the app sets it at the start of every turn.
    pub fn set_local_provider(&self, id: SessionId, local: bool) {
        if let Some(s) = self.sessions.lock().unwrap().get_mut(&id) {
            s.local_provider = local;
        }
    }

    /// Sets what a session may do without asking (its mode, or for `logos serve` the
    /// categories its token grants).
    pub fn set_permissions(&self, id: SessionId, permissions: Permissions) {
        if let Some(s) = self.sessions.lock().unwrap().get_mut(&id) {
            s.permissions = permissions;
        }
    }

    /// Sets the conversation whose turn the session runs (its id and title), for the
    /// assistant.
    pub fn set_conversation(&self, id: SessionId, conversation: Option<(String, String)>) {
        if let Some(s) = self.sessions.lock().unwrap().get_mut(&id) {
            s.conversation = conversation;
        }
    }

    pub fn close_session(&self, id: SessionId) {
        self.sessions.lock().unwrap().remove(&id);
    }

    pub fn session(&self, id: SessionId) -> Option<Session> {
        self.sessions.lock().unwrap().get(&id).cloned()
    }

    /// Calls a capability by name with JSON parameters.
    pub fn call(&self, session: SessionId, name: &str, params: Value) -> Result<Value, CallError> {
        let entry = self
            .table
            .iter()
            .find(|e| e.info.name == name)
            .ok_or_else(|| {
                CallError::new(
                    ErrorKind::UnknownCapability,
                    format!("no capability is named {name}"),
                )
            })?;
        let session = self
            .session(session)
            .ok_or_else(|| CallError::not_found(format!("no session {session}")))?;
        let info = &entry.info;
        let writes = info.categories.iter().any(|c| *c != Category::Read);
        let record = |outcome: Outcome, summary: &str| {
            // Every write and every refusal is logged; reads that run or fail are not.
            if writes || outcome == Outcome::Refused {
                self.host.record(ActivityEntry::new(
                    &session.actor,
                    &info.name,
                    summary,
                    outcome,
                ));
            }
        };
        let refuse = |message: String| {
            record(Outcome::Refused, &message);
            Err(CallError::new(ErrorKind::Refused, message))
        };
        if session.is_ai() && !self.host.ai().ai_features {
            return refuse(
                "AI features are off in Logos's settings, so the app doesn't accept the \
                 assistant or agent connections. Commands run in a terminal are not affected."
                    .into(),
            );
        }
        let cx = Context {
            host: self.host.as_ref(),
            session: session.clone(),
            layer: self,
        };
        let mut summary = (entry.summary)(&params).unwrap_or_else(|| info.description.clone());
        let mut decision = match entry.chart {
            // Manual approval of a model change asks even in a mode that edits freely.
            ChartRule::Card(kind)
                if self.host.proposals().is_some()
                    && self.host.chart_approval().of(kind) == Approve::Manual
                    && session.permissions.mode == Mode::AskBeforeRunningOrSpending =>
            {
                let mut strict = session.clone();
                strict.permissions.mode = Mode::AskBeforeEveryChange;
                policy::decide(&strict, &info.categories)
            }
            _ => policy::decide(&session, &info.categories),
        };
        // Chart edits wait on the canvas, or are made at once, as the setting says.
        if entry.chart == ChartRule::Canvas
            && decision == Decision::Ask
            && self.host.proposals().is_some()
        {
            decision = Decision::Allow;
        }
        match decision {
            Decision::Allow => {}
            Decision::Refuse => {
                return refuse(match session.permissions.mode {
                    Mode::ReadOnly => format!(
                        "{} changes things, and this session is read only",
                        info.name
                    ),
                    _ => format!("this session's token doesn't allow {}", info.name),
                });
            }
            Decision::Ask => {
                let preview = (entry.preview)(&cx, &params)?;
                summary = preview.summary.clone();
                let request = ApprovalRequest {
                    session: session.id,
                    project: session.root.clone(),
                    actor: session.actor.label(),
                    capability: info.name.clone(),
                    description: info.description.clone(),
                    categories: info.categories.clone(),
                    preview,
                };
                match self.host.approve(&request) {
                    None => {
                        return refuse(format!(
                            "{} needs the user's approval, and there is no one to ask here",
                            info.name
                        ));
                    }
                    Some(Approval::Reject) => {
                        record(Outcome::Rejected, &summary);
                        return Err(CallError::new(
                            ErrorKind::Refused,
                            format!("the user rejected {}", info.name),
                        ));
                    }
                    Some(Approval::Approve) => {}
                    Some(scoped) => {
                        if let Some(s) = self.sessions.lock().unwrap().get_mut(&session.id) {
                            s.permissions.grant(scoped, &info.categories);
                        }
                    }
                }
            }
        }
        let result = (entry.call)(&cx, params);
        match &result {
            Ok(v) => {
                let done = v
                    .get("summary")
                    .and_then(Value::as_str)
                    .map(String::from)
                    .unwrap_or(summary);
                record(Outcome::Done, &done);
            }
            Err(e) => record(Outcome::Failed, &e.message),
        }
        result
    }
}

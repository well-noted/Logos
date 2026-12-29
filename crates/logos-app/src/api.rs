//! The local API inside the app: the capability layer on the models
//! the user has open. Reads see the open documents as edited; edits apply to them as one undo
//! step labeled with the client's name and the editors follow; runs use the app's run
//! machinery, so the run strip and the view show them.
//!
//! Calls that need the user's approval wait for an approval card. Cards never take
//! focus or block the window: the front end lists them in a tray and announces them politely,
//! and the user answers when they choose. A client's first connection to a project asks the
//! same way, once; the answer is remembered in the settings, with any sorts of calls the user
//! chose to allow in advance for that client and project.
//!
//! An MCP client that gives the key of a local agent the user marked in Settings (`logos_api::local_clients`) is marked local for its session: projects whose data may
//! go only to local providers give it their data, under their grants.

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::mpsc::{Sender, channel};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use logos_capabilities::engine::{
    Access, ApplyResult, CommandResult, ExperimentProgress, Observed, RunRequest, RunResult,
};
use logos_capabilities::host::{ModelEdit, edit_file};
use logos_capabilities::reading;
use logos_capabilities::{
    ActivityEntry, AiSettings, Approval, ApprovalRequest, CallError, Category, Change, Engine,
    ErrorKind, Host, Layer, Mode, Permissions,
};
use logos_project::check::Environment;
use logos_protocol::ModelError;
use logos_syntax::Language;
use serde::{Deserialize, Serialize};
use serde_json::json;

use crate::session::{AppError, AppResult};
use crate::state::Core;

/// How long a card waits for an answer before the call is refused.
const WAIT: Duration = Duration::from_secs(30 * 60);

/// A question for the user: a call to approve, or a client's first connection to a project.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Card {
    pub id: u64,
    /// `call`, `connect`, or `result`: a run result the assistant would send to a provider
    /// elsewhere under local-only, which the user sends (approve) or withholds (reject).
    pub kind: String,
    /// The client's name.
    pub actor: String,
    /// The session the call belongs to; 0 for a connection.
    pub session: u64,
    pub project: Option<PathBuf>,
    pub capability: Option<String>,
    pub categories: Vec<Category>,
    pub summary: String,
    /// For an edit, the change it would make.
    pub change: Option<Change>,
    /// Whether "always allow" may cover this call; spending and network access always ask.
    pub can_allow_in_advance: bool,
    /// For a `result` card: exactly what would be sent.
    pub result: Option<String>,
}

/// The user's answer to a card.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Answer {
    Approve,
    Reject,
    /// Always allow for this session.
    Session,
    /// Always allow this sort of call.
    Sort,
}

/// Where a card's answer goes: the answer and "remember".
type Reply = Sender<(Answer, bool)>;

#[derive(Default)]
pub struct Approvals {
    pending: Mutex<HashMap<u64, (Card, Reply)>>,
    next: AtomicU64,
}

impl Approvals {
    /// Shows a card and waits for its answer: the answer and "remember", or `None` when no
    /// answer came in time or the client went away.
    pub(crate) fn ask(&self, core: &Core, mut card: Card) -> Option<(Answer, bool)> {
        card.id = self.next.fetch_add(1, Ordering::Relaxed) + 1;
        let id = card.id;
        let (tx, rx) = channel();
        self.pending.lock().unwrap().insert(id, (card.clone(), tx));
        (core.emit)(
            "approval-request",
            serde_json::to_value(&card).unwrap_or_default(),
        );
        let answer = rx.recv_timeout(WAIT).ok();
        self.pending.lock().unwrap().remove(&id);
        (core.emit)("approval-done", json!({ "id": id }));
        answer
    }

    pub fn answer(&self, id: u64, answer: Answer, remember: bool) -> AppResult<()> {
        let entry = self.pending.lock().unwrap().remove(&id);
        let (_, tx) = entry.ok_or_else(|| AppError::new("That request has already ended."))?;
        let _ = tx.send((answer, remember));
        Ok(())
    }

    pub fn pending(&self) -> Vec<Card> {
        let mut v: Vec<Card> = self
            .pending
            .lock()
            .unwrap()
            .values()
            .map(|(c, _)| c.clone())
            .collect();
        v.sort_by_key(|c| c.id);
        v
    }

    /// Withdraws the cards of sessions that have ended: their calls are refused.
    pub fn drop_ended(&self, open: &[u64]) {
        self.pending
            .lock()
            .unwrap()
            .retain(|_, (c, _)| c.kind != "call" || open.contains(&c.session));
    }
}

/// Asks the user whether a run result goes to the assistant's provider elsewhere, when the
/// project's data may go only to providers on this computer: the card
/// shows exactly what would be sent. `true` is Send; Withhold, or no answer, keeps it here.
pub fn ask_to_send(
    core: &Core,
    session: u64,
    project: &Path,
    r: &crate::assistant::HeldResult,
) -> bool {
    let card = Card {
        id: 0,
        kind: "result".into(),
        actor: "assistant".into(),
        session,
        project: Some(project_key(project)),
        capability: Some(r.capability.clone()),
        categories: Vec::new(),
        summary: format!("Send the result of {} to {}?", r.summary, r.provider),
        change: None,
        can_allow_in_advance: false,
        result: Some(r.content.clone()),
    };
    matches!(core.approvals.ask(core, card), Some((Answer::Approve, _)))
}

/// The key a project is remembered under: an absolute path without `.` or `..`.
fn project_key(p: &Path) -> PathBuf {
    logos_lsp::program::normalize(&std::path::absolute(p).unwrap_or_else(|_| p.to_path_buf()))
}

pub struct AppHost {
    core: Arc<Core>,
    activity: Mutex<Vec<ActivityEntry>>,
}

/// Starts the service for the app; it runs until the app exits.
pub fn new_layer(core: Arc<Core>) -> Arc<Layer> {
    Arc::new(Layer::new(Box::new(AppHost {
        core,
        activity: Mutex::new(Vec::new()),
    })))
}

pub fn start(core: Arc<Core>, layer: Arc<Layer>) -> std::io::Result<logos_api::Server> {
    let dir = logos_api::connection::folder()
        .ok_or_else(|| std::io::Error::other("no configuration folder for Logos"))?;
    let admitting = core.clone();
    let changes = core.clone();
    logos_api::Server::start(
        layer,
        logos_api::server::Config {
            host: "app".into(),
            connection_dir: dir,
            folder: None,
            admit: Box::new(move |h| admit(&admitting, h)),
            on_change: Some(Box::new(move || {
                // Called from inside the server; the list is read on another thread.
                let core = changes.clone();
                std::thread::spawn(move || {
                    let open: Vec<u64> = core
                        .api
                        .lock()
                        .unwrap()
                        .as_ref()
                        .map(|s| s.clients().iter().map(|c| c.session).collect())
                        .unwrap_or_default();
                    core.approvals.drop_ended(&open);
                    (core.emit)("api-clients", json!({}));
                });
            })),
        },
    )
}

/// Lets a client open a session: once per client and project the user is asked.
fn admit(core: &Core, h: &logos_api::protocol::Hello) -> Result<Permissions, String> {
    let project = h.project.as_deref().ok_or(
        "name the project folder in logos.hello (\"project\"), so the user can allow this \
         client for it",
    )?;
    let project = project_key(Path::new(project));
    if h.channel == "mcp" && !core.settings.lock().unwrap().ai().ai_features {
        return Err(
            "AI features are off in Logos's settings, so the app doesn't accept agent \
             connections. Commands run in a terminal are not affected."
                .into(),
        );
    }
    // Trust as a local agent comes from the key the user was given, never from the name.
    let local = logos_api::local_clients::check(
        logos_api::local_clients::folder().as_deref(),
        h.key.as_deref(),
    )?;
    let remembered = core
        .settings
        .lock()
        .unwrap()
        .api_client(&h.client, &project);
    let allowed = match remembered {
        Some(a) => a,
        None => {
            let how = match (&local, h.channel == "mcp") {
                (Some(l), true) => format!(
                    "as an agent (MCP), with the key of the local agent \"{}\"",
                    l.name
                ),
                (_, true) => "as an agent (MCP)".into(),
                (Some(l), false) => format!(
                    "through the local API, with the key of the local agent \"{}\"",
                    l.name
                ),
                (None, false) => "through the local API".into(),
            };
            let card = Card {
                id: 0,
                kind: "connect".into(),
                actor: h.client.clone(),
                session: 0,
                project: Some(project.clone()),
                capability: None,
                categories: Vec::new(),
                summary: format!("{} wants to work on {} {how}", h.client, project.display()),
                change: None,
                can_allow_in_advance: false,
                result: None,
            };
            match core.approvals.ask(core, card) {
                Some((Answer::Reject, _)) | None => {
                    return Err(format!(
                        "the user didn't allow {} for this project",
                        h.client
                    ));
                }
                Some(_) => {
                    core.settings
                        .lock()
                        .unwrap()
                        .allow_api_client(&h.client, &project, &[]);
                    core.save_settings();
                    Vec::new()
                }
            }
        }
    };
    Ok(Permissions {
        mode: Mode::AskBeforeEveryChange,
        allowed,
        local: local.map(|l| l.id),
        ..Permissions::default()
    })
}

/// A local agent as Settings shows it: never its key, which only `local_agent_add` returns.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct LocalAgentView {
    pub id: String,
    pub name: String,
    pub made_ms: u64,
    /// Whether a client is connected with its key now.
    pub connected: bool,
}

fn local_dir() -> AppResult<PathBuf> {
    logos_api::local_clients::folder()
        .ok_or_else(|| AppError::new("Logos has no configuration folder on this computer."))
}

/// The sessions connected with a local agent's key, with the agent's id.
fn connected_local(core: &Core) -> Vec<(u64, String)> {
    core.api
        .lock()
        .unwrap()
        .as_ref()
        .map(|s| {
            s.clients()
                .into_iter()
                .filter_map(|c| Some((c.session, c.local?)))
                .collect()
        })
        .unwrap_or_default()
}

/// The agents the user marked as local.
#[tauri::command]
pub fn local_agents(core: crate::state::CoreState) -> AppResult<Vec<LocalAgentView>> {
    let connected = connected_local(&core);
    Ok(logos_api::local_clients::list(&local_dir()?)
        .into_iter()
        .map(|c| LocalAgentView {
            connected: connected.iter().any(|(_, id)| *id == c.id),
            id: c.id,
            name: c.name,
            made_ms: c.made_ms,
        })
        .collect())
}

/// Marks a new agent as local and returns its key, shown once; only its hash is kept.
#[tauri::command]
pub fn local_agent_add(name: String) -> AppResult<serde_json::Value> {
    let (c, key) = logos_api::local_clients::add(&local_dir()?, &name)
        .map_err(|e| AppError::new(e.to_string()))?;
    Ok(json!({ "id": c.id, "name": c.name, "key": key }))
}

/// Removes a mark: its key stops working, and a client connected with it is disconnected, so
/// it gets no more data as a local agent.
#[tauri::command]
pub fn local_agent_remove(core: crate::state::CoreState, id: String) -> AppResult<()> {
    logos_api::local_clients::remove(&local_dir()?, &id)
        .map_err(|e| AppError::new(e.to_string()))?;
    let sessions: Vec<u64> = connected_local(&core)
        .into_iter()
        .filter(|(_, l)| *l == id)
        .map(|(s, _)| s)
        .collect();
    if let Some(server) = core.api.lock().unwrap().as_ref() {
        for s in sessions {
            server.disconnect(s);
        }
    }
    Ok(())
}

fn engine_error(e: impl std::fmt::Display) -> CallError {
    CallError::new(ErrorKind::Engine, e.to_string())
}

fn app_error(e: AppError) -> CallError {
    CallError::new(ErrorKind::Engine, e.message)
}

impl AppHost {
    fn sessions(&self) -> Result<Arc<crate::session::Sessions>, CallError> {
        self.core.sessions().map_err(app_error)
    }

    /// The open model with this file. Running needs the model open in the app, so the user
    /// sees what runs.
    fn open_id(&self, model: &Path) -> Result<u64, CallError> {
        self.sessions()?.id_of(model).ok_or_else(|| {
            CallError::new(
                ErrorKind::Engine,
                format!(
                    "{} isn't open in Logos; open it in the app to run it",
                    model.display()
                ),
            )
        })
    }
}

impl Host for AppHost {
    fn text(&self, path: &Path) -> Option<String> {
        if path
            .extension()
            .is_some_and(|e| e.eq_ignore_ascii_case("ipynb"))
        {
            return self.core.notebooks.text(path);
        }
        self.sessions()
            .ok()
            .and_then(|s| s.text_of(path))
            .or_else(|| std::fs::read_to_string(path).ok())
    }

    fn edit_notebook(
        &self,
        notebook: &Path,
        actor: &str,
        edit: logos_capabilities::host::NotebookEdit<'_>,
    ) -> Result<Change, CallError> {
        let project_dir = notebook.parent().unwrap_or(Path::new("."));
        let (change, _) =
            self.core
                .notebooks
                .edit_as(notebook, project_dir, actor, &self.core.emit, edit)?;
        Ok(change)
    }

    fn run_notebook(
        &self,
        notebook: &Path,
        project_dir: &Path,
        index: Option<usize>,
        actor: &str,
    ) -> Result<Vec<logos_capabilities::notebook::NotebookCell>, CallError> {
        let (cells, _) =
            self.core
                .notebooks
                .run(notebook, project_dir, index, actor, &self.core.emit)?;
        Ok(cells)
    }

    fn language(&self, extensions: &[String]) -> Option<Arc<Language>> {
        self.core.language_table(extensions)
    }

    fn compile(&self, model: &Path, code: &str) -> Option<Vec<ModelError>> {
        let sessions = self.sessions().ok()?;
        let id = sessions.id_of(model)?;
        let session = sessions.get(id).ok()?;
        let ws = session.workspace();
        Some(session.bridge().check(ws, code).ok()?.errors)
    }

    fn environment(&self, project_dir: &Path) -> Box<dyn Environment + '_> {
        crate::workspace::project::environment(
            project_dir,
            self.core.passphrase.lock().unwrap().clone(),
        )
    }

    fn ai(&self) -> AiSettings {
        self.core.settings.lock().unwrap().ai()
    }

    fn confirmations(&self) -> Option<PathBuf> {
        crate::assistant::confirmations()
    }

    fn approve(&self, r: &ApprovalRequest) -> Option<Approval> {
        let card = Card {
            id: 0,
            kind: "call".into(),
            actor: r.actor.clone(),
            session: r.session,
            project: r.project.as_deref().map(project_key),
            capability: Some(r.capability.clone()),
            categories: r.categories.clone(),
            summary: r.preview.summary.clone(),
            change: r.preview.change.clone(),
            can_allow_in_advance: r.categories.iter().all(|c| c.can_be_allowed_in_advance()),
            result: None,
        };
        let (answer, remember) = self.core.approvals.ask(&self.core, card)?;
        Some(match answer {
            Answer::Approve => Approval::Approve,
            Answer::Reject => Approval::Reject,
            Answer::Session => Approval::AllowSession,
            Answer::Sort => {
                if remember && let Some(project) = &r.project {
                    let sorts: Vec<Category> = r
                        .categories
                        .iter()
                        .copied()
                        .filter(|c| c.can_be_allowed_in_advance() && *c != Category::Read)
                        .collect();
                    self.core.settings.lock().unwrap().allow_api_client(
                        &r.actor,
                        &project_key(project),
                        &sorts,
                    );
                    self.core.save_settings();
                }
                Approval::AllowSort { remember }
            }
        })
    }

    fn edit_model(
        &self,
        model: &Path,
        actor: &str,
        edit: ModelEdit,
    ) -> Result<(String, String), CallError> {
        let sessions = self.sessions().ok();
        match sessions.as_ref().and_then(|s| s.id_of(model)) {
            Some(id) => {
                let mut failed: Option<CallError> = None;
                let r = sessions.unwrap().edit_as(id, actor, &mut |m| {
                    edit(m).map_err(|e| {
                        let msg = e.message.clone();
                        failed = Some(e);
                        msg
                    })
                });
                match (r, failed) {
                    (Ok(texts), _) => Ok(texts),
                    (Err(_), Some(e)) => Err(e),
                    (Err(e), None) => Err(CallError::failed(e.message)),
                }
            }
            // Not open: the file on disk, as `logos serve` does.
            None => edit_file(model, edit),
        }
    }

    fn proposals(&self) -> Option<&logos_capabilities::proposals::ProposalStore> {
        Some(&self.core.proposals)
    }

    fn chart_approval(&self) -> logos_capabilities::ChartApproval {
        self.core.settings.lock().unwrap().chart_approval()
    }

    fn chart_defaults(&self) -> Option<logos_project::flow::concept::ChartSettings> {
        Some(
            self.core
                .settings
                .lock()
                .unwrap()
                .chart_defaults()
                .unwrap_or_default(),
        )
    }

    fn proposals_changed(&self, model: &Path, chart: &str) {
        if let Some(id) = self.sessions().ok().and_then(|s| s.id_of(model)) {
            (self.core.emit)(
                "flow-proposals",
                serde_json::json!({ "id": id, "chart": chart }),
            );
        }
    }

    fn chart_edited(&self, model: &Path, e: &logos_capabilities::ChartEdited) {
        if let Some(id) = self.sessions().ok().and_then(|s| s.id_of(model)) {
            (self.core.emit)(
                "flow-chart-edited",
                serde_json::json!({
                    "id": id,
                    "chart": e.chart,
                    "actor": e.actor,
                    "before": e.before,
                    "summary": e.summary,
                    "blocks": e.blocks,
                    "edges": e.edges,
                }),
            );
        }
    }

    fn record(&self, entry: ActivityEntry) {
        (self.core.emit)(
            "api-activity",
            serde_json::to_value(&entry).unwrap_or_default(),
        );
        let mut a = self.activity.lock().unwrap();
        a.push(entry);
        let extra = a.len().saturating_sub(1000);
        a.drain(..extra);
    }

    fn activity(&self) -> Vec<ActivityEntry> {
        self.activity.lock().unwrap().clone()
    }

    fn engine(&self) -> Option<&dyn Engine> {
        Some(self)
    }
}

impl Engine for AppHost {
    fn command(
        &self,
        model: &Path,
        command: &str,
        _actor: &str,
    ) -> Result<CommandResult, CallError> {
        let id = self.open_id(model)?;
        let (output, ticks) = self
            .sessions()?
            .command_capture(id, command)
            .map_err(app_error)?;
        Ok(CommandResult { output, ticks })
    }

    fn run(&self, model: &Path, r: &RunRequest, _actor: &str) -> Result<RunResult, CallError> {
        let id = self.open_id(model)?;
        let (f, output) = self
            .sessions()?
            .run_for(id, &r.command, r.ticks, r.until.clone())
            .map_err(app_error)?;
        Ok(RunResult {
            iterations: f.iterations,
            reason: match f.reason.as_str() {
                "completed" => "ticks".to_owned(),
                other => other.to_owned(),
            },
            ticks: f.ticks,
            error: f.error.map(|e| {
                e.get("message")
                    .and_then(|m| m.as_str())
                    .map(String::from)
                    .unwrap_or_else(|| e.to_string())
            }),
            output,
        })
    }

    fn observe(
        &self,
        model: &Path,
        reporters: &[String],
        access: Access,
    ) -> Result<Vec<Observed>, CallError> {
        let sessions = self.sessions()?;
        let id = self.open_id(model)?;
        let session = sessions.get(id).map_err(app_error)?;
        let ws = session.workspace();
        let ask = |reporters: &[String]| {
            let names: Vec<&str> = reporters.iter().map(String::as_str).collect();
            let r = session.bridge().observe(ws, &names).map_err(engine_error)?;
            Ok(reporters
                .iter()
                .zip(r.values)
                .map(|(reporter, v)| match v {
                    Ok(v) => Observed {
                        reporter: reporter.clone(),
                        value: Some(logos_protocol::display::display(&v, None)),
                        error: None,
                    },
                    Err(e) => Observed {
                        reporter: reporter.clone(),
                        value: None,
                        error: Some(e.message),
                    },
                })
                .collect())
        };
        match access {
            Access::Run => ask(reporters),
            Access::Read => reading::observe(reporters, &session.names(), ask),
        }
    }

    fn snapshot(&self, model: &Path, _access: Access) -> Result<Vec<u8>, CallError> {
        // The model is open in the app, so its `startup` ran when the user opened it.
        // NetLogo's own PNG of its own drawing; `export-view` draws no random numbers.
        let sessions = self.sessions()?;
        let id = self.open_id(model)?;
        let session = sessions.get(id).map_err(app_error)?;
        let ws = session.workspace();
        let file =
            std::env::temp_dir().join(format!("logos-app-view-{}-{id}.png", std::process::id()));
        let command = format!(
            "export-view {}",
            logos_nlogox::widgets::netlogo_string(&file.to_string_lossy())
        );
        session
            .bridge()
            .command_with_timeout(ws, &command, std::time::Duration::from_secs(60))
            .map_err(engine_error)?;
        let png = std::fs::read(&file).map_err(engine_error);
        let _ = std::fs::remove_file(&file);
        png
    }

    fn apply(&self, model: &Path, dry_run: bool, _actor: &str) -> Result<ApplyResult, CallError> {
        let sessions = self.sessions()?;
        let id = self.open_id(model)?;
        let losses = |r: &logos_protocol::RecompileResult| {
            r.losses
                .iter()
                .map(|l| format!("{} {}", l.kind, l.name.to_lowercase()))
                .collect::<Vec<_>>()
        };
        let check = sessions.apply_check(id).map_err(app_error)?;
        if dry_run {
            return Ok(ApplyResult {
                applied: false,
                losses: losses(&check),
                errors: Vec::new(),
            });
        }
        let view = sessions.apply(id).map_err(app_error)?;
        (self.core.emit)(
            "model-applied",
            json!({ "model": id, "compiled": view.compiled, "errors": view.errors }),
        );
        Ok(ApplyResult {
            applied: view.compiled,
            losses: losses(&check),
            errors: view.errors.into_iter().map(|e| e.message).collect(),
        })
    }

    fn experiment_start(
        &self,
        model: &Path,
        experiment: &str,
        workers: Option<usize>,
        resume: bool,
        _actor: &str,
    ) -> Result<String, CallError> {
        // As the experiment editor's Run does: the model as saved, the Logos-only settings
        // from the experiments file.
        let sessions = self.sessions()?;
        if let Some(id) = sessions.id_of(model)
            && sessions.get(id).map_err(app_error)?.is_dirty()
        {
            return Err(CallError::failed(
                "save the model first: experiments run the model file as it is on disk",
            ));
        }
        let config = self.core.netlogo_config();
        let mut settings = crate::experiments::SettingsFile::load(model).get(experiment);
        if let Some(n) = workers {
            settings.workers = n;
        }
        let dir = model.parent().unwrap_or(Path::new(""));
        let resume = if resume {
            Some(
                logos_experiment::results::newest(dir, experiment).ok_or_else(|| {
                    CallError::not_found(format!(
                        "experiment {experiment} has no results to resume"
                    ))
                })?,
            )
        } else {
            None
        };
        let req = crate::experiments::StartRequest {
            model: model.to_path_buf(),
            experiment: experiment.into(),
            settings,
            resume,
            replay: None,
            out_dir: None,
            config,
            passphrase: self.core.passphrase.lock().unwrap().clone(),
            engine: self.core.store.load().engine_kind(),
            on_netlogo: self.core.sessions().is_ok_and(|s| s.on_netlogo(model)),
            parallel: self.core.store.load().parallel(),
            gpu: self.core.store.load().gpu(),
            jit: self.core.store.load().jit(),
            netlogo_let_quirk: self.core.store.load().netlogo_let_quirk(),
            python: self.core.store.load().python(),
        };
        let id = self
            .core
            .studies
            .start(req, self.core.emit.clone())
            .map_err(app_error)?;
        Ok(id.to_string())
    }

    fn experiment_start_design(
        &self,
        model: &Path,
        experiment: &str,
        design: &logos_experiment::design::Design,
        out_dir: &Path,
        _actor: &str,
    ) -> Result<String, CallError> {
        // One wave of a calibration, as the Calibration section of the experiment editor runs it.
        let sessions = self.sessions()?;
        if let Some(id) = sessions.id_of(model)
            && sessions.get(id).map_err(app_error)?.is_dirty()
        {
            return Err(CallError::failed(
                "save the model first: calibration runs the model file as it is on disk",
            ));
        }
        let mut settings = crate::experiments::SettingsFile::load(model).get(experiment);
        settings.design = design.clone();
        let req = crate::experiments::StartRequest {
            model: model.to_path_buf(),
            experiment: experiment.into(),
            settings,
            resume: None,
            replay: None,
            out_dir: Some(out_dir.to_path_buf()),
            config: self.core.netlogo_config(),
            passphrase: self.core.passphrase.lock().unwrap().clone(),
            engine: self.core.store.load().engine_kind(),
            on_netlogo: self.core.sessions().is_ok_and(|s| s.on_netlogo(model)),
            parallel: self.core.store.load().parallel(),
            gpu: self.core.store.load().gpu(),
            jit: self.core.store.load().jit(),
            netlogo_let_quirk: self.core.store.load().netlogo_let_quirk(),
            python: self.core.store.load().python(),
        };
        let id = self
            .core
            .studies
            .start(req, self.core.emit.clone())
            .map_err(app_error)?;
        Ok(id.to_string())
    }

    fn experiment_progress(&self, id: &str) -> Result<ExperimentProgress, CallError> {
        let n: u64 = id
            .parse()
            .map_err(|_| CallError::not_found(format!("no experiment {id}")))?;
        let v = self
            .core
            .studies
            .get(n)
            .map_err(|e| CallError::not_found(e.message))?;
        Ok(ExperimentProgress {
            state: v.state,
            done: v.done as u64,
            failed: v.failed as u64,
            total: v.total as u64,
            results: v.out_dir.to_string_lossy().replace('\\', "/"),
        })
    }

    fn experiment_stop(&self, id: &str) -> Result<(), CallError> {
        let n: u64 = id
            .parse()
            .map_err(|_| CallError::not_found(format!("no experiment {id}")))?;
        self.core
            .studies
            .stop(n)
            .map_err(|e| CallError::not_found(e.message))
    }
}

//! Open models and the run bridge behind them.
//!
//! One run bridge serves every open model. Each model has an interactive workspace. A
//! dispatcher thread is the only reader of the bridge's notifications and data frames, and
//! routes them to the model whose workspace they belong to.
//!
//! Protocol 1 does the work of a forever button: one bridge run per press, with commands sent
//! during it run between two iterations, the speed slider and "on ticks" changed in place,
//! "Pause when" as the run's stop condition, snapshots after commands, plots, and Apply
//! without reopening the model.

use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicU8, AtomicU64, Ordering};
use std::sync::{Arc, Condvar, Mutex};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use logos_bridge_client::{Bridge, ClientError};
use logos_capabilities::outline::{OutlineEntry, outline};
use logos_nlogox::widgets::{AgentKind, WidgetData};
use logos_nlogox::{Nlogox, Widget, WidgetValue};
use logos_project::{EngineKind, background};
use logos_protocol::{
    AgentFrame, DataFrame, NlValue, ObserveStream, OpenResult, RecompileResult, RunOptions,
    RunSettings, RunStreams, SnapshotSpec, StreamRate, StreamUpdate, ViewFrame, WorkspaceId,
};
use serde::Serialize;
use serde_json::{Value as Json, json};

use crate::values;
use crate::view3d::overlay::{self, Overlay};

/// Sends an event to the front end: (event name, payload).
pub type Emit = Arc<dyn Fn(&str, Json) + Send + Sync>;
/// Sends a binary message (a view or agent frame) to a model's view.
pub type FrameSink = Arc<dyn Fn(Vec<u8>) + Send + Sync>;

/// How long to wait for a run that was asked to stop.
const STOP_TIMEOUT: Duration = Duration::from_secs(30);
/// Monitors are sent to the front end at most this often during a run.
const MONITOR_INTERVAL: Duration = Duration::from_millis(50);
/// View overlays are sampled at most this often (docs/view-overlays.md).
const OVERLAY_INTERVAL: Duration = Duration::from_millis(100);

/// When the view is drawn during a run, as the Interface tab's view-updates choice says.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ViewUpdates {
    /// After each iteration of a forever button.
    Iteration = 0,
    /// After an iteration that changed the tick counter (NetLogo's "on ticks").
    Ticks = 1,
    /// After each iteration and while it runs (NetLogo's "continuous"); on the native
    /// engine only, and per iteration on NetLogo.
    Continuous = 2,
}

impl ViewUpdates {
    fn of(n: u8) -> ViewUpdates {
        match n {
            1 => ViewUpdates::Ticks,
            2 => ViewUpdates::Continuous,
            _ => ViewUpdates::Iteration,
        }
    }

    /// The choice the front end names (`"iteration"`, `"ticks"`, `"continuous"`); without a
    /// name, the older on-ticks switch.
    pub fn named(name: Option<&str>, on_ticks: bool) -> ViewUpdates {
        match name {
            Some("continuous") => ViewUpdates::Continuous,
            Some("ticks") => ViewUpdates::Ticks,
            Some(_) => ViewUpdates::Iteration,
            None if on_ticks => ViewUpdates::Ticks,
            None => ViewUpdates::Iteration,
        }
    }
}

/// An error shown to the user. Compile errors carry the span NetLogo reported.
#[derive(Debug, Clone, Serialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct AppError {
    pub message: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub span: Option<(u64, u64)>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub detail: Option<String>,
}

impl AppError {
    pub fn new(message: impl Into<String>) -> AppError {
        AppError {
            message: message.into(),
            span: None,
            detail: None,
        }
    }
}

impl From<ClientError> for AppError {
    fn from(e: ClientError) -> AppError {
        match e {
            ClientError::Rpc(rpc) => {
                let span = rpc.data.as_ref().and_then(|d| {
                    let s = d.get("span")?;
                    Some((s.get("start")?.as_u64()?, s.get("end")?.as_u64()?))
                });
                let detail = rpc.data.as_ref().and_then(|d| {
                    let agent = d.get("agent").and_then(Json::as_str);
                    let procedure = d.get("procedure").and_then(Json::as_str);
                    match (agent, procedure) {
                        (None, None) => None,
                        (a, p) => Some(format!(
                            "{}{}",
                            a.map(|a| format!("error while {a} running "))
                                .unwrap_or_default(),
                            p.map(|p| format!("called by {p}")).unwrap_or_default()
                        )),
                    }
                });
                AppError {
                    message: rpc.message,
                    span,
                    detail,
                }
            }
            other => AppError::new(other.to_string()),
        }
    }
}

impl From<String> for AppError {
    fn from(s: String) -> AppError {
        AppError::new(s)
    }
}

pub type AppResult<T> = Result<T, AppError>;

/// A finished bridge run, as the dispatcher saw it.
#[derive(Debug, Clone)]
pub struct Finished {
    pub reason: String,
    pub ticks: Option<f64>,
    pub error: Option<Json>,
    pub iterations: u64,
}

/// Run ends the dispatcher has seen, for whoever waits for them.
#[derive(Default)]
struct Finishes {
    done: Mutex<HashMap<(u64, u64), Finished>>,
    changed: Condvar,
}

impl Finishes {
    fn put(&self, ws: u64, run: u64, f: Finished) {
        self.done.lock().unwrap().insert((ws, run), f);
        self.changed.notify_all();
    }

    fn wait(&self, ws: u64, run: u64, timeout: Duration) -> Option<Finished> {
        let deadline = Instant::now() + timeout;
        let mut done = self.done.lock().unwrap();
        loop {
            if let Some(f) = done.remove(&(ws, run)) {
                return Some(f);
            }
            let left = deadline.saturating_duration_since(Instant::now());
            if left.is_zero() {
                return None;
            }
            done = self.changed.wait_timeout(done, left).unwrap().0;
        }
    }
}

/// A forever button's run.
#[derive(Debug, Clone)]
struct ForeverRun {
    button: Option<usize>,
    /// The bridge's run number; 0 until the run has started.
    run: u64,
}

/// The forever run in progress, if any.
#[derive(Default)]
struct RunControl {
    active: Option<ForeverRun>,
}

/// The document side of a model: the file as edited, and what is saved.
struct Doc {
    nlogox: Nlogox,
    saved_text: String,
    /// The code the interactive workspace was last compiled with.
    applied_code: String,
    /// The widgets' global variables when the workspace was last compiled.
    applied_globals: Vec<String>,
    /// The view's world (corners and patch size) the workspace was last given: when the
    /// model's view says something else, Apply resizes the workspace's world to match.
    applied_world: Option<([i32; 4], f64)>,
    /// The plots (their names, pens and code) the workspace was last given: a plot added or
    /// changed in the interface after that is not in the workspace until it is rebuilt with it.
    applied_plots: String,
    /// File texts before each edit (code, info, interface, experiments), for one undo history
    /// per model; most recent last.
    history: crate::workspace::history::History,
    /// The file's modification time and size when it was last read or written, to notice
    /// changes made by other programs.
    disk: Option<(SystemTime, u64)>,
}

fn disk_stamp(path: &Path) -> Option<(SystemTime, u64)> {
    let m = std::fs::metadata(path).ok()?;
    Some((m.modified().ok()?, m.len()))
}

/// What NetLogo 7.0.4 writes for File > New: the default view, the shape
/// library, the link shapes, no code.
const NEW_MODEL: &str = include_str!("new_model.nlogox");

/// Writes the model's current text to `path`, and returns that text.
fn write_doc(doc: &Doc, path: &Path) -> AppResult<String> {
    let text = doc.nlogox.text().to_string();
    crate::settings::write_atomically(path, text.as_bytes())
        .map_err(|e| AppError::new(format!("{}: {e}", path.display())))?;
    Ok(text)
}

/// Whether two paths name the same file; the second need not exist yet.
fn same_file(a: &Path, b: &Path) -> bool {
    a == b || matches!((a.canonicalize(), b.canonicalize()), (Ok(x), Ok(y)) if x == y)
}

/// A model file changed on disk.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct DiskChange {
    pub id: u64,
    /// Whether the model has unsaved edits here. Either way nothing is reloaded until the
    /// user says so: the model open here, and the one that runs, stay as they were.
    pub dirty: bool,
    /// The file is gone (deleted or moved).
    pub missing: bool,
    /// When the file changed, in milliseconds since 1970.
    pub modified_ms: Option<u64>,
}

pub struct Session {
    pub id: u64,
    pub path: PathBuf,
    /// A new model that has no file of its own yet: `path` is a scratch file the engine opened,
    /// the view reports no path, and only Save As keeps it.
    pub untitled: bool,
    /// The bridge the model's workspace is on: NetLogo's or the native engine's.
    bridge: Arc<Bridge>,
    /// Which engine that is.
    pub engine: EngineKind,
    workspace: Mutex<WorkspaceId>,
    doc: Mutex<Doc>,
    /// The model can't be saved where it is ([`read_only_place`], checked when it opened).
    read_only: bool,
    frames: Mutex<Option<FrameSink>>,
    /// The turtles and links of the latest agent frame, for the 3D view (`agent_state`).
    last_agents: Mutex<Option<crate::view3d::landscape::AgentsLite>>,
    run: Mutex<RunControl>,
    /// Serializes commands, snapshots and run starts for this model.
    ops: Mutex<()>,
    /// The speed slider, 0..=100; 100 is full speed, 50 NetLogo's normal speed.
    speed: AtomicU64,
    /// When the view's frames are sent ([`ViewUpdates`], as a number).
    view_updates: AtomicU8,
    /// The 3D tab's player follows a run's ticks (`model_watch_ticks`): a run of a model with nothing else to observe observes `ticks`,
    /// and a model with no monitors gets `model-ticks` as the run goes. It only changes what is read.
    watch_ticks: AtomicBool,
    /// "Pause when": a reporter that ends a forever run when it reports true.
    pause_when: Mutex<Option<String>>,
    last_monitors: Mutex<Instant>,
    last_ticks: Mutex<Option<f64>>,
    /// While a client of the local API runs a command, what the model prints, collected by
    /// the dispatcher as well as shown in the Command Center.
    capture: Mutex<Option<String>>,
    /// Watching the flow from the Flowchart.
    flow_watch: Mutex<Option<FlowWatch>>,
    /// The view overlays the applied code declares, and the declarations it couldn't read.
    overlays: Mutex<Arc<(Vec<Overlay>, Vec<overlay::Problem>)>>,
    /// The world's bounds and the agent frame's sequence to sample the overlays for next.
    overlay_pending: Mutex<Option<(overlay::Bounds, u64)>>,
    /// The world's bounds in the latest agent frame, for sampling at a run's view frames.
    overlay_bounds: Mutex<Option<overlay::Bounds>>,
    /// Whether a thread is sampling the overlays.
    overlay_sampling: AtomicBool,
    /// When the next sample may start.
    overlay_next: Mutex<Instant>,
    /// The recording under way on NetLogo ([`NetLogoRecording`]); the native engine keeps its
    /// own.
    netlogo_recording: Mutex<Option<NetLogoRecording>>,
    /// A run's journal is being replayed in the view (`mouse::Sessions::replay`).
    replaying: AtomicBool,
}

/// A recording of a model that runs on NetLogo: the Java bridge writes NetLogo's own
/// `export-view` of each frame to `spool`, and when the recording ends the app encodes it into
/// the file `spec` names with the native recorder's encoder (`recorder::encode_spool`), so
/// both engines make the same kind of file, with the same limits and summary
/// (docs/record-run-netlogo-design.md).
struct NetLogoRecording {
    spec: logos_native_bridge::recorder::RecordSpec,
    spool: PathBuf,
}

/// Watching the flow: the workspace runs a copy of the code with step
/// markers (`logos_project::flow::watch`), and each observation also reads the Flowchart's
/// reporters. The model and its file are unchanged.
#[derive(Clone)]
pub struct FlowWatch {
    pub language: Arc<logos_syntax::Language>,
    /// Entry procedures, upper case.
    pub entries: Vec<String>,
    /// Reporters the Flowchart shows on its blocks.
    pub reporters: Vec<String>,
}

#[cfg(test)]
#[path = "session_watch_tests.rs"]
mod watch_tests;

/// Where the speed slider starts for a model: the middle, NetLogo's normal speed (one view frame a
/// tick at the view's frame rate, `logos_native_bridge::pace`), as NetLogo opens every model. It
/// paces only the app's interactive runs; experiments, headless runs and the speed tool run
/// without it.
pub const DEFAULT_SPEED: u64 = 50;

/// The pause after each step while watching: none from NetLogo's normal speed up, then up to
/// 1.5 s a step as the slider goes down.
fn flow_pause(speed: u64) -> f64 {
    if speed >= 50 {
        0.0
    } else {
        (50 - speed) as f64 / 50.0 * 1.5
    }
}

/// One monitor's value.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct MonitorValue {
    pub index: usize,
    pub text: String,
    pub error: bool,
}

/// What the front end needs to show an open model.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ModelView {
    pub id: u64,
    pub path: PathBuf,
    pub name: String,
    pub version: Option<String>,
    pub widgets: Vec<Widget>,
    pub code: String,
    /// The `; @view3d` hint lines of the `.nls` files the code includes, for the 3D tab to read beside the model's own (an edit
    /// changes only the model's own code).
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub view_hint_lines: Vec<String>,
    pub info: String,
    pub compiled: bool,
    pub errors: Vec<AppError>,
    pub dirty: bool,
    /// The engine the model runs on: `native` or `netlogo`.
    pub engine: &'static str,
    /// Opened from a Logos assignment that turns the assistant off: the front end shows
    /// no assistant for it, and the host refuses its requests.
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub assistant_off: bool,
    /// The model can't be saved where it is: its folder (NetLogo's Models Library under
    /// Program Files, say) or the file is read-only. Saving, experiments and their results
    /// need a copy elsewhere, which the front end offers.
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub read_only: bool,
}

/// Whether `model` can't be saved where it is: the file is marked read-only, or its folder
/// refuses a new file (a probe, removed at once). A folder that can't be checked counts as
/// writable, so the answer never blocks a save that would work.
pub fn read_only_place(model: &Path) -> bool {
    if std::fs::metadata(model).is_ok_and(|m| m.permissions().readonly()) {
        return true;
    }
    let Some(dir) = model.parent().filter(|d| d.is_dir()) else {
        return false;
    };
    let stamp = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_nanos())
        .unwrap_or_default();
    let probe = dir.join(format!(".logos-write-check-{}-{stamp}", std::process::id()));
    match std::fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(&probe)
    {
        Ok(file) => {
            drop(file);
            let _ = std::fs::remove_file(&probe);
            false
        }
        Err(e) => e.kind() == std::io::ErrorKind::PermissionDenied,
    }
}

/// A model's settings by variable, as a kept run sets them again.
pub type Settings = Vec<(String, logos_landscape_record::SetValue)>;

/// Which engine a model opens on: the model's project's `[engine] kind`, else the
/// Engine setting.
pub type ChooseEngine = Arc<dyn Fn(&Path) -> EngineKind + Send + Sync>;

/// Parallel mode ("off", "exact" or "fast"), GPU diffusion and machine code for a model on the
/// native engine: its project's `[engine]` keys, else the Settings; NetLogo's reporter input bug
/// as Settings has it; and the Pythons
/// its `py` extension uses.
pub type NativeOptions = Arc<
    dyn Fn(
            &Path,
        ) -> (
            String,
            bool,
            bool,
            bool,
            logos_experiment::native::PythonSetting,
        ) + Send
        + Sync,
>;

/// Starts NetLogo's bridge, the first time a model needs it; the error says why it can't.
pub type StartNetLogo = Arc<dyn Fn() -> Result<Arc<Bridge>, String> + Send + Sync>;

/// Whether NetLogo was found, so a model can reopen on it, without starting it.
pub type NetLogoFound = Arc<dyn Fn() -> bool + Send + Sync>;

pub struct Sessions {
    /// The native engine's bridge, which runs in this process and needs neither NetLogo nor
    /// Java.
    native: Arc<Bridge>,
    /// NetLogo's bridge, once it has started.
    netlogo: Mutex<Option<Arc<Bridge>>>,
    choose: ChooseEngine,
    start_netlogo: StartNetLogo,
    emit: Emit,
    models: Mutex<HashMap<u64, Arc<Session>>>,
    finishes: Arc<Finishes>,
    next_id: AtomicU64,
    quit: Arc<AtomicBool>,
    /// Passes the dispatcher has finished, so a caller can wait until notifications that came
    /// before a response have been handled.
    passes: Arc<(Mutex<u64>, Condvar)>,
    /// Where the model that last started a command or run is noted, for the language model
    /// calls it makes.
    llm_owner: Mutex<Option<Arc<Mutex<Option<PathBuf>>>>>,
    native_options: Mutex<Option<NativeOptions>>,
    netlogo_found: Mutex<Option<NetLogoFound>>,
    /// Models the user reopened on NetLogo after a native run stopped: they open on
    /// NetLogo, and their experiments run there, until Logos restarts.
    on_netlogo: Mutex<HashSet<PathBuf>>,
    /// Where untitled models' scratch files live; removed with the sessions.
    scratch: Mutex<Option<tempfile::TempDir>>,
}

fn now_ms() -> f64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs_f64() * 1000.0)
        .unwrap_or(0.0)
}

/// Common header of a binary message to the front end, 32 bytes: kind (u8), 7 bytes padding,
/// sequence (u64), ticks (f64, NaN before `reset-ticks`), time sent (f64, ms since the epoch).
pub(crate) fn header(out: &mut Vec<u8>, kind: u8, sequence: u64, ticks: Option<f64>) {
    logos_interface::frames::header(out, kind, sequence, ticks, now_ms());
}

/// A view frame as the window reads it (`logos_interface::frames`, shared with a model exported
/// as a web page).
pub fn encode_view(v: &ViewFrame) -> Vec<u8> {
    logos_interface::frames::encode_view(v, now_ms())
}

/// Agent state as the window reads it (`logos_interface::frames`).
pub fn encode_agents(a: &AgentFrame) -> Vec<u8> {
    logos_interface::frames::encode_agents(a, now_ms())
}

// The commands a button runs and a widget's new value sets: shared with a model exported as a
// web page, so the two give the same commands.
pub use logos_interface::{for_agents, set_command, widget_value_of};

/// The value a slider, switch, chooser or input box holds in the model file.
pub fn current_value(data: &WidgetData) -> Option<WidgetValue> {
    Some(match data {
        WidgetData::Slider { value, .. } => WidgetValue::Number(*value),
        WidgetData::Switch { on, .. } => WidgetValue::Bool(*on),
        WidgetData::Chooser { current, .. } => WidgetValue::Choice(*current),
        WidgetData::Input { value, .. } => WidgetValue::Text(value.clone()),
        _ => return None,
    })
}

impl Session {
    pub fn workspace(&self) -> WorkspaceId {
        *self.workspace.lock().unwrap()
    }

    /// The bridge the model is on, which stays the same when the engine starts again.
    pub(crate) fn bridge(&self) -> Arc<Bridge> {
        self.bridge.clone()
    }

    /// The names of the program the workspace runs, for a session that may only read. A
    /// workspace in a run can't be asked for them, so then they are read from the code it was
    /// given.
    pub fn names(&self) -> logos_capabilities::reading::ModelNames {
        use logos_capabilities::reading::ModelNames;
        if let Ok(p) = self.bridge.program(self.workspace()) {
            return ModelNames::of_program(&p);
        }
        let doc = self.doc.lock().unwrap();
        let native = self.engine == EngineKind::Native;
        let view = native.then(|| logos_syntax::native::view(&doc.applied_code));
        let code = view.as_ref().map_or(doc.applied_code.as_str(), |v| &v.code);
        ModelNames::of_code(&logos_syntax::structure_of([code]), &doc.applied_globals)
    }

    /// The model's code as edited (the Code tab).
    pub fn code(&self) -> String {
        self.doc.lock().unwrap().nlogox.code().unwrap_or_default()
    }

    pub fn widgets(&self) -> Vec<Widget> {
        self.doc.lock().unwrap().nlogox.typed_widgets()
    }

    /// The model file as edited.
    pub fn nlogox(&self) -> Nlogox {
        self.doc.lock().unwrap().nlogox.clone()
    }

    /// (widget index, reporter, precision) of every monitor with a reporter.
    fn monitors(&self) -> Vec<(usize, String, i32)> {
        self.widgets()
            .into_iter()
            .filter_map(|w| match w.data {
                WidgetData::Monitor {
                    source, precision, ..
                } if !source.trim().is_empty() => Some((w.index, source, precision)),
                _ => None,
            })
            .collect()
    }

    /// (widget index, variable) of every slider, switch, chooser and input box.
    fn widget_variables(&self) -> Vec<(usize, String)> {
        self.widgets()
            .into_iter()
            .filter_map(|w| w.data.variable().map(|v| (w.index, v.to_owned())))
            .collect()
    }

    fn send_frame(&self, bytes: Vec<u8>) {
        let sink = self.frames.lock().unwrap().clone();
        if let Some(sink) = sink {
            sink(bytes);
        }
    }

    pub fn view(
        &self,
        compiled: bool,
        errors: Vec<AppError>,
        version: Option<String>,
    ) -> ModelView {
        let doc = self.doc.lock().unwrap();
        let code = doc.nlogox.code().unwrap_or_default();
        let view_hint_lines = if self.untitled || !code.contains("__includes") {
            Vec::new()
        } else {
            let dir = self.path.parent().unwrap_or(Path::new("."));
            logos_capabilities::view_hints::include_files(&code, dir)
                .into_iter()
                .filter_map(|(_, p)| std::fs::read_to_string(p).ok())
                .flat_map(|t| logos_capabilities::view_hints::included_lines(&t))
                .collect()
        };
        ModelView {
            id: self.id,
            path: if self.untitled {
                PathBuf::new()
            } else {
                self.path.clone()
            },
            name: if self.untitled {
                "Untitled".into()
            } else {
                self.path
                    .file_name()
                    .map(|n| n.to_string_lossy().into_owned())
                    .unwrap_or_default()
            },
            version,
            widgets: doc.nlogox.typed_widgets(),
            code,
            view_hint_lines,
            info: doc.nlogox.info().unwrap_or_default(),
            compiled,
            errors,
            dirty: doc.nlogox.text() != doc.saved_text,
            engine: match self.engine {
                EngineKind::Native => "native",
                EngineKind::NetLogo => "netlogo",
            },
            assistant_off: crate::experiments::classroom::assistant_off(&self.path),
            read_only: self.read_only,
        }
    }

    pub fn is_dirty(&self) -> bool {
        let doc = self.doc.lock().unwrap();
        doc.nlogox.text() != doc.saved_text
    }

    /// Whether the code differs from what was applied. The Interface background and the widgets'
    /// Logos labels are comments the compiler ignores, so choosing one is no change to apply.
    pub fn code_changed_since_apply(&self) -> bool {
        let doc = self.doc.lock().unwrap();
        let code = doc.nlogox.code().unwrap_or_default();
        code != doc.applied_code
            && comments_stripped(&code).trim_end()
                != comments_stripped(&doc.applied_code).trim_end()
    }
}

/// The code without the comment lines Logos keeps for itself and the compiler ignores (the
/// Interface background and the widgets' Logos labels), for telling whether the code to apply
/// changed.
fn comments_stripped(code: &str) -> String {
    strip_view_hints(&logos_nlogox::colors::strip(&logos_nlogox::labels::strip(
        &background::strip(code),
    )))
}

/// The code without the `; @view3d...` comment lines (the 3D view's legend and labels, which the Legend and labels panel
/// writes): the compiler ignores them, so changing one is no change to apply.
pub(crate) fn strip_view_hints(code: &str) -> String {
    code.split_inclusive('\n')
        .filter(|line| {
            let t = line.trim_start();
            !(t.starts_with(';')
                && logos_landscape_record::view_tag_len(t.trim_start_matches(';').trim_start())
                    .is_some())
        })
        .collect()
}

impl Sessions {
    /// Open models on the native engine's bridge and NetLogo's (when it is running already,
    /// or starts later through `start_netlogo`).
    pub fn new(
        native: Arc<Bridge>,
        netlogo: Option<Arc<Bridge>>,
        choose: ChooseEngine,
        start_netlogo: StartNetLogo,
        emit: Emit,
    ) -> Arc<Sessions> {
        let s = Arc::new(Sessions {
            native,
            netlogo: Mutex::new(netlogo),
            choose,
            start_netlogo,
            emit,
            models: Mutex::new(HashMap::new()),
            finishes: Arc::new(Finishes::default()),
            next_id: AtomicU64::new(1),
            quit: Arc::new(AtomicBool::new(false)),
            passes: Arc::default(),
            llm_owner: Mutex::new(None),
            native_options: Mutex::new(None),
            netlogo_found: Mutex::new(None),
            on_netlogo: Mutex::new(HashSet::new()),
            scratch: Mutex::new(None),
        });
        let d = s.clone();
        std::thread::Builder::new()
            .name("logos-dispatch".into())
            .spawn(move || d.dispatch())
            .expect("start the dispatcher thread");
        s
    }

    pub fn set_llm_owner(&self, slot: Arc<Mutex<Option<PathBuf>>>) {
        *self.llm_owner.lock().unwrap() = Some(slot);
    }

    /// Where a native model's parallel mode and GPU diffusion come from.
    pub fn set_native_options(&self, options: NativeOptions) {
        *self.native_options.lock().unwrap() = Some(options);
    }

    /// How to tell whether NetLogo was found; without it, whether NetLogo's bridge is running.
    pub fn set_netlogo_found(&self, found: NetLogoFound) {
        *self.netlogo_found.lock().unwrap() = Some(found);
    }

    fn netlogo_found(&self) -> bool {
        let found = self.netlogo_found.lock().unwrap().clone();
        match found {
            Some(f) => f(),
            None => self.netlogo.lock().unwrap().is_some(),
        }
    }

    /// Whether the user reopened the model at `path` on NetLogo.
    pub fn on_netlogo(&self, path: &Path) -> bool {
        self.on_netlogo.lock().unwrap().contains(path)
    }

    /// After a run of `s` on the native engine stopped with `error`: if NetLogo would not
    /// have stopped there, tells the front end, which offers to reopen the model on NetLogo.
    fn offer_netlogo(&self, s: &Session, error: &AppError) {
        if s.engine != EngineKind::Native {
            return;
        }
        if let Some(offer) = crate::netlogo::fallback::offer(&error.message, self.netlogo_found()) {
            (self.emit)(
                "model-netlogo-offer",
                json!({ "model": s.id, "offer": offer }),
            );
        }
    }

    /// Notes that `s` is the model whose commands and runs come next.
    fn owns_calls(&self, s: &Session) {
        if let Some(slot) = self.llm_owner.lock().unwrap().as_ref() {
            *slot.lock().unwrap() = Some(s.path.clone());
        }
    }

    /// The bridge for questions about the language: NetLogo's when it is running (it knows
    /// the extensions' primitives), else the native engine's.
    pub fn bridge(&self) -> Arc<Bridge> {
        self.netlogo
            .lock()
            .unwrap()
            .clone()
            .unwrap_or_else(|| self.native.clone())
    }

    /// NetLogo's bridge, started now if it isn't running.
    pub(crate) fn netlogo_bridge(&self) -> Result<Arc<Bridge>, String> {
        if let Some(b) = self.netlogo.lock().unwrap().as_ref() {
            return Ok(b.clone());
        }
        // Started without the lock, which the dispatcher takes on every pass.
        let started = (self.start_netlogo)()?;
        Ok(self.netlogo.lock().unwrap().get_or_insert(started).clone())
    }

    /// The bridges to read from: the native engine's, NetLogo's when it is running, and those
    /// that models opened before the engine last started again are still on.
    fn bridges(&self) -> Vec<Arc<Bridge>> {
        let mut out = vec![self.native.clone()];
        out.extend(self.netlogo.lock().unwrap().clone());
        for s in self.models.lock().unwrap().values() {
            if !out.iter().any(|b| Arc::ptr_eq(b, &s.bridge)) {
                out.push(s.bridge.clone());
            }
        }
        out
    }

    /// Whether any model is open. While one is, these sessions stay when the engine starts
    /// again: replacing them would end the model here while the page still shows it, and its
    /// unsaved edits couldn't be saved.
    pub(crate) fn has_models(&self) -> bool {
        !self.models.lock().unwrap().is_empty()
    }

    /// The native engine's bridge.
    pub(crate) fn native_bridge(&self) -> Arc<Bridge> {
        self.native.clone()
    }

    /// Before the engine starts again with models open: stops their runs, and forgets
    /// NetLogo's bridge so that models opened from now on get the new one. An open model
    /// keeps the bridge it is on until it closes.
    pub(crate) fn prepare_restart(&self) {
        self.stop_runs();
        *self.netlogo.lock().unwrap() = None;
    }

    /// NetLogo's bridge, started again.
    pub(crate) fn use_netlogo(&self, bridge: Arc<Bridge>) {
        *self.netlogo.lock().unwrap() = Some(bridge);
    }

    fn stop_runs(&self) {
        let models: Vec<Arc<Session>> = self.models.lock().unwrap().values().cloned().collect();
        for m in models {
            let _ = self.stop(m.id);
        }
    }

    pub fn shutdown(&self) {
        self.quit.store(true, Ordering::SeqCst);
        self.stop_runs();
    }

    pub fn get(&self, id: u64) -> AppResult<Arc<Session>> {
        self.models
            .lock()
            .unwrap()
            .get(&id)
            .cloned()
            .ok_or_else(|| AppError::new(format!("no open model {id}")))
    }

    /// The model in workspace `ws` of `bridge`. Each bridge numbers its own workspaces.
    fn by_workspace(&self, bridge: &Arc<Bridge>, ws: u64) -> Option<Arc<Session>> {
        self.models
            .lock()
            .unwrap()
            .values()
            .find(|s| s.workspace().0 == ws && Arc::ptr_eq(&s.bridge, bridge))
            .cloned()
    }

    // ---------------------------------------------------------------------- the dispatcher

    fn dispatch(self: Arc<Self>) {
        while !self.quit.load(Ordering::SeqCst) {
            let bridges = self.bridges();
            // With one bridge, wait on its frames; with two, look at each and rest when
            // neither had anything.
            let mut busy = false;
            for bridge in &bridges {
                let frame = if bridges.len() == 1 {
                    bridge.next_data_frame(Duration::from_millis(15))
                } else {
                    bridge.try_data_frame()
                };
                if let Some(frame) = frame {
                    busy = true;
                    self.frame(bridge, frame);
                }
            }
            for bridge in &bridges {
                while let Some(n) = bridge.try_notification() {
                    busy = true;
                    self.notification(bridge, &n.method, &n.params);
                }
            }
            if bridges.len() > 1 && !busy {
                std::thread::sleep(Duration::from_millis(5));
            }
            let (count, done) = &*self.passes;
            *count.lock().unwrap() += 1;
            done.notify_all();
        }
    }

    /// Sends a view or agent frame to the model whose workspace it is from.
    fn frame(&self, bridge: &Arc<Bridge>, frame: DataFrame) {
        let (ws, bytes) = match &frame {
            DataFrame::View(v) => (v.workspace, encode_view(v)),
            DataFrame::Agents(a) => (a.workspace, encode_agents(a)),
        };
        if let Some(s) = self.by_workspace(bridge, u64::from(ws)) {
            if let DataFrame::View(v) = &frame {
                *s.last_ticks.lock().unwrap() = v.ticks;
            }
            s.send_frame(bytes);
            match frame {
                DataFrame::Agents(a) => {
                    let bounds = overlay::Bounds {
                        min_pxcor: a.min_pxcor,
                        max_pxcor: a.max_pxcor,
                        min_pycor: a.min_pycor,
                        max_pycor: a.max_pycor,
                    };
                    *s.overlay_bounds.lock().unwrap() = Some(bounds);
                    Self::sample_overlays(&s, bounds, a.sequence);
                    *s.last_agents.lock().unwrap() =
                        Some(crate::view3d::landscape::AgentsLite::of(*a));
                }
                // A run's view frames come more often than its agent frames, and at each
                // `display` inside an iteration: sampling at them too lets an overlay's `show`
                // reporter turn it on within a frame or two of a storm's first display.
                DataFrame::View(v) if v.run != 0 => {
                    let bounds = *s.overlay_bounds.lock().unwrap();
                    if let Some(bounds) = bounds {
                        Self::sample_overlays(&s, bounds, v.sequence);
                    }
                }
                DataFrame::View(_) => {}
            }
        }
    }

    /// Samples the model's view overlays after a frame (docs/view-overlays.md), on a thread of
    /// its own so the dispatcher goes on. One sample runs at a time; frames that come meanwhile
    /// leave only the latest to sample next, so the overlay ends on the world's last state.
    /// During a run the bridge answers the sample between two iterations, or at a `display`
    /// inside one, so an overlay's `show` reporter can be true only while the model draws a
    /// storm. A model without overlays (or declarations to report) costs nothing.
    fn sample_overlays(s: &Arc<Session>, bounds: overlay::Bounds, sequence: u64) {
        {
            let o = s.overlays.lock().unwrap();
            if o.0.is_empty() && o.1.is_empty() {
                return;
            }
        }
        *s.overlay_pending.lock().unwrap() = Some((bounds, sequence));
        if s.overlay_sampling.swap(true, Ordering::SeqCst) {
            return;
        }
        let s = s.clone();
        std::thread::spawn(move || {
            loop {
                let wait = s
                    .overlay_next
                    .lock()
                    .unwrap()
                    .saturating_duration_since(Instant::now());
                std::thread::sleep(wait);
                let Some((bounds, sequence)) = s.overlay_pending.lock().unwrap().take() else {
                    s.overlay_sampling.store(false, Ordering::SeqCst);
                    // A frame may have come between the take and the store.
                    if s.overlay_pending.lock().unwrap().is_some()
                        && !s.overlay_sampling.swap(true, Ordering::SeqCst)
                    {
                        continue;
                    }
                    return;
                };
                let started = Instant::now();
                let declared = s.overlays.lock().unwrap().clone();
                let (overlays, problems) = &*declared;
                let reporters = overlay::sample_reporters(overlays);
                let refs: Vec<&str> = reporters.iter().map(String::as_str).collect();
                let observed = if refs.is_empty() {
                    Ok(logos_protocol::ObserveResult {
                        ticks: *s.last_ticks.lock().unwrap(),
                        values: Vec::new(),
                    })
                } else {
                    s.bridge.observe(s.workspace(), &refs)
                };
                if let Ok(obs) = observed {
                    s.send_frame(overlay::encode(
                        sequence,
                        obs.ticks,
                        bounds,
                        overlays,
                        problems,
                        &obs.values,
                    ));
                }
                // During a run the sample waits for the iteration to end, so how long it took
                // isn't what it cost; one at a time keeps it to one per iteration at most.
                *s.overlay_next.lock().unwrap() = started + OVERLAY_INTERVAL;
            }
        });
    }

    /// Waits until the dispatcher has started and finished a whole pass, so every
    /// notification the bridge sent before now has been handled. The bridge sends a
    /// command's output before its response, and the reader queues notifications in order.
    fn caught_up(&self) {
        let (count, done) = &*self.passes;
        let mut n = count.lock().unwrap();
        let target = *n + 2;
        while *n < target && !self.quit.load(Ordering::SeqCst) {
            n = done.wait_timeout(n, Duration::from_millis(100)).unwrap().0;
        }
    }

    fn notification(&self, bridge: &Arc<Bridge>, method: &str, p: &Json) {
        let ws = p.get("workspace").and_then(Json::as_u64).unwrap_or(0);
        let session = self.by_workspace(bridge, ws);
        match method {
            "workspace.output" => {
                if let Some(s) = session {
                    let text = p.get("text").and_then(Json::as_str).unwrap_or_default();
                    // Step markers while watching the flow go to the Flowchart, not the output.
                    let kept;
                    let text = if s.flow_watch.lock().unwrap().is_some()
                        && text.contains(logos_project::flow::watch::MARK)
                    {
                        let mut rest = String::new();
                        for line in text.split_inclusive('\n') {
                            match logos_project::flow::watch::read_line(line) {
                                Some(at) => (self.emit)(
                                    "flow-step",
                                    json!({ "model": s.id, "entry": at.entry, "steps": at.steps }),
                                ),
                                None => rest.push_str(line),
                            }
                        }
                        kept = rest;
                        if kept.is_empty() {
                            return;
                        }
                        kept.as_str()
                    } else {
                        text
                    };
                    if let Some(c) = s.capture.lock().unwrap().as_mut() {
                        c.push_str(text);
                    }
                    let area = p.get("outputArea").and_then(Json::as_bool).unwrap_or(false);
                    (self.emit)(
                        "model-output",
                        json!({ "model": s.id, "text": text, "outputArea": area }),
                    );
                }
            }
            "run.observed" => {
                let Some(s) = session else { return };
                {
                    let mut last = s.last_monitors.lock().unwrap();
                    if last.elapsed() < MONITOR_INTERVAL {
                        return;
                    }
                    *last = Instant::now();
                }
                if let Ok(obs) = logos_protocol::ObserveResult::from_json(p) {
                    self.emit_observed(&s, obs.ticks, &obs.values);
                    if s.watch_ticks.load(Ordering::SeqCst) && s.monitors().is_empty() {
                        (self.emit)("model-ticks", json!({ "model": s.id, "ticks": obs.ticks }));
                    }
                }
            }
            "workspace.userRequest" => {
                if let Some(s) = session {
                    (self.emit)(
                        "model-user-request",
                        json!({
                            "model": s.id,
                            "request": p.get("request"),
                            "kind": p.get("kind"),
                            "prompt": p.get("prompt"),
                            "choices": p.get("choices"),
                        }),
                    );
                }
            }
            "workspace.hubnetChanged" => {
                if let Some(s) = session
                    && let Ok(hubnet) =
                        serde_json::from_value::<logos_bridge_client::HubNetServer>(p.clone())
                {
                    (self.emit)("model-hubnet", json!({ "model": s.id, "hubnet": hubnet }));
                }
            }
            "run.plots" => {
                if let Some(s) = session {
                    (self.emit)(
                        "model-plots",
                        json!({ "model": s.id, "full": false, "plots": p.get("plots") }),
                    );
                }
            }
            // Where the clicks of a replayed run were, for the view to show them.
            "workspace.mouseReplayed" => {
                if let Some(s) = session {
                    (self.emit)(
                        "model-mouse-replayed",
                        json!({ "model": s.id, "entries": p.get("entries") }),
                    );
                }
            }
            "run.finished" => {
                let run = p.get("run").and_then(Json::as_u64).unwrap_or(0);
                let f = Finished {
                    reason: p
                        .get("reason")
                        .and_then(Json::as_str)
                        .unwrap_or("error")
                        .to_string(),
                    ticks: p.get("ticks").and_then(Json::as_f64),
                    error: p.get("error").filter(|e| !e.is_null()).cloned(),
                    iterations: p.get("iterations").and_then(Json::as_u64).unwrap_or(0),
                };
                self.finishes.put(ws, run, f);
            }
            _ => {}
        }
    }

    fn emit_monitors(
        &self,
        s: &Session,
        ticks: Option<f64>,
        values: &[Result<NlValue, logos_protocol::RpcError>],
    ) {
        let monitors = s.monitors();
        let out: Vec<MonitorValue> = monitors
            .iter()
            .zip(values)
            .map(|((index, _, precision), v)| match v {
                Ok(v) => MonitorValue {
                    index: *index,
                    text: values::display(v, Some(*precision)),
                    error: false,
                },
                Err(_) => MonitorValue {
                    index: *index,
                    text: "N/A".into(),
                    error: true,
                },
            })
            .collect();
        (self.emit)(
            "model-monitors",
            json!({ "model": s.id, "ticks": ticks, "values": out }),
        );
    }

    /// Reads every monitor once, and the Flowchart's reporters while watching, and
    /// sends the values.
    fn refresh_monitors(&self, s: &Session) {
        let reporters = Self::observed(s);
        let reporters: Vec<&str> = if reporters.is_empty() {
            vec!["ticks"]
        } else {
            reporters.iter().map(String::as_str).collect()
        };
        if let Ok(obs) = s.bridge.observe(s.workspace(), &reporters) {
            *s.last_ticks.lock().unwrap() = obs.ticks;
            self.emit_observed(s, obs.ticks, &obs.values);
            (self.emit)("model-ticks", json!({ "model": s.id, "ticks": obs.ticks }));
        }
    }

    /// What each observation reads: the monitors' reporters, the interface's variables (so a
    /// widget follows a command or the model's code setting its variable), then the
    /// Flowchart's.
    fn observed(s: &Session) -> Vec<String> {
        let mut out: Vec<String> = s.monitors().into_iter().map(|(_, r, _)| r).collect();
        out.extend(s.widget_variables().into_iter().map(|(_, v)| v));
        if let Some(w) = s.flow_watch.lock().unwrap().as_ref() {
            out.extend(w.reporters.iter().cloned());
        }
        out
    }

    /// Sends an observation's values: the monitors' first, then the Flowchart's.
    fn emit_observed(
        &self,
        s: &Session,
        ticks: Option<f64>,
        values: &[Result<NlValue, logos_protocol::RpcError>],
    ) {
        let n = s.monitors().len().min(values.len());
        if n > 0 {
            self.emit_monitors(s, ticks, &values[..n]);
        }
        let variables = s.widget_variables();
        let m = variables.len().min(values.len() - n);
        let changes = widget_changes(&s.widgets(), &variables[..m], &values[n..n + m]);
        if !changes.is_empty() {
            (self.emit)(
                "model-widget-values",
                json!({ "model": s.id, "values": changes }),
            );
        }
        let n = n + m;
        let reporters = match s.flow_watch.lock().unwrap().as_ref() {
            Some(w) => w.reporters.clone(),
            None => return,
        };
        let out: Vec<Json> = reporters
            .iter()
            .zip(&values[n..])
            .map(|(r, v)| match v {
                Ok(v) => json!({
                    "reporter": r,
                    "text": values::display(v, Some(4)),
                    "number": match v { NlValue::Number(x) => Some(*x), _ => None },
                }),
                Err(_) => json!({ "reporter": r, "text": "N/A", "number": null }),
            })
            .collect();
        (self.emit)(
            "flow-values",
            json!({ "model": s.id, "ticks": ticks, "values": out }),
        );
    }

    /// Sends the view and agent state as they are now, and plot changes.
    fn snapshot(&self, s: &Session) {
        let _ = s.bridge.snapshot(s.workspace(), true, true);
    }

    /// Sends every plot to the front end; from then on the bridge sends changes.
    fn send_plots(&self, s: &Session) {
        if let Ok(p) = s.bridge.plots(s.workspace()) {
            (self.emit)(
                "model-plots",
                json!({ "model": s.id, "full": true, "plots": p.plots }),
            );
        }
    }

    // ------------------------------------------------------------------------ opening

    pub fn open(&self, path: &Path) -> AppResult<ModelView> {
        self.open_as(path, false)
    }

    /// A new model, as NetLogo 7.0.4 starts one (`NEW_MODEL`). It has no file: the engine opens a scratch copy, the view says
    /// the path is "" and the model is unsaved, and Save As writes it where the user says.
    pub fn new_model(&self) -> AppResult<ModelView> {
        use std::io::Write;
        static NEXT: AtomicU64 = AtomicU64::new(1);
        // A private folder (mode 0700, a name no one can guess) owned by Sessions, and files made
        // new in it: another user can't plant a link where the model goes.
        let mut scratch = self.scratch.lock().unwrap();
        if scratch.is_none() {
            *scratch = Some(
                tempfile::Builder::new()
                    .prefix("logos-untitled-")
                    .tempdir()
                    .map_err(|e| AppError::new(format!("Can't make a new model: {e}")))?,
            );
        }
        let path = scratch.as_ref().unwrap().path().join(format!(
            "Untitled-{}.nlogox",
            NEXT.fetch_add(1, Ordering::SeqCst)
        ));
        drop(scratch);
        std::fs::OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(&path)
            .and_then(|mut f| f.write_all(NEW_MODEL.as_bytes()))
            .map_err(|e| AppError::new(format!("{}: {e}", path.display())))?;
        let view = self.open_as(&path, true);
        if view.is_err() {
            let _ = std::fs::remove_file(&path);
        }
        view
    }

    fn open_as(&self, path: &Path, untitled: bool) -> AppResult<ModelView> {
        let text = std::fs::read_to_string(path)
            .map_err(|e| AppError::new(format!("{}: {e}", path.display())))?;
        let nlogox = Nlogox::parse(text.clone()).map_err(|e| {
            AppError::new(format!("{} is not a readable model: {e}", path.display()))
        })?;
        let (bridge, engine, opened, note) = self.open_on_engine(path)?;
        let mut errors: Vec<AppError> = opened
            .errors
            .iter()
            .map(|e| AppError {
                message: e.message.clone(),
                span: Some((e.span.start, e.span.end)),
                detail: e.span.file.clone(),
            })
            .collect();
        if let Some(note) = note {
            errors.push(AppError::new(note));
        }
        if let Some(hint) = missing_extension_hint(engine, &errors) {
            errors.push(AppError::new(hint));
        }
        errors.extend(self.engine_options(&bridge, engine, opened.workspace, path));
        let id = self.next_id.fetch_add(1, Ordering::SeqCst);
        let applied_code = nlogox.code().unwrap_or_default();
        let overlay_code = applied_code.clone();
        let applied_globals = interface_globals(&nlogox);
        let applied_world = view_world(&nlogox);
        let applied_plots = plots_signature(&nlogox);
        let session = Arc::new(Session {
            id,
            path: path.to_path_buf(),
            untitled,
            bridge,
            engine,
            workspace: Mutex::new(opened.workspace),
            doc: Mutex::new(Doc {
                nlogox,
                saved_text: text,
                applied_code,
                applied_globals,
                applied_world,
                applied_plots,
                history: Default::default(),
                disk: disk_stamp(path),
            }),
            read_only: read_only_place(path),
            frames: Mutex::new(None),
            last_agents: Mutex::new(None),
            run: Mutex::new(RunControl::default()),
            ops: Mutex::new(()),
            speed: AtomicU64::new(DEFAULT_SPEED),
            view_updates: AtomicU8::new(ViewUpdates::Iteration as u8),
            watch_ticks: AtomicBool::new(false),
            pause_when: Mutex::new(None),
            last_monitors: Mutex::new(Instant::now() - MONITOR_INTERVAL),
            last_ticks: Mutex::new(None),
            capture: Mutex::new(None),
            flow_watch: Mutex::new(None),
            overlays: Mutex::new(Arc::new(overlay::parse(&overlay_code))),
            overlay_pending: Mutex::new(None),
            overlay_bounds: Mutex::new(None),
            overlay_sampling: AtomicBool::new(false),
            overlay_next: Mutex::new(Instant::now()),
            netlogo_recording: Mutex::new(None),
            replaying: AtomicBool::new(false),
        });
        self.models.lock().unwrap().insert(id, session.clone());
        Ok(session.view(opened.compiled, errors, opened.model_version))
    }

    /// Opens the model on the engine it runs on: NetLogo, or the native engine. On the
    /// native engine, a model that uses primitives the engine lacks goes to NetLogo when
    /// NetLogo can start; otherwise it stays native, and the note says what will fail.
    fn open_on_engine(
        &self,
        path: &Path,
    ) -> AppResult<(Arc<Bridge>, EngineKind, OpenResult, Option<String>)> {
        if self.on_netlogo(path) || (self.choose)(path) == EngineKind::NetLogo {
            let bridge = self.netlogo_bridge().map_err(|why| {
                AppError::new(format!(
                    "The model runs on NetLogo, which can't start: {why}"
                ))
            })?;
            let opened = bridge.open_in_interface(path)?;
            return Ok((bridge, EngineKind::NetLogo, opened, None));
        }
        // `startup` waits until it is known that the model stays on this engine.
        let opened = self.native.open(path)?;
        let stay = || {
            if opened.compiled {
                self.native.run_startup(opened.workspace)?;
            }
            self.configure_native(&self.native, opened.workspace);
            AppResult::Ok(())
        };
        if opened.unsupported.is_empty() {
            stay()?;
            return Ok((self.native.clone(), EngineKind::Native, opened, None));
        }
        let missing = opened.unsupported.join(", ");
        match self.netlogo_bridge() {
            Ok(bridge) => {
                let _ = self.native.dispose(opened.workspace);
                let netlogo = bridge.open_in_interface(path)?;
                let note = format!(
                    "This model runs on NetLogo: the native engine doesn't have {missing} yet."
                );
                Ok((bridge, EngineKind::NetLogo, netlogo, Some(note)))
            }
            Err(why) => {
                stay()?;
                let note = format!(
                    "This model uses {missing}, which the native engine doesn't have yet: they \
                     fail when they run. NetLogo can't run the model instead: {why}"
                );
                Ok((self.native.clone(), EngineKind::Native, opened, Some(note)))
            }
        }
    }

    /// What the app asks of a workspace on the native engine: the `user-*` primitives' dialogs,
    /// the `sound` extension's notes and files, and the `vid` extension's movies and cameras,
    /// as NetLogo's window does.
    fn configure_native(&self, bridge: &Arc<Bridge>, workspace: WorkspaceId) {
        for method in [
            "workspace.userDialogs",
            "workspace.sound",
            "workspace.video",
        ] {
            let _ = bridge.call(
                method,
                json!({ "workspace": workspace, "on": true }),
                Duration::from_secs(10),
            );
        }
    }

    /// Parallel mode and GPU diffusion in a model's runs on the native engine, with a note that
    /// says what each does (the notes, or why they are off).
    fn engine_options(
        &self,
        bridge: &Arc<Bridge>,
        engine: EngineKind,
        workspace: WorkspaceId,
        path: &Path,
    ) -> Vec<AppError> {
        let mut errors: Vec<AppError> = Vec::new();
        let options = self.native_options.lock().unwrap().clone();
        if engine == EngineKind::Native
            && let Some(options) = options
        {
            let (parallel, gpu, jit, netlogo_let_quirk, python) = options(path);
            // Sent when anything differs from what a model gets unasked.
            if parallel != "off"
                || gpu
                || jit != logos_experiment::native::jit_default()
                || !netlogo_let_quirk
                || python != Default::default()
            {
                let python = json!({
                    "project": python.project,
                    "held": python.held,
                    "settings": python.settings,
                });
                match bridge.call(
                    "workspace.engineOptions",
                    json!({
                        "workspace": workspace,
                        "parallel": parallel,
                        "gpu": gpu,
                        "jit": jit,
                        "netlogoLetQuirk": netlogo_let_quirk,
                        "python": python,
                    }),
                    Duration::from_secs(60),
                ) {
                    Ok(r) => errors.extend(
                        r["notes"]
                            .as_array()
                            .into_iter()
                            .flatten()
                            .filter_map(|n| n.as_str())
                            .map(AppError::new),
                    ),
                    Err(e) => errors.push(AppError::new(format!(
                        "Parallel mode, GPU diffusion and machine code are off for this model: {e}"
                    ))),
                }
            }
        }
        errors
    }

    pub fn attach_view(&self, id: u64, sink: FrameSink) -> AppResult<()> {
        let s = self.get(id)?;
        *s.frames.lock().unwrap() = Some(sink);
        let _ops = s.ops.lock().unwrap();
        if s.run.lock().unwrap().active.is_none() {
            self.snapshot(&s);
            self.refresh_monitors(&s);
        }
        self.send_plots(&s);
        Ok(())
    }

    pub fn close(&self, id: u64) -> AppResult<()> {
        let s = self.get(id)?;
        let _ = self.stop(id);
        // Closing the model ends a recording and saves it, on NetLogo as on the native engine
        // (whose workspace does it when disposed).
        if s.netlogo_recording.lock().unwrap().is_some() {
            let _ = self.record_stop(id);
        }
        self.models.lock().unwrap().remove(&id);
        let _ = s.bridge.dispose(s.workspace());
        if s.untitled {
            let _ = std::fs::remove_file(&s.path);
        }
        Ok(())
    }

    // ------------------------------------------------------------------------ commands

    /// Runs commands now, or between two iterations when a forever button is running;
    /// the bridge queues them. When nothing runs, the bridge sends a snapshot after them, and
    /// in the continuous view mode frames while they run.
    pub fn command(&self, id: u64, source: &str) -> AppResult<()> {
        let s = self.get(id)?;
        self.owns_calls(&s);
        let running = s.run.lock().unwrap().active.is_some();
        // A long command (a once button) draws the view as it goes in the continuous mode.
        let continuous = (!running
            && s.engine == EngineKind::Native
            && ViewUpdates::of(s.view_updates.load(Ordering::SeqCst)) == ViewUpdates::Continuous)
            .then_some(30.0);
        let result = s.bridge.command_with_frames(
            s.workspace(),
            source,
            SnapshotSpec {
                view: true,
                agents: true,
            },
            continuous,
            Duration::from_secs(3600),
        );
        if !running {
            let _ops = s.ops.lock().unwrap();
            self.refresh_monitors(&s);
        }
        result.map_err(|e| {
            let e = AppError::from(e);
            self.offer_netlogo(&s, &e);
            e
        })
    }

    /// Presses a button: once-buttons run their commands; forever buttons start or stop.
    pub fn press_button(self: &Arc<Self>, id: u64, index: usize) -> AppResult<()> {
        let s = self.get(id)?;
        self.owns_calls(&s);
        let w = s
            .widgets()
            .into_iter()
            .nth(index)
            .ok_or_else(|| AppError::new(format!("no widget {index}")))?;
        let WidgetData::Button {
            source,
            forever,
            agent_kind,
            ..
        } = w.data
        else {
            return Err(AppError::new(format!("widget {index} is not a button")));
        };
        let kind = match agent_kind {
            AgentKind::Observer => "observer",
            AgentKind::Turtle => "turtles",
            AgentKind::Patch => "patches",
            AgentKind::Link => "links",
        };
        if !forever {
            return self.command(id, &for_agents(kind, &source));
        }
        if agent_kind != AgentKind::Observer {
            return Err(AppError::new(
                "Forever buttons for turtles, patches, and links: Coming soon.",
            ));
        }
        let running = s.run.lock().unwrap().active.clone();
        match running {
            Some(r) if r.button == Some(index) => self.stop(id),
            Some(_) => Err(AppError::new(
                "Another forever button is running. Logos runs one at a time for now.",
            )),
            None => self.start_forever(&s, source, Some(index)),
        }
    }

    /// Runs the first observer forever button's commands once (the run strip's Step).
    pub fn step(&self, id: u64) -> AppResult<()> {
        let s = self.get(id)?;
        self.owns_calls(&s);
        if s.run.lock().unwrap().active.is_some() {
            return Err(AppError::new("The model is running; pause it first."));
        }
        let source = s
            .widgets()
            .into_iter()
            .find_map(|w| match w.data {
                WidgetData::Button {
                    source,
                    forever: true,
                    agent_kind: AgentKind::Observer,
                    ..
                } => Some(source),
                _ => None,
            })
            .ok_or_else(|| AppError::new("The model has no forever button to step."))?;
        let _ops = s.ops.lock().unwrap();
        let ws = s.workspace();
        let run = s.bridge.run(ws, &source, Some(1), &self.streams(&s))?;
        let f = self.finishes.wait(ws.0, run, Duration::from_secs(3600));
        self.refresh_monitors(&s);
        if let Some(f) = f
            && f.reason == "error"
        {
            let e = run_error(&f);
            self.offer_netlogo(&s, &e);
            return Err(e);
        }
        Ok(())
    }

    pub fn stop(&self, id: u64) -> AppResult<()> {
        let s = self.get(id)?;
        if s.run.lock().unwrap().active.is_some() {
            s.bridge.stop(s.workspace())?;
        }
        Ok(())
    }

    fn view_rate(s: &Session) -> StreamRate {
        let update = match ViewUpdates::of(s.view_updates.load(Ordering::SeqCst)) {
            ViewUpdates::Iteration => StreamUpdate::Iteration,
            ViewUpdates::Ticks => StreamUpdate::Ticks,
            // The Java bridge's views are drawn between iterations only.
            ViewUpdates::Continuous if s.engine != EngineKind::Native => StreamUpdate::Iteration,
            ViewUpdates::Continuous => StreamUpdate::Continuous,
        };
        StreamRate {
            update,
            ..StreamRate::new(30.0)
        }
    }

    fn streams(&self, s: &Session) -> RunStreams {
        let mut reporters = Self::observed(s);
        // A model with no monitors (and no Flowchart reporters) observes its ticks while the 3D tab's player follows the run.
        if reporters.is_empty() && s.watch_ticks.load(Ordering::SeqCst) {
            reporters.push("ticks".to_owned());
        }
        RunStreams {
            view: Some(Self::view_rate(s)),
            agents: Some(StreamRate::new(10.0)),
            observe: (!reporters.is_empty()).then_some(ObserveStream {
                reporters,
                every_ticks: 1,
            }),
        }
    }

    fn run_options(s: &Session) -> RunOptions {
        RunOptions {
            delay_millis: 0.0,
            speed: netlogo_speed(s.speed.load(Ordering::SeqCst)),
            stop_when: s.pause_when.lock().unwrap().clone(),
        }
    }

    /// Starts a forever button's commands as one bridge run, and a thread that reports its
    /// end to the front end.
    fn start_forever(
        self: &Arc<Self>,
        s: &Arc<Session>,
        source: String,
        button: Option<usize>,
    ) -> AppResult<()> {
        let options = Self::run_options(s);
        self.start_run(s, source, button, None, options)
    }

    /// Runs `source` (an experiment's go) up to `steps` times, or until it stops itself or
    /// `stop_when` reports true, as a forever button runs: the view, the plots and the monitors
    /// follow it at the speed slider's pace, and Stop ends it (watching a run of an
    /// experiment). The end comes to the front end as `model-run`, with the steps made.
    pub fn run_steps(
        self: &Arc<Self>,
        id: u64,
        source: &str,
        steps: Option<u64>,
        stop_when: &str,
    ) -> AppResult<()> {
        let s = self.get(id)?;
        self.owns_calls(&s);
        let options = RunOptions {
            stop_when: Some(stop_when.trim().to_owned()).filter(|c| !c.is_empty()),
            ..Self::run_options(&s)
        };
        self.start_run(&s, source.to_owned(), None, steps, options)
    }

    fn start_run(
        self: &Arc<Self>,
        s: &Arc<Session>,
        source: String,
        button: Option<usize>,
        steps: Option<u64>,
        options: RunOptions,
    ) -> AppResult<()> {
        {
            let mut run = s.run.lock().unwrap();
            if run.active.is_some() {
                return Err(AppError::new("The model is already running."));
            }
            run.active = Some(ForeverRun { button, run: 0 });
        }
        // Compile errors (in the commands or the stop condition) are reported at once.
        let started = {
            let _ops = s.ops.lock().unwrap();
            s.bridge
                .run_with(s.workspace(), &source, steps, &self.streams(s), &options)
        };
        let run = match started {
            Ok(r) => r,
            Err(e) => {
                s.run.lock().unwrap().active = None;
                return Err(e.into());
            }
        };
        if let Some(a) = s.run.lock().unwrap().active.as_mut() {
            a.run = run;
        }
        (self.emit)(
            "model-run",
            json!({ "model": s.id, "running": true, "button": button }),
        );
        let (me, s2) = (self.clone(), s.clone());
        std::thread::Builder::new()
            .name(format!("logos-runner-{}", s.id))
            .spawn(move || me.await_forever(s2, button, run))
            .map_err(|e| AppError::new(e.to_string()))?;
        Ok(())
    }

    fn await_forever(self: Arc<Self>, s: Arc<Session>, button: Option<usize>, run: u64) {
        let ws = s.workspace();
        let outcome = self
            .finishes
            .wait(ws.0, run, Duration::from_secs(365 * 24 * 3600))
            .unwrap_or(Finished {
                reason: "error".into(),
                ticks: None,
                error: Some(json!({ "message": "no answer from the bridge" })),
                iterations: 0,
            });
        *s.run.lock().unwrap() = RunControl::default();
        let error = (outcome.reason == "error").then(|| run_error(&outcome));
        if let Some(e) = &error {
            self.offer_netlogo(&s, e);
        }
        (self.emit)(
            "model-run",
            json!({
                "model": s.id,
                "running": false,
                "button": button,
                "reason": outcome.reason,
                "ticks": outcome.ticks,
                "steps": outcome.iterations,
                "error": error,
            }),
        );
        let _ops = s.ops.lock().unwrap();
        self.refresh_monitors(&s);
    }

    /// Changes the speed (0 to 100), in place during a run.
    pub fn set_speed(&self, id: u64, speed: u64) -> AppResult<()> {
        let s = self.get(id)?;
        let speed = speed.min(100);
        s.speed.store(speed, Ordering::SeqCst);
        if s.flow_watch.lock().unwrap().is_some() {
            Self::set_flow_pause(&s, true);
        }
        if s.run.lock().unwrap().active.is_some() {
            s.bridge.run_settings(
                s.workspace(),
                &RunSettings {
                    speed: Some(netlogo_speed(speed)),
                    ..RunSettings::default()
                },
            )?;
        }
        Ok(())
    }

    /// When the view is drawn ([`ViewUpdates`]), in place during a run.
    pub fn set_view_updates(&self, id: u64, updates: ViewUpdates) -> AppResult<()> {
        let s = self.get(id)?;
        s.view_updates.store(updates as u8, Ordering::SeqCst);
        if s.run.lock().unwrap().active.is_some() {
            s.bridge.run_settings(
                s.workspace(),
                &RunSettings {
                    view: Some(Some(Self::view_rate(&s))),
                    ..RunSettings::default()
                },
            )?;
        }
        Ok(())
    }

    /// "Pause when": the reporter that ends a forever run when it reports true; empty
    /// for none. A run in progress checks it from its next iteration.
    pub fn set_pause_when(&self, id: u64, condition: &str) -> AppResult<()> {
        let s = self.get(id)?;
        let condition = Some(condition.trim().to_string()).filter(|c| !c.is_empty());
        *s.pause_when.lock().unwrap() = condition.clone();
        if s.run.lock().unwrap().active.is_some() {
            s.bridge.run_settings(
                s.workspace(),
                &RunSettings {
                    stop_when: Some(condition),
                    ..RunSettings::default()
                },
            )?;
        }
        Ok(())
    }

    /// Sets a slider, switch, chooser or input box: the variable in the model (queued during a
    /// run), and the value stored in the file, as NetLogo saves it.
    pub fn set_value(&self, id: u64, index: usize, value: &WidgetValue) -> AppResult<()> {
        let s = self.get(id)?;
        let w = s
            .widgets()
            .into_iter()
            .nth(index)
            .ok_or_else(|| AppError::new(format!("no widget {index}")))?;
        let cmd = set_command(&w.data, value)
            .ok_or_else(|| AppError::new("that value doesn't fit this widget"))?;
        s.doc
            .lock()
            .unwrap()
            .nlogox
            .set_widget_value(index, value)
            .map_err(|e| AppError::new(e.to_string()))?;
        self.command(id, &cmd)
    }

    /// The user's answer to a question the model's code asked (`user-input` and the rest):
    /// `answer` as the question's kind wants it, or `halt` to halt the code.
    pub fn user_reply(&self, id: u64, request: u64, answer: Json, halt: bool) -> AppResult<()> {
        let s = self.get(id)?;
        s.bridge.call(
            "workspace.userReply",
            json!({
                "workspace": s.workspace(), "request": request, "answer": answer, "halt": halt,
            }),
            Duration::from_secs(10),
        )?;
        Ok(())
    }

    /// Starts recording the model's view to `path` (a `.gif`, or an `.mp4`). On the native
    /// engine its workspace records (`workspace.recordStart`, protocol/PROTOCOL.md); on NetLogo
    /// the Java bridge writes NetLogo's own view of each frame to a spool
    /// (`workspace.recordFramesStart`) that [`Sessions::record_stop`] encodes. Either way the
    /// recorder only reads the world and draws no random number, so the run is the same with
    /// it. `every_ticks` takes a frame at the end of each that many ticks; without it frames
    /// come at each `display`, and at each tick for a model whose `go` calls none
    /// ([`Every::Auto`](logos_native_bridge::recorder::Every::Auto)). The limits are the native recorder's (600 frames, 64 MiB).
    /// `pulses` draws a ring that grows and fades where each click in the view was into the
    /// frames (the "Clicks in recordings" setting); only the native engine's view takes clicks,
    /// and on NetLogo the frames are NetLogo's own. Returns the summary of a recording this one
    /// ended, if one was under way.
    pub fn record_start(
        &self,
        id: u64,
        path: &Path,
        every_ticks: Option<u64>,
        pulses: bool,
    ) -> AppResult<Option<Json>> {
        let s = self.get(id)?;
        let ext = path
            .extension()
            .and_then(|e| e.to_str())
            .map(str::to_ascii_lowercase);
        if !matches!(ext.as_deref(), Some("gif" | "mp4")) {
            return Err(AppError::new(
                "A recording's file name ends in .gif or .mp4.",
            ));
        }
        if every_ticks == Some(0) {
            return Err(AppError::new("Frames every N ticks needs N of 1 or more."));
        }
        if s.engine != EngineKind::Native {
            return self.record_start_netlogo(&s, path, every_ticks);
        }
        let mut params = json!({ "workspace": s.workspace(), "path": path.to_string_lossy() });
        match every_ticks {
            Some(n) => params["everyTicks"] = json!(n),
            None => params["ticksWithoutDisplay"] = json!(true),
        }
        if pulses {
            params["clicks"] = json!("pulse");
        }
        let r = s
            .bridge
            .call("workspace.recordStart", params, Duration::from_secs(30))?;
        Ok(r.get("ended").filter(|e| !e.is_null()).cloned())
    }

    /// [`Sessions::record_start`] on NetLogo: the spool goes in the system's temporary folder,
    /// and the file is checked as the native recorder checks it before any frame is taken.
    fn record_start_netlogo(
        &self,
        s: &Session,
        path: &Path,
        every_ticks: Option<u64>,
    ) -> AppResult<Option<Json>> {
        use logos_native_bridge::recorder::{Every, RecordSpec, SpoolReport, ViewRecorder};
        // A relative path is the model's folder's, as `export-view`'s.
        let path = match s.path.parent() {
            Some(dir) if path.is_relative() && !s.untitled => dir.join(path),
            _ => path.to_path_buf(),
        };
        let mut spec = RecordSpec::new(path);
        spec.every = every_ticks.map_or(Every::Auto, |n| Every::Ticks(n as f64));
        ViewRecorder::for_frames(spec.clone()).map_err(AppError::new)?;
        static SPOOLS: AtomicU64 = AtomicU64::new(0);
        let spool = std::env::temp_dir().join(format!(
            "logos-record-{}-{}-{}.frames",
            std::process::id(),
            s.id,
            SPOOLS.fetch_add(1, Ordering::Relaxed)
        ));
        let mut params = json!({
            "workspace": s.workspace(),
            "spool": spool.to_string_lossy(),
            "maxFrames": spec.max_frames,
        });
        match every_ticks {
            Some(n) => params["everyTicks"] = json!(n),
            None => params["ticksWithoutDisplay"] = json!(true),
        }
        let r = s.bridge.call(
            "workspace.recordFramesStart",
            params,
            Duration::from_secs(30),
        )?;
        let previous = s
            .netlogo_recording
            .lock()
            .unwrap()
            .replace(NetLogoRecording { spec, spool });
        let ended = SpoolReport::from_reply(&r["ended"]);
        Ok(previous.map(|p| Self::encode_netlogo(p, &ended)))
    }

    /// Ends the recording and returns its summary (`path`, `frames`, `bytes`, `truncated`,
    /// `error`, ...). On NetLogo the frames are encoded here, which takes a moment for a long
    /// recording.
    pub fn record_stop(&self, id: u64) -> AppResult<Json> {
        let s = self.get(id)?;
        if s.engine != EngineKind::Native {
            let Some(rec) = s.netlogo_recording.lock().unwrap().take() else {
                return Err(AppError::new("nothing is being recorded"));
            };
            // The workspace may be gone (one put in its place, as when the plots changed):
            // its spool was closed when it was disposed, and holds the frames it took.
            let report = s
                .bridge
                .call(
                    "workspace.recordFramesStop",
                    json!({ "workspace": s.workspace() }),
                    Duration::from_secs(30),
                )
                .map(|r| logos_native_bridge::recorder::SpoolReport::from_reply(&r))
                .unwrap_or_default();
            return Ok(Self::encode_netlogo(rec, &report));
        }
        let summary = s.bridge.call(
            "workspace.recordStop",
            json!({ "workspace": s.workspace() }),
            Duration::from_secs(120),
        )?;
        // The run's journal goes beside the recording, so the run can be replayed exactly.
        if let Some(path) = summary["path"].as_str() {
            self.keep_journal_beside(id, Path::new(path));
        }
        Ok(summary)
    }

    /// Encodes a NetLogo recording's spool into its file and removes the spool.
    fn encode_netlogo(
        rec: NetLogoRecording,
        report: &logos_native_bridge::recorder::SpoolReport,
    ) -> Json {
        use logos_native_bridge::recorder::{encode_spool, summary_json};
        let done = encode_spool(&rec.spool, rec.spec, report);
        let _ = std::fs::remove_file(&rec.spool);
        summary_json(done)
    }

    /// The HubNet server the model's `hubnet-reset` started, on the native engine: `None` on
    /// NetLogo, whose HubNet the bridge doesn't report. Changes come as `model-hubnet` events.
    pub fn hubnet(&self, id: u64) -> AppResult<Option<logos_bridge_client::HubNetServer>> {
        let s = self.get(id)?;
        Ok(s.bridge.hubnet(s.workspace())?)
    }

    /// Kicks a client off the model's HubNet server (the HubNet panel's Kick).
    pub fn hubnet_kick(&self, id: u64, client: &str) -> AppResult<()> {
        let s = self.get(id)?;
        if !s.bridge.hubnet_kick(s.workspace(), client)? {
            return Err(AppError::new(format!("{client} isn't logged in")));
        }
        Ok(())
    }

    pub fn observe(&self, id: u64, reporters: &[String]) -> AppResult<Json> {
        let s = self.get(id)?;
        let refs: Vec<&str> = reporters.iter().map(String::as_str).collect();
        let obs = s.bridge.observe(s.workspace(), &refs)?;
        let values: Vec<Json> = obs
            .values
            .iter()
            .map(|v| match v {
                Ok(v) => json!({ "text": values::display(v, None), "ok": true }),
                Err(e) => json!({ "text": e.message, "ok": false }),
            })
            .collect();
        Ok(json!({ "ticks": obs.ticks, "values": values }))
    }

    /// The patch values the 3D landscape view draws: each expression for every patch in view
    /// order, as `landscape::encode`'s bytes.
    pub fn patch_grid(&self, id: u64, exprs: &[String]) -> AppResult<Vec<u8>> {
        let s = self.get(id)?;
        let reporters: Vec<String> = exprs
            .iter()
            .map(|e| crate::view3d::landscape::per_patch(e))
            .collect();
        let refs: Vec<&str> = reporters.iter().map(String::as_str).collect();
        let obs = s.bridge.observe(s.workspace(), &refs)?;
        Ok(crate::view3d::landscape::encode(obs.ticks, &obs.values))
    }

    /// The agents' own numbers and words for the 3D network view: a column per reporter for every turtle of a breed or every link
    /// (`agentcols::encode`'s bytes). Read through `workspace.observe`, which runs on a copy of the random numbers, so reading never
    /// changes the run.
    #[cfg(test)]
    pub fn agent_columns(
        &self,
        id: u64,
        agents: &str,
        breeds: &[String],
        asks: &[crate::view3d::agentcols::ColumnAsk],
    ) -> AppResult<Vec<u8>> {
        let who = crate::view3d::agentcols::parse_who(agents).map_err(AppError::new)?;
        let reporters =
            crate::view3d::agentcols::reporters(&who, breeds, asks).map_err(AppError::new)?;
        let s = self.get(id)?;
        let refs: Vec<&str> = reporters.iter().map(String::as_str).collect();
        let obs = s.bridge.observe(s.workspace(), &refs)?;
        crate::view3d::agentcols::encode(&who, obs.ticks, asks, &obs.values).map_err(AppError::new)
    }

    /// The nodes and the links of a network in ONE observe, so the two lists are one moment of the run (the network view's read): the
    /// bytes are the nodes' columns' length (u64, little endian), the length of the link breeds' names (u64), the names (a JSON list of
    /// the model's link breeds in declaration order, as a link's breed number counts them from 1, padded with spaces to a multiple of 8),
    /// the nodes' columns (`agent_columns` for `node_agents`), then the links'
    /// (`agent_columns` for `links`).
    pub fn network_columns(
        &self,
        id: u64,
        node_agents: &str,
        node_asks: &[crate::view3d::agentcols::ColumnAsk],
        breeds: &[String],
        link_asks: &[crate::view3d::agentcols::ColumnAsk],
    ) -> AppResult<Vec<u8>> {
        let s = self.get(id)?;
        // The link breeds are the model's own: its code and the files it includes (not the front end's outline, which sees only the
        // code section). A caller may still name them.
        let breeds: Vec<String> = if breeds.is_empty() {
            let code = s.doc.lock().unwrap().nlogox.code().unwrap_or_default();
            let dir = s.path.parent().unwrap_or(Path::new("."));
            link_breeds_of(&code, dir)
        } else {
            breeds.to_vec()
        };
        let breeds = breeds.as_slice();
        let nodes = crate::view3d::agentcols::parse_who(node_agents).map_err(AppError::new)?;
        if matches!(nodes, crate::view3d::agentcols::Who::Links) {
            return Err(AppError::new("the nodes are turtles, not links"));
        }
        let links = crate::view3d::agentcols::Who::Links;
        let mut reporters =
            crate::view3d::agentcols::reporters(&nodes, &[], node_asks).map_err(AppError::new)?;
        let split = reporters.len();
        reporters.extend(
            crate::view3d::agentcols::reporters(&links, breeds, link_asks)
                .map_err(AppError::new)?,
        );
        let refs: Vec<&str> = reporters.iter().map(String::as_str).collect();
        let obs = s.bridge.observe(s.workspace(), &refs)?;
        let (node_values, link_values) = obs.values.split_at(split.min(obs.values.len()));
        let node_bytes =
            crate::view3d::agentcols::encode(&nodes, obs.ticks, node_asks, node_values)
                .map_err(AppError::new)?;
        let link_bytes =
            crate::view3d::agentcols::encode(&links, obs.ticks, link_asks, link_values)
                .map_err(AppError::new)?;
        let mut names = serde_json::to_vec(breeds).unwrap_or_default();
        while !names.len().is_multiple_of(8) {
            names.push(b' ');
        }
        let mut out = Vec::with_capacity(16 + names.len() + node_bytes.len() + link_bytes.len());
        out.extend_from_slice(&(node_bytes.len() as u64).to_le_bytes());
        out.extend_from_slice(&(names.len() as u64).to_le_bytes());
        out.extend_from_slice(&names);
        out.extend_from_slice(&node_bytes);
        out.extend_from_slice(&link_bytes);
        Ok(out)
    }

    /// The lists the 3D conversation view reads (`listcols::encode`'s JSON). Read through `workspace.observe`, which runs on a copy of the
    /// random numbers, so reading never changes the run.
    pub fn list_columns(
        &self,
        id: u64,
        asks: &[crate::view3d::listcols::ListAsk],
    ) -> AppResult<Json> {
        let reporters = crate::view3d::listcols::reporters(asks).map_err(AppError::new)?;
        let s = self.get(id)?;
        let refs: Vec<&str> = reporters.iter().map(String::as_str).collect();
        let obs = s.bridge.observe(s.workspace(), &refs)?;
        crate::view3d::listcols::encode(obs.ticks, asks, &obs.values).map_err(AppError::new)
    }

    /// The same patch values as [`Sessions::patch_grid`] (the same reporters), as f64 numbers by name, for comparing a run exactly.
    pub fn patch_grid_f64(
        &self,
        id: u64,
        grids: &[(String, String)],
    ) -> AppResult<std::collections::BTreeMap<String, Vec<f64>>> {
        let s = self.get(id)?;
        let reporters: Vec<String> = grids
            .iter()
            .map(|(_, e)| crate::view3d::landscape::per_patch(e))
            .collect();
        let refs: Vec<&str> = reporters.iter().map(String::as_str).collect();
        let obs = s.bridge.observe(s.workspace(), &refs)?;
        let mut out = std::collections::BTreeMap::new();
        for ((name, _), v) in grids.iter().zip(&obs.values) {
            let values = match v {
                Ok(NlValue::List(items)) => items
                    .iter()
                    .map(|x| match x {
                        NlValue::Number(n) => *n,
                        _ => f64::NAN,
                    })
                    .collect(),
                Ok(_) => return Err(AppError::new(format!("{name} is not a list of numbers"))),
                Err(e) => return Err(AppError::new(format!("{name}: {}", e.message))),
            };
            out.insert(name.clone(), values);
        }
        Ok(out)
    }

    /// Whether the 3D tab's player follows the model's ticks (see `Session::watch_ticks`); for runs started from now on.
    pub fn watch_ticks(&self, id: u64, on: bool) -> AppResult<()> {
        self.get(id)?.watch_ticks.store(on, Ordering::SeqCst);
        Ok(())
    }

    /// The value of every slider, switch, chooser and input box of the model now, by its variable, and the ticks: what a kept run is
    /// made again with.
    pub fn settings_now(&self, id: u64) -> AppResult<(Option<f64>, Settings)> {
        use logos_landscape_record::SetValue;
        let s = self.get(id)?;
        let mut names: Vec<String> = Vec::new();
        for w in s.widgets() {
            let setting = matches!(
                w.data,
                WidgetData::Slider { .. }
                    | WidgetData::Switch { .. }
                    | WidgetData::Chooser { .. }
                    | WidgetData::Input { .. }
            );
            if let (true, Some(v)) = (setting, w.data.variable())
                && !v.trim().is_empty()
                && !names.iter().any(|n| n.eq_ignore_ascii_case(v))
            {
                names.push(v.to_owned());
            }
        }
        let refs: Vec<&str> = names.iter().map(String::as_str).collect();
        let obs = s.bridge.observe(s.workspace(), &refs)?;
        let mut out = Vec::new();
        for (name, v) in names.iter().zip(&obs.values) {
            let value = match v {
                Ok(NlValue::Number(n)) if n.is_finite() => SetValue::Number(*n),
                Ok(NlValue::Boolean(b)) => SetValue::Flag(*b),
                Ok(NlValue::String(t)) => SetValue::Text(t.clone()),
                Ok(_) => {
                    return Err(AppError::new(format!(
                        "The setting {name} holds a value a kept run can't set again (only numbers, true or false, and text)."
                    )));
                }
                Err(e) => return Err(AppError::new(format!("{name}: {}", e.message))),
            };
            out.push((name.clone(), value));
        }
        Ok((obs.ticks, out))
    }

    /// The turtles and links as the engine holds them now, for the 3D view: asks for a fresh agent frame
    /// (between two iterations when a run is going) and returns it as `landscape::encode_agents`'
    /// bytes. Both engines send the same frame, so this is one code path.
    pub fn agent_state(&self, id: u64) -> AppResult<Vec<u8>> {
        let s = self.get(id)?;
        let before = s.last_agents.lock().unwrap().as_ref().map(|a| a.sequence);
        s.bridge.snapshot(s.workspace(), false, true)?;
        let deadline = Instant::now() + Duration::from_secs(3);
        loop {
            if let Some(a) = s.last_agents.lock().unwrap().as_ref()
                && Some(a.sequence) != before
            {
                return Ok(crate::view3d::landscape::encode_agents(a));
            }
            if Instant::now() >= deadline {
                break;
            }
            std::thread::sleep(Duration::from_millis(2));
        }
        // No newer frame came (a sequence that restarted, say): the latest one is still the state.
        match s.last_agents.lock().unwrap().as_ref() {
            Some(a) => Ok(crate::view3d::landscape::encode_agents(a)),
            None => Err(AppError::new("the model has sent no agent state yet")),
        }
    }

    /// The world the model's folder describes (`gislayers::world_info`), for the public view's title and caption.
    pub fn world_info(&self, id: u64) -> AppResult<Option<crate::view3d::gislayers::WorldInfo>> {
        let s = self.get(id)?;
        Ok(s.path
            .parent()
            .and_then(crate::view3d::gislayers::world_info))
    }

    /// The folder the model's file is in: where its `logos.toml` and `data/` are.
    pub fn model_folder(&self, id: u64) -> AppResult<PathBuf> {
        let s = self.get(id)?;
        s.path
            .parent()
            .map(Path::to_path_buf)
            .ok_or_else(|| AppError::new("the model has no folder"))
    }

    /// Whether the recording the model's reference line names is there and still matches the saved model (`gislayers::reference_status`).
    pub fn reference_status(
        &self,
        id: u64,
        folder: &str,
    ) -> AppResult<crate::view3d::gislayers::ReferenceStatus> {
        let s = self.get(id)?;
        crate::view3d::gislayers::reference_status(&s.path, folder, s.is_dirty())
            .map_err(AppError::new)
    }

    /// Makes the recording the model's reference line names, from the saved file in a bridge process of its own. Refuses while the model has
    /// unsaved changes: the recording would be of a file that is not what the user is looking at.
    pub fn make_reference(&self, id: u64, value: Option<f64>) -> AppResult<String> {
        let s = self.get(id)?;
        if s.is_dirty() {
            return Err(AppError::new(
                "Save the model first. A recording is made from the saved file, and this model has changes that are not saved yet.",
            ));
        }
        crate::view3d::gislayers::make_reference(&s.path, value).map_err(AppError::new)
    }

    /// The model's file of names for its map (`gislayers::feature_labels`), as text.
    pub fn feature_labels(&self, id: u64, file: &str) -> AppResult<String> {
        let s = self.get(id)?;
        let dir = s
            .path
            .parent()
            .ok_or_else(|| AppError::new("the model has no folder"))?;
        crate::view3d::gislayers::feature_labels(dir, file).map_err(AppError::new)
    }

    /// A recording the model ships (`gislayers::reference_recording`), for the 3D view to compare the live run with.
    pub fn reference_recording(
        &self,
        id: u64,
        folder: &str,
    ) -> AppResult<crate::view3d::gislayers::ReferenceRecording> {
        let s = self.get(id)?;
        let dir = s
            .path
            .parent()
            .ok_or_else(|| AppError::new("the model has no folder"))?;
        crate::view3d::gislayers::reference_recording(dir, folder).map_err(AppError::new)
    }

    /// The gis files the model's code names (see `gislayers::find_files`), for the map and 3D view.
    pub fn gis_files(&self, id: u64) -> AppResult<crate::view3d::gislayers::GisFiles> {
        let s = self.get(id)?;
        let code = s.doc.lock().unwrap().nlogox.code().unwrap_or_default();
        let dir = s.path.parent().map(Path::to_path_buf).unwrap_or_default();
        let model = s
            .path
            .file_name()
            .map(|n| n.to_string_lossy().into_owned())
            .unwrap_or_default();
        Ok(crate::view3d::gislayers::find_files(&dir, &model, &code))
    }

    /// The model's turtle shapes in the order agent frames number them, as JSON (see
    /// `landscape::shape_list`).
    pub fn turtle_shapes(&self, id: u64) -> AppResult<Json> {
        let s = self.get(id)?;
        let doc = s.doc.lock().unwrap();
        Ok(crate::view3d::landscape::shape_list(&doc.nlogox))
    }

    // ---------------------------------------------------------------------- the document

    pub fn set_code(&self, id: u64, code: &str) -> AppResult<bool> {
        self.set_text(id, "code", code)
    }

    pub fn set_info(&self, id: u64, info: &str) -> AppResult<bool> {
        self.set_text(id, "info", info)
    }

    /// Sets the code or info text, recording an undo step unless this continues typing of
    /// the same kind.
    fn set_text(&self, id: u64, kind: &'static str, value: &str) -> AppResult<bool> {
        let s = self.get(id)?;
        {
            let mut doc = s.doc.lock().unwrap();
            let current = if kind == "code" {
                doc.nlogox.code()
            } else {
                doc.nlogox.info()
            }
            .unwrap_or_default();
            if current != value {
                let before = doc.nlogox.text().to_string();
                let r = if kind == "code" {
                    doc.nlogox.set_code(value)
                } else {
                    doc.nlogox.set_info(value)
                };
                r.map_err(|e| AppError::new(e.to_string()))?;
                doc.history.record(before, Some(kind), Instant::now());
            }
        }
        Ok(s.is_dirty())
    }

    /// Whether the model has steps to undo and redo.
    pub fn history(&self, id: u64) -> AppResult<(bool, bool)> {
        let s = self.get(id)?;
        let doc = s.doc.lock().unwrap();
        Ok((doc.history.can_undo(), doc.history.can_redo()))
    }

    pub fn save(&self, id: u64) -> AppResult<()> {
        let s = self.get(id)?;
        if s.untitled {
            return Err(AppError::new("A new model needs a name: use Save As."));
        }
        let mut doc = s.doc.lock().unwrap();
        doc.saved_text = write_doc(&doc, &s.path)?;
        doc.disk = disk_stamp(&s.path);
        Ok(())
    }

    /// Save As: writes the model, unsaved edits and all, to another `.nlogox` file and opens
    /// that file in its place; the old file stays as it was. The model reopens from the new
    /// file, so its project, its engine and the folder its code reads files from follow it,
    /// and the world starts afresh. Saving under the model's own name is a plain save.
    pub fn save_as(&self, id: u64, path: &Path) -> AppResult<ModelView> {
        let s = self.get(id)?;
        if same_file(&s.path, path) {
            self.save(id)?;
            return Ok(s.view(true, Vec::new(), None));
        }
        let ext = path
            .extension()
            .map(|e| e.to_string_lossy().to_ascii_lowercase());
        if ext.as_deref() != Some("nlogox") {
            return Err(AppError::new(format!(
                "{}: a model is saved as a .nlogox file.",
                path.display()
            )));
        }
        if self.id_of(path).is_some() {
            return Err(AppError::new(format!(
                "{} is open in Logos; close it first.",
                path.display()
            )));
        }
        write_doc(&s.doc.lock().unwrap(), path)?;
        // The code files the model includes (behavior.nls, an equation's .nls) go with it, before it
        // reopens: otherwise the new copy fails to compile with "cannot read the included file".
        let code = s.doc.lock().unwrap().nlogox.code().unwrap_or_default();
        copy_included_files(&s.path, path, &code);
        let view = self.open(path).map_err(|e| {
            AppError::new(format!(
                "Saved as {}, but it can't open: {}",
                path.display(),
                e.message
            ))
        })?;
        self.close(id)?;
        Ok(view)
    }

    /// Reopens a model on NetLogo, through the bridge, after a run on the native engine
    /// stopped where NetLogo would not. The world starts afresh from the file, as on
    /// opening; unsaved edits stay unsaved edits, and edited code runs once it is applied. The
    /// model gets a new id, as after Save As. It stays on NetLogo, and its experiments run
    /// there, until Logos restarts.
    pub fn reopen_on_netlogo(&self, id: u64) -> AppResult<ModelView> {
        let s = self.get(id)?;
        if s.engine == EngineKind::NetLogo {
            return Ok(s.view(true, Vec::new(), None));
        }
        self.netlogo_bridge().map_err(|why| {
            AppError::new(format!(
                "Reopening the model on NetLogo needs NetLogo, which can't start: {why}"
            ))
        })?;
        let _ = self.stop(id);
        let (text, saved) = {
            let doc = s.doc.lock().unwrap();
            (doc.nlogox.text().to_string(), doc.saved_text.clone())
        };
        self.on_netlogo.lock().unwrap().insert(s.path.clone());
        let mut view = match self.open(&s.path) {
            Ok(v) => v,
            Err(e) => {
                self.on_netlogo.lock().unwrap().remove(&s.path);
                return Err(e);
            }
        };
        self.close(id)?;
        if text != saved {
            let edited = self.restore(view.id, text)?;
            view.code = edited.code;
            view.info = edited.info;
            view.widgets = edited.widgets;
            view.dirty = edited.dirty;
        }
        Ok(view)
    }

    /// Every open model's path, current text, and whether it has unsaved edits; for autosave.
    pub fn texts(&self) -> Vec<(PathBuf, String, bool)> {
        let models: Vec<Arc<Session>> = self.models.lock().unwrap().values().cloned().collect();
        models
            .iter()
            .filter(|s| !s.untitled)
            .map(|s| {
                let doc = s.doc.lock().unwrap();
                let text = doc.nlogox.text().to_string();
                let dirty = text != doc.saved_text;
                (s.path.clone(), text, dirty)
            })
            .collect()
    }

    /// Looks for open models changed on disk by another program, and reports each change
    /// once. Nothing is reloaded: the user chooses.
    pub fn disk_changes(&self) -> Vec<DiskChange> {
        let models: Vec<Arc<Session>> = self.models.lock().unwrap().values().cloned().collect();
        let mut out = Vec::new();
        for s in models {
            let stamp = disk_stamp(&s.path);
            let mut doc = s.doc.lock().unwrap();
            if stamp == doc.disk {
                continue;
            }
            doc.disk = stamp;
            let dirty = doc.nlogox.text() != doc.saved_text;
            let Some((modified, _)) = stamp else {
                out.push(DiskChange {
                    id: s.id,
                    dirty,
                    missing: true,
                    modified_ms: None,
                });
                continue;
            };
            let Ok(text) = std::fs::read_to_string(&s.path) else {
                continue;
            };
            if text == doc.saved_text {
                continue; // touched, or our own save
            }
            // Half-written by the other program, perhaps; look again next time.
            if Nlogox::parse(text).is_err() {
                doc.disk = None;
                continue;
            }
            out.push(DiskChange {
                id: s.id,
                dirty,
                missing: false,
                modified_ms: modified
                    .duration_since(std::time::UNIX_EPOCH)
                    .ok()
                    .map(|d| d.as_millis() as u64),
            });
        }
        out
    }

    /// Replaces the model's text with the file on disk, dropping unsaved edits, and applies
    /// it, so the model that runs is the file's too: its code, and every interface value as
    /// the file has it. The world is kept, as Apply keeps it. For a change on disk and for
    /// File > Revert to saved.
    pub fn reload(&self, id: u64) -> AppResult<ModelView> {
        let s = self.get(id)?;
        let text = std::fs::read_to_string(&s.path)
            .map_err(|e| AppError::new(format!("{}: {e}", s.path.display())))?;
        let n = Nlogox::parse(text.clone()).map_err(|e| AppError::new(e.to_string()))?;
        {
            let mut doc = s.doc.lock().unwrap();
            doc.nlogox = n;
            doc.saved_text = text;
            doc.disk = disk_stamp(&s.path);
            doc.history.clear();
            // Apply sets the values of globals it hasn't set before: here, all of them.
            doc.applied_globals.clear();
        }
        self.apply(id)
    }

    /// Puts recovered text in place of the model's text, as unsaved edits.
    pub fn restore(&self, id: u64, text: String) -> AppResult<ModelView> {
        let s = self.get(id)?;
        let n = Nlogox::parse(text).map_err(|e| AppError::new(e.to_string()))?;
        {
            let mut doc = s.doc.lock().unwrap();
            // Restoring is one step that undo takes back.
            let before = doc.nlogox.text().to_string();
            doc.history.record(before, None, Instant::now());
            doc.nlogox = n;
        }
        Ok(s.view(true, Vec::new(), None))
    }

    /// What applying the edited code would remove from the world: breeds whose agents
    /// die and variables that lose their values. Changes nothing. A compile error is returned
    /// as an error with its span.
    pub fn apply_check(&self, id: u64) -> AppResult<RecompileResult> {
        let s = self.get(id)?;
        let (code, globals) = {
            let doc = s.doc.lock().unwrap();
            (
                doc.nlogox.code().unwrap_or_default(),
                interface_globals(&doc.nlogox),
            )
        };
        let _ops = s.ops.lock().unwrap();
        Ok(s.bridge
            .recompile(s.workspace(), &code, true, Some(&globals))?)
    }

    /// Compiles a piece of code written in a widget (a plot's or a pen's setup or update
    /// commands) against the model's edited code, without installing anything, and says where
    /// NetLogo's first compile error is in the piece.
    pub fn check_snippet(
        &self,
        id: u64,
        snippet: &str,
    ) -> AppResult<crate::editors::snippet::SnippetCheck> {
        let s = self.get(id)?;
        let (code, globals) = {
            let doc = s.doc.lock().unwrap();
            (
                doc.nlogox.code().unwrap_or_default(),
                interface_globals(&doc.nlogox),
            )
        };
        let (source, at) = crate::editors::snippet::source_with(&code, snippet);
        let _ops = s.ops.lock().unwrap();
        let r = s
            .bridge
            .check_with(s.workspace(), &source, Some(&globals))?;
        Ok(crate::editors::snippet::read_errors(
            &r.errors,
            at,
            snippet.encode_utf16().count(),
        ))
    }

    /// Installs the edited code in the interactive workspace the way NetLogo's Check button
    /// does: the world is kept. A forever run is stopped first, as NetLogo does. Globals
    /// of widgets added since the last Apply get the widgets' values.
    /// The copy of `code` with step markers, while the flow is watched. When the copy can't be
    /// made (the code doesn't parse), watching stops and the Flowchart is told why.
    fn watched_code(&self, s: &Session, code: &str, globals: &[String]) -> Option<String> {
        let w = s.flow_watch.lock().unwrap().clone()?;
        let upper: Vec<String> = globals.iter().map(|g| g.to_ascii_uppercase()).collect();
        match logos_project::flow::watch::instrument(code, &w.language, &upper, &w.entries) {
            Ok(c) => Some(c),
            Err(e) => {
                *s.flow_watch.lock().unwrap() = None;
                Self::set_flow_pause(s, false);
                (self.emit)(
                    "flow-watch",
                    json!({ "model": s.id, "on": false, "reason": e }),
                );
                None
            }
        }
    }

    /// Sets the bridge's pause after each step marker for the speed, or turns it off (
    /// the bridge pauses when it reads a marker line; the copy of the code has no pause).
    fn set_flow_pause(s: &Session, on: bool) {
        let seconds = if on {
            flow_pause(s.speed.load(Ordering::SeqCst))
        } else {
            0.0
        };
        let _ = s
            .bridge
            .flow_pause(s.workspace(), seconds, logos_project::flow::watch::MARK);
    }

    /// Starts or stops watching the flow. Starting compiles the code with
    /// step markers into the workspace (the model's code as edited, so it also applies it);
    /// stopping compiles the code without them. The model's file never changes.
    pub fn watch_flow(&self, id: u64, watch: Option<FlowWatch>) -> AppResult<()> {
        let s = self.get(id)?;
        // Make the copy first, so a reason it can't be made reaches the user.
        if let Some(w) = &watch {
            let (code, globals) = {
                let doc = s.doc.lock().unwrap();
                let globals: Vec<String> = interface_globals(&doc.nlogox)
                    .iter()
                    .map(|g| g.to_ascii_uppercase())
                    .collect();
                (doc.nlogox.code().unwrap_or_default(), globals)
            };
            logos_project::flow::watch::instrument(&code, &w.language, &globals, &w.entries)
                .map_err(AppError::new)?;
        }
        let on = watch.is_some();
        let was = s.flow_watch.lock().unwrap().is_some();
        *s.flow_watch.lock().unwrap() = watch;
        if was && !on {
            // A pause at a marker ends now, before the code without markers is compiled.
            Self::set_flow_pause(&s, false);
        }
        if on || was {
            if let Err(e) = self.apply(id) {
                *s.flow_watch.lock().unwrap() = None;
                return Err(e);
            }
            if on && s.flow_watch.lock().unwrap().is_none() {
                return Err(AppError::new(
                    "The flow can't be watched until the code compiles.",
                ));
            }
        }
        Ok(())
    }

    /// Changes the reporters the Flowchart shows while watching.
    pub fn set_flow_reporters(&self, id: u64, reporters: Vec<String>) -> AppResult<()> {
        let s = self.get(id)?;
        if let Some(w) = s.flow_watch.lock().unwrap().as_mut() {
            w.reporters = reporters;
        }
        Ok(())
    }

    pub fn apply(&self, id: u64) -> AppResult<ModelView> {
        let s = self.get(id)?;
        if s.run.lock().unwrap().active.is_some() {
            s.bridge.stop(s.workspace())?;
            let deadline = Instant::now() + STOP_TIMEOUT;
            while s.run.lock().unwrap().active.is_some() && Instant::now() < deadline {
                std::thread::sleep(Duration::from_millis(20));
            }
        }
        let (code, globals, new_globals) = {
            let doc = s.doc.lock().unwrap();
            let globals = interface_globals(&doc.nlogox);
            let new: Vec<String> = globals
                .iter()
                .filter(|g| !doc.applied_globals.contains(g))
                .cloned()
                .collect();
            (doc.nlogox.code().unwrap_or_default(), globals, new)
        };
        // Widgets that can't work as they are (no variable, a limit that isn't a number...)
        // are said before anything is installed.
        let bad = widget_errors(&s, &code);
        if !bad.is_empty() {
            return Ok(s.view(false, bad, None));
        }
        let _ops = s.ops.lock().unwrap();
        // While the flow is watched, the workspace gets the copy with step markers.
        let watched = self.watched_code(&s, &code, &globals);
        let errors = match s.bridge.recompile(
            s.workspace(),
            watched.as_deref().unwrap_or(&code),
            false,
            Some(&globals),
        ) {
            Ok(_) => {
                let declared = Arc::new(overlay::parse(&code));
                let had = {
                    let mut o = s.overlays.lock().unwrap();
                    let had = !o.0.is_empty() || !o.1.is_empty();
                    *o = declared.clone();
                    had
                };
                // Overlays the code no longer declares leave the view.
                if had && declared.0.is_empty() && declared.1.is_empty() {
                    let none = overlay::Bounds {
                        min_pxcor: 0,
                        max_pxcor: -1,
                        min_pycor: 0,
                        max_pycor: -1,
                    };
                    s.send_frame(overlay::encode(0, None, none, &[], &[], &[]));
                }
                let mut doc = s.doc.lock().unwrap();
                doc.applied_code = code;
                doc.applied_globals = globals;
                Vec::new()
            }
            Err(ClientError::Rpc(rpc)) if rpc.code == logos_protocol::codes::COMPILER_ERROR => {
                vec![AppError::from(ClientError::Rpc(rpc))]
            }
            Err(e) => return Err(e.into()),
        };
        if errors.is_empty() && watched.is_some() {
            Self::set_flow_pause(&s, true);
        }
        if errors.is_empty() {
            Self::sync_world(&s);
        }
        if errors.is_empty() {
            for w in s.widgets() {
                let Some(var) = w.data.variable() else {
                    continue;
                };
                if !new_globals.contains(&var.to_ascii_lowercase()) {
                    continue;
                }
                if let Some(cmd) = current_value(&w.data).and_then(|v| set_command(&w.data, &v)) {
                    let _ = s.bridge.command(s.workspace(), &cmd);
                }
            }
        }
        let mut errors = errors;
        if errors.is_empty() {
            // The code the widgets hold (monitors, buttons, plot and pen commands) compiles
            // with the code just installed.
            errors.extend(widget_code_errors(&s, &code_now(&s), &globals_now(&s)));
        }
        let plots_stale = {
            let doc = s.doc.lock().unwrap();
            doc.applied_plots != plots_signature(&doc.nlogox)
        };
        if errors.is_empty() && plots_stale {
            // Plots added or changed since the workspace was built are not in it.
            match self.rebuild_workspace(&s) {
                Ok(()) => {
                    // A rebuilt workspace runs the model's own code again.
                    if let Some(w) = self.watched_code(&s, &code_now(&s), &globals_now(&s)) {
                        let _ =
                            s.bridge
                                .recompile(s.workspace(), &w, false, Some(&globals_now(&s)));
                        Self::set_flow_pause(&s, true);
                    }
                }
                Err(e) => errors.push(e),
            }
        }
        self.snapshot(&s);
        self.refresh_monitors(&s);
        self.send_plots(&s);
        Ok(s.view(errors.is_empty(), errors, None))
    }

    /// Applies an interface edit (through span edits) and records it for undo. Returns
    /// the widgets and whether the widgets' global variables changed, in which case the model
    /// must be applied again before they exist in NetLogo.
    pub fn edit_widgets(
        &self,
        id: u64,
        edit: impl FnOnce(&mut Nlogox) -> Result<(), String>,
    ) -> AppResult<WidgetEdit> {
        let s = self.get(id)?;
        let (mut edited, sync) = {
            let mut doc = s.doc.lock().unwrap();
            let before = doc.nlogox.text().to_string();
            let globals_before = interface_globals(&doc.nlogox);
            if let Err(e) = edit(&mut doc.nlogox) {
                // A batch that fails part way leaves nothing changed.
                if doc.nlogox.text() != before {
                    doc.nlogox = Nlogox::parse(before).map_err(|e| AppError::new(e.to_string()))?;
                }
                return Err(AppError::new(e));
            }
            if doc.nlogox.text() != before {
                doc.history.record(before, None, Instant::now());
            }
            let edited = widget_edit(&doc, globals_before);
            // A plot added to a model whose code is applied goes to the running model at once.
            // With code or variables still to apply, Apply does it.
            let sync = edited.plots_changed
                && !edited.globals_changed
                && doc.nlogox.code().unwrap_or_default() == doc.applied_code
                && interface_globals(&doc.nlogox) == doc.applied_globals;
            (edited, sync)
        };
        if sync && s.run.lock().unwrap().active.is_none() {
            let _ops = s.ops.lock().unwrap();
            // A model that can't be rebuilt now keeps the plots to apply; Apply says why.
            if self.rebuild_workspace(&s).is_ok() {
                edited.plots_changed = false;
                self.send_plots(&s);
            }
        }
        Ok(edited)
    }

    /// Gives the model's workspace the plots the interface has now, which the workspace only
    /// reads from the model file when it opens (a plot added later is "no such plot" to it): a
    /// new workspace is opened from the model as edited, takes the world of the old one
    /// (`export-world` and `import-world` carry the agents, the globals, the ticks, the random
    /// numbers and the plots' points), and replaces it. The caller holds `ops`, and the code in
    /// the file is what the old workspace runs.
    fn rebuild_workspace(&self, s: &Arc<Session>) -> Result<(), AppError> {
        let signature = plots_signature(&s.doc.lock().unwrap().nlogox);
        let text = s.doc.lock().unwrap().nlogox.text().to_string();
        let stamp = format!("{}-{}", std::process::id(), s.id);
        // The model's own folder, so its include files are found; the temp folder when it is
        // read-only.
        let beside = s
            .path
            .parent()
            .filter(|d| d.is_dir() && !s.read_only)
            .map(|d| d.join(format!(".logos-sync-{stamp}.nlogox")));
        let tmp_world = std::env::temp_dir().join(format!("logos-sync-{stamp}.csv"));
        let model_file = match beside {
            Some(f) if std::fs::write(&f, &text).is_ok() => f,
            _ => {
                let f = std::env::temp_dir().join(format!("logos-sync-{stamp}.nlogox"));
                std::fs::write(&f, &text)
                    .map_err(|e| AppError::new(format!("{}: {e}", f.display())))?;
                f
            }
        };
        let cleanup = || {
            let _ = std::fs::remove_file(&model_file);
            let _ = std::fs::remove_file(&tmp_world);
        };
        let quoted = |p: &Path| {
            logos_nlogox::widgets::netlogo_string(&p.to_string_lossy().replace('\\', "/"))
        };
        let old = s.workspace();
        let result = (|| -> Result<WorkspaceId, AppError> {
            s.bridge
                .command(old, &format!("export-world {}", quoted(&tmp_world)))?;
            let opened = s.bridge.open(&model_file)?;
            let dispose_new = |why: AppError| {
                let _ = s.bridge.dispose(opened.workspace);
                why
            };
            if !opened.compiled {
                let first = opened.errors.first().map(|e| e.message.clone());
                return Err(dispose_new(AppError::new(format!(
                    "The model can't be given the new plots: {}",
                    first.unwrap_or_else(|| "it does not compile".into())
                ))));
            }
            if s.engine == EngineKind::Native {
                self.configure_native(&s.bridge, opened.workspace);
            }
            // The notes are for the first opening.
            let _ = self.engine_options(&s.bridge, s.engine, opened.workspace, &s.path);
            if let Err(e) = s.bridge.command(
                opened.workspace,
                &format!("import-world {}", quoted(&tmp_world)),
            ) {
                return Err(dispose_new(e.into()));
            }
            Ok(opened.workspace)
        })();
        cleanup();
        let new = result?;
        *s.workspace.lock().unwrap() = new;
        let _ = s.bridge.dispose(old);
        s.doc.lock().unwrap().applied_plots = signature;
        Ok(())
    }

    /// Gives the workspace the world the model's view now says (Add a place, or a change of the
    /// view's size), as NetLogo does when the world settings change: `resize-world` and
    /// `set-patch-size`, which clear the agents. Nothing happens when the view still says what
    /// the workspace was last given, so a model that sizes its own world in `setup` keeps it.
    fn sync_world(s: &Arc<Session>) {
        let (now, before) = {
            let doc = s.doc.lock().unwrap();
            (view_world(&doc.nlogox), doc.applied_world)
        };
        let Some((corners, patch)) = now else {
            return;
        };
        if Some((corners, patch)) == before {
            return;
        }
        let [x0, x1, y0, y1] = corners;
        let cmd = format!("resize-world {x0} {x1} {y0} {y1} set-patch-size {patch}");
        if s.bridge.command(s.workspace(), &cmd).is_ok() {
            s.doc.lock().unwrap().applied_world = Some((corners, patch));
        }
    }

    /// Undoes or redoes the last interface edit.
    pub fn undo_redo(&self, id: u64, redo: bool) -> AppResult<WidgetEdit> {
        let s = self.get(id)?;
        let mut doc = s.doc.lock().unwrap();
        let globals_before = interface_globals(&doc.nlogox);
        let current = doc.nlogox.text().to_string();
        let next = if redo {
            doc.history.redo(current)
        } else {
            doc.history.undo(current)
        };
        if let Some(text) = next {
            // The whole file goes back: code, info, widgets and experiments (one history).
            doc.nlogox = Nlogox::parse(text).map_err(|e| AppError::new(e.to_string()))?;
        }
        Ok(widget_edit(&doc, globals_before))
    }

    /// The open model with this file, if any.
    pub fn id_of(&self, path: &Path) -> Option<u64> {
        let models = self.models.lock().unwrap();
        models.values().find(|s| s.path == path).map(|s| s.id)
    }

    /// Sets the Interface tab's background for this model (`#rrggbb`), or takes the model's
    /// choice off for `None` so the Settings default applies: one undo step, a comment line in
    /// the code (`logos_project::background`).
    pub fn set_background(&self, id: u64, color: Option<&str>) -> AppResult<()> {
        let color = color.map(str::to_owned);
        self.edit_as(id, "user", &mut |m| {
            let code = m.code().map_err(|e| e.to_string())?;
            let new = background::set(&code, color.as_deref())?;
            if new != code {
                m.set_code(&new).map_err(|e| e.to_string())?;
            }
            Ok(match &color {
                Some(c) => format!("Set the Interface background to {c}"),
                None => "Cleared the Interface background".to_owned(),
            })
        })?;
        Ok(())
    }

    /// Edits an open model as one undo step labeled with `actor`, and tells the front end so
    /// the editors follow and the user can see the change. `edit` says what it did. Returns
    /// the file text before and after.
    pub fn edit_as(
        &self,
        id: u64,
        actor: &str,
        edit: &mut dyn FnMut(&mut Nlogox) -> Result<String, String>,
    ) -> AppResult<(String, String)> {
        let s = self.get(id)?;
        let summary;
        let (before, after, view) = {
            let mut doc = s.doc.lock().unwrap();
            let before = doc.nlogox.text().to_string();
            let globals_before = interface_globals(&doc.nlogox);
            match edit(&mut doc.nlogox) {
                Ok(s) => summary = s,
                Err(e) => {
                    if doc.nlogox.text() != before {
                        doc.nlogox =
                            Nlogox::parse(before).map_err(|e| AppError::new(e.to_string()))?;
                    }
                    return Err(AppError::new(e));
                }
            }
            let after = doc.nlogox.text().to_string();
            if after != before {
                doc.history.record_by(before.clone(), actor);
            }
            (before, after, widget_edit(&doc, globals_before))
        };
        if after != before {
            let change =
                logos_capabilities::Change::between(&s.path, summary.clone(), &before, &after);
            (self.emit)(
                "model-edited",
                json!({
                    "model": id, "actor": actor, "summary": summary, "edit": view, "change": change,
                }),
            );
        }
        Ok((before, after))
    }

    /// Runs commands for a client of the local API and returns what they printed, with the
    /// tick counter afterwards. The Command Center shows the output too.
    pub fn command_capture(&self, id: u64, source: &str) -> AppResult<(String, Option<f64>)> {
        let s = self.get(id)?;
        self.owns_calls(&s);
        *s.capture.lock().unwrap() = Some(String::new());
        let result = self.command(id, source);
        self.caught_up();
        let output = s.capture.lock().unwrap().take().unwrap_or_default();
        result?;
        let ticks = s
            .bridge
            .observe(s.workspace(), &[])
            .ok()
            .and_then(|o| o.ticks);
        Ok((output, ticks))
    }

    /// Runs `source` like a forever button, for a client of the local API: at most `repeat`
    /// iterations, ending early when `until` reports true. The run strip and the view show it
    /// as any run; it waits for the end.
    pub fn run_for(
        &self,
        id: u64,
        source: &str,
        repeat: Option<u64>,
        until: Option<String>,
    ) -> AppResult<(Finished, String)> {
        let s = self.get(id)?;
        self.owns_calls(&s);
        {
            let mut run = s.run.lock().unwrap();
            if run.active.is_some() {
                return Err(AppError::new("The model is already running."));
            }
            run.active = Some(ForeverRun {
                button: None,
                run: 0,
            });
        }
        *s.capture.lock().unwrap() = Some(String::new());
        let options = RunOptions {
            stop_when: until,
            ..Self::run_options(&s)
        };
        let started = {
            let _ops = s.ops.lock().unwrap();
            s.bridge
                .run_with(s.workspace(), source, repeat, &self.streams(&s), &options)
        };
        let run = match started {
            Ok(r) => r,
            Err(e) => {
                s.run.lock().unwrap().active = None;
                s.capture.lock().unwrap().take();
                return Err(e.into());
            }
        };
        if let Some(a) = s.run.lock().unwrap().active.as_mut() {
            a.run = run;
        }
        (self.emit)(
            "model-run",
            json!({ "model": s.id, "running": true, "button": null }),
        );
        let ws = s.workspace();
        let finished = self
            .finishes
            .wait(ws.0, run, Duration::from_secs(365 * 24 * 3600))
            .unwrap_or(Finished {
                reason: "error".into(),
                ticks: None,
                error: Some(json!({ "message": "no answer from the bridge" })),
                iterations: 0,
            });
        self.caught_up();
        *s.run.lock().unwrap() = RunControl::default();
        let output = s.capture.lock().unwrap().take().unwrap_or_default();
        (self.emit)(
            "model-run",
            json!({
                "model": s.id,
                "running": false,
                "button": null,
                "reason": finished.reason,
                "ticks": finished.ticks,
                "error": (finished.reason == "error").then(|| run_error(&finished)),
            }),
        );
        let _ops = s.ops.lock().unwrap();
        self.refresh_monitors(&s);
        Ok((finished, output))
    }

    /// The file text of an open model, as edited.
    pub fn text_of(&self, path: &Path) -> Option<String> {
        let models = self.models.lock().unwrap();
        let s = models.values().find(|s| s.path == path)?;
        Some(s.doc.lock().unwrap().nlogox.text().to_string())
    }

    /// Applies edits a rename made outside the code (widgets, experiments) to an open model.
    /// `server_text` is the file the edits' offsets refer to; the model's own code is kept.
    pub fn apply_outside_edits(
        &self,
        path: &Path,
        server_text: &str,
        mut edits: Vec<(std::ops::Range<usize>, String)>,
    ) -> Option<(u64, String)> {
        let s = {
            let models = self.models.lock().unwrap();
            models.values().find(|s| s.path == path)?.clone()
        };
        edits.sort_by_key(|e| std::cmp::Reverse(e.0.start));
        let mut text = server_text.to_string();
        for (r, new) in edits {
            if r.end <= text.len() && text.is_char_boundary(r.start) && text.is_char_boundary(r.end)
            {
                text.replace_range(r, &new);
            }
        }
        let mut doc = s.doc.lock().unwrap();
        let code = doc.nlogox.code().unwrap_or_default();
        let mut n = Nlogox::parse(text).ok()?;
        n.set_code(&code).ok()?;
        doc.nlogox = n;
        Some((s.id, doc.nlogox.text().to_string()))
    }

    /// The extensions a model's code declares, lower case and sorted.
    pub fn extensions_of(&self, id: u64) -> AppResult<Vec<String>> {
        let s = self.get(id)?;
        let code = s.doc.lock().unwrap().nlogox.code().unwrap_or_default();
        let mut out: Vec<String> = logos_syntax::structure_of([code.as_str()])
            .extensions
            .iter()
            .map(|e| e.to_ascii_lowercase())
            .collect();
        out.sort();
        out.dedup();
        Ok(out)
    }

    pub fn widgets_of(&self, id: u64) -> AppResult<Vec<Widget>> {
        Ok(self.get(id)?.widgets())
    }

    /// Names the code uses but doesn't define, and procedures nothing runs, with the widget each
    /// could become, and the widgets Build code made from the model's concept chart.
    /// Included files count as the model's code.
    pub fn infer_unbound(
        &self,
        id: u64,
        language: &dyn Fn(&[String]) -> Option<Arc<logos_syntax::Language>>,
    ) -> AppResult<logos_lsp::unbound::UnboundReport> {
        let s = self.get(id)?;
        let model = s.doc.lock().unwrap().nlogox.clone();
        let code = model.code().unwrap_or_default();
        let structure = logos_syntax::structure_of([code.as_str()]);
        let dir = s.path.parent().unwrap_or(Path::new("."));
        let extra: Vec<String> = structure
            .includes
            .iter()
            .filter_map(|inc| std::fs::read_to_string(dir.join(inc)).ok())
            .collect();
        let mut extensions: Vec<String> = structure
            .extensions
            .iter()
            .map(|e| e.to_ascii_lowercase())
            .collect();
        extensions.sort();
        extensions.dedup();
        let lang = language(&extensions);
        let mut report = logos_lsp::unbound::infer_unbound(&model, &extra, lang.as_deref());
        if let Some(f) = std::fs::read_to_string(logos_project::flow::charts::main_file(&s.path))
            .ok()
            .and_then(|t| logos_project::flow::FlowFile::parse(&t).ok())
        {
            logos_capabilities::flow::with_chart_widgets(&mut report, &model, &f);
        }
        Ok(report)
    }

    pub fn outline(
        &self,
        id: u64,
        language: &dyn Fn(&[String]) -> Option<Arc<logos_syntax::Language>>,
    ) -> AppResult<Vec<OutlineEntry>> {
        let s = self.get(id)?;
        let code = s.doc.lock().unwrap().nlogox.code().unwrap_or_default();
        Ok(outline(&code, language))
    }
}

/// The result of an interface edit, for the front end.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct WidgetEdit {
    pub widgets: Vec<Widget>,
    pub dirty: bool,
    /// The widgets now define different global variables than before the edit.
    pub globals_changed: bool,
    /// The plots (added, removed or changed) are not in the running model yet: Apply gives
    /// them to it.
    pub plots_changed: bool,
    pub can_undo: bool,
    pub can_redo: bool,
    /// The code and info after the edit, so the editors can follow an undo.
    pub code: String,
    pub info: String,
    /// Who made the step undo would take back: `user`, `assistant` or a client's name.
    pub undo_actor: Option<String>,
}

/// The first view's corners (min x, max x, min y, max y) and patch size.
fn view_world(n: &Nlogox) -> Option<([i32; 4], f64)> {
    n.typed_widgets().into_iter().find_map(|w| match w.data {
        WidgetData::View {
            min_pxcor,
            max_pxcor,
            min_pycor,
            max_pycor,
            patch_size,
            ..
        } => Some(([min_pxcor, max_pxcor, min_pycor, max_pycor], patch_size)),
        _ => None,
    })
}

/// NetLogo says only "Can't find extension: landscape" for an extension that is part of Logos: the
/// words that say what to do about it. `None` when no error is that one, or on the native engine.
fn missing_extension_hint(engine: EngineKind, errors: &[AppError]) -> Option<String> {
    if engine != EngineKind::NetLogo {
        return None;
    }
    let uses_landscape = errors.iter().any(|e| {
        e.message
            .to_ascii_lowercase()
            .contains("can't find extension: landscape")
    });
    uses_landscape.then(|| {
        "NetLogo 7.0.4 doesn't have the `landscape` extension: it is part of Logos. Run this model \
         on the Logos native engine (Settings, Running models), or read the data with plain NetLogo \
         (file-open and file-read) so the model also opens in NetLogo."
            .to_string()
    })
}

/// The values the interface's variables hold, as the widgets show them: (widget index, value)
/// for each variable that was read and fits its widget.
fn widget_changes(
    widgets: &[Widget],
    variables: &[(usize, String)],
    values: &[Result<NlValue, logos_protocol::RpcError>],
) -> Vec<Json> {
    variables
        .iter()
        .zip(values)
        .filter_map(|((index, _), v)| {
            let w = widgets.iter().find(|w| w.index == *index)?;
            let value = widget_value_of(&w.data, v.as_ref().ok()?)?;
            let value = match value {
                WidgetValue::Number(n) => json!({ "kind": "number", "value": n }),
                WidgetValue::Bool(b) => json!({ "kind": "bool", "value": b }),
                WidgetValue::Choice(i) => json!({ "kind": "choice", "value": i }),
                WidgetValue::Text(t) => json!({ "kind": "text", "value": t }),
            };
            Some(json!({ "index": index, "value": value }))
        })
        .collect()
}

fn interface_globals(n: &Nlogox) -> Vec<String> {
    let mut v: Vec<String> = n
        .typed_widgets()
        .iter()
        .filter_map(|w| w.data.variable().map(str::to_ascii_lowercase))
        .collect();
    v.sort();
    v
}

/// The plots of the interface, as the workspace needs them: each one's name, axes, pens and
/// code (not where it is on the page). Two files with the same signature give a workspace the
/// same plots.
fn plots_signature(n: &Nlogox) -> String {
    n.typed_widgets()
        .iter()
        .filter(|w| matches!(w.data, WidgetData::Plot { .. }))
        .map(|w| format!("{:?}|{:?}", w.display, w.data))
        .collect::<Vec<_>>()
        .join(
            "
",
        )
}

/// A problem with a widget, as Problems lists it: `widget` as its source.
fn widget_problem(message: String) -> AppError {
    AppError {
        message,
        span: None,
        detail: Some("widget".into()),
    }
}

fn code_now(s: &Session) -> String {
    s.doc.lock().unwrap().nlogox.code().unwrap_or_default()
}

fn globals_now(s: &Session) -> Vec<String> {
    interface_globals(&s.doc.lock().unwrap().nlogox)
}

/// The problems with the widgets that stop them working (no variable, a limit that isn't a
/// number, two widgets for one variable, a plot with no name...), each naming its widget.
fn widget_errors(s: &Session, code: &str) -> Vec<AppError> {
    let file = s.nlogox();
    logos_nlogox::validate::validate_widgets(&file, &logos_project::check::code_names(code))
        .into_iter()
        .filter(|p| p.level == logos_nlogox::validate::Level::Error)
        .map(|p| widget_problem(p.text()))
        .collect()
}

/// The widgets' code (monitor reporters, button commands, plot and pen commands, slider limits
/// that are reporters) that does not compile with the model's code, each naming its widget.
fn widget_code_errors(s: &Session, code: &str, globals: &[String]) -> Vec<AppError> {
    let file = s.nlogox();
    logos_nlogox::validate::check_widget_code(&file, code, |source| {
        match s.bridge.check_with(s.workspace(), source, Some(globals)) {
            Ok(r) => r.errors.first().map(|e| e.message.clone()),
            Err(e) => Some(e.to_string()),
        }
    })
    .into_iter()
    .map(|p| widget_problem(p.text()))
    .collect()
}

fn widget_edit(doc: &Doc, globals_before: Vec<String>) -> WidgetEdit {
    WidgetEdit {
        widgets: doc.nlogox.typed_widgets(),
        dirty: doc.nlogox.text() != doc.saved_text,
        globals_changed: interface_globals(&doc.nlogox) != globals_before,
        plots_changed: plots_signature(&doc.nlogox) != doc.applied_plots,
        can_undo: doc.history.can_undo(),
        can_redo: doc.history.can_redo(),
        code: doc.nlogox.code().unwrap_or_default(),
        info: doc.nlogox.info().unwrap_or_default(),
        undo_actor: doc.history.undo_actor().map(String::from),
    }
}

fn run_error(f: &Finished) -> AppError {
    let e = f.error.clone().unwrap_or(Json::Null);
    let message = e
        .get("message")
        .and_then(Json::as_str)
        .unwrap_or("runtime error")
        .to_string();
    let agent = e.get("agent").and_then(Json::as_str);
    let procedure = e.get("procedure").and_then(Json::as_str);
    AppError {
        message,
        span: None,
        detail: match (agent, procedure) {
            (None, None) => None,
            (a, p) => Some(
                [
                    a.map(|a| format!("error while {a} running")),
                    p.map(|p| format!("called by procedure {p}")),
                ]
                .into_iter()
                .flatten()
                .collect::<Vec<_>>()
                .join(", "),
            ),
        },
    }
}

/// The speed slider (0 to 100) as NetLogo's speed (-50 to 50): 50 on the slider is
/// NetLogo's normal speed (0), and 100 runs without pacing.
pub fn netlogo_speed(slider: u64) -> Option<f64> {
    (slider < 100).then_some(slider as f64 - 50.0)
}

// ------------------------------------------------------------- what the mobile companion reads

impl Sessions {
    /// The open models' ids, in the order they were opened.
    pub fn ids(&self) -> Vec<u64> {
        let mut ids: Vec<u64> = self.models.lock().unwrap().keys().copied().collect();
        ids.sort_unstable();
        ids
    }

    /// Whether a forever run is going, the button that started it, and the ticks last read.
    pub fn run_state(&self, id: u64) -> AppResult<(bool, Option<usize>, Option<f64>)> {
        let s = self.get(id)?;
        let active = s.run.lock().unwrap().active.clone();
        let ticks = *s.last_ticks.lock().unwrap();
        Ok((active.is_some(), active.and_then(|r| r.button), ticks))
    }

    /// Every monitor's value now, as `model-monitors` sends them, and the ticks.
    pub fn monitors_now(&self, id: u64) -> AppResult<(Option<f64>, Vec<MonitorValue>)> {
        let s = self.get(id)?;
        let monitors = s.monitors();
        let reporters: Vec<&str> = if monitors.is_empty() {
            vec!["ticks"]
        } else {
            monitors.iter().map(|(_, r, _)| r.as_str()).collect()
        };
        let obs = s.bridge.observe(s.workspace(), &reporters)?;
        let values = monitors
            .iter()
            .zip(&obs.values)
            .map(|((index, _, precision), v)| MonitorValue {
                index: *index,
                text: match v {
                    Ok(v) => values::display(v, Some(*precision)),
                    Err(_) => "N/A".into(),
                },
                error: v.is_err(),
            })
            .collect();
        Ok((obs.ticks, values))
    }

    /// Every plot as it is now, as `model-plots` sends them with `full`.
    pub fn plots_now(&self, id: u64) -> AppResult<Json> {
        let s = self.get(id)?;
        let p = s.bridge.plots(s.workspace())?;
        Ok(serde_json::to_value(&p.plots).unwrap_or_default())
    }

    /// The speed slider's value, 0 to 100.
    pub fn speed_now(&self, id: u64) -> AppResult<u64> {
        Ok(self.get(id)?.speed.load(Ordering::SeqCst))
    }

    /// Sends the view once more, for a phone's live view that starts while the model is idle;
    /// a running model sends frames of its own.
    pub fn redraw(&self, id: u64) -> AppResult<()> {
        let s = self.get(id)?;
        let _ops = s.ops.lock().unwrap();
        if s.run.lock().unwrap().active.is_none() {
            self.snapshot(&s);
        }
        Ok(())
    }

    /// Whether the model's flow is being watched.
    pub fn flow_watched(&self, id: u64) -> AppResult<bool> {
        Ok(self.get(id)?.flow_watch.lock().unwrap().is_some())
    }
}

/// The model's link breeds (plural names, lower case) in declaration order, from its code and the `.nls` files it includes.
pub(crate) fn link_breeds_of(code: &str, dir: &Path) -> Vec<String> {
    let mut sources = vec![code.to_owned()];
    sources.extend(
        logos_capabilities::view_hints::include_files(code, dir)
            .into_iter()
            .filter_map(|(_, p)| std::fs::read_to_string(p).ok()),
    );
    logos_syntax::structure_of(sources.iter().map(String::as_str))
        .breeds
        .into_iter()
        .filter(|b| b.is_link)
        .map(|b| b.name.to_ascii_lowercase())
        .collect()
}

/// Copies the `.nls` files named in the code's `__includes` from the old model's folder to the new
/// one's, when the folders differ. An entry that leaves the folder (`..`, an absolute path) stays where
/// it is, and a file already there is never overwritten.
fn copy_included_files(old_model: &Path, new_model: &Path, code: &str) {
    let (Some(from), Some(to)) = (old_model.parent(), new_model.parent()) else {
        return;
    };
    for entry in logos_syntax::structure_of([code]).includes {
        let rel = Path::new(&entry);
        let inside = rel.is_relative()
            && rel
                .components()
                .all(|c| matches!(c, std::path::Component::Normal(_)));
        if !inside || !entry.to_ascii_lowercase().ends_with(".nls") {
            continue;
        }
        let (src, dst) = (from.join(rel), to.join(rel));
        if dst.exists() || !src.is_file() {
            continue;
        }
        if let Some(parent) = dst.parent() {
            let _ = std::fs::create_dir_all(parent);
        }
        let _ = std::fs::copy(&src, &dst);
    }
    // The module libraries' settings go with the files they wrote: without them the Behavior and Environment rows
    // say "Not added yet" and the panels would start over.
    for name in [
        logos_capabilities::behavior::SETTINGS_FILE,
        logos_capabilities::behavior::LEGACY_SETTINGS_FILE,
        logos_capabilities::ecology::SETTINGS_FILE,
        logos_capabilities::ecology::LEGACY_SETTINGS_FILE,
    ] {
        let (src, dst) = (from.join(name), to.join(name));
        if src.is_file() && !dst.exists() {
            let _ = std::fs::copy(&src, &dst);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn set_commands() {
        let slider = WidgetData::Slider {
            variable: "rate".into(),
            min: "0".into(),
            max: "1".into(),
            step: "0.1".into(),
            value: 0.5,
            units: None,
            vertical: false,
        };
        assert_eq!(
            set_command(&slider, &WidgetValue::Number(0.25)).unwrap(),
            "set rate 0.25"
        );
        assert_eq!(set_command(&slider, &WidgetValue::Bool(true)), None);
        let input = WidgetData::Input {
            variable: "name".into(),
            input_type: "string".into(),
            value: String::new(),
            multiline: false,
        };
        assert_eq!(
            set_command(&input, &WidgetValue::Text("a \"b\"".into())).unwrap(),
            "set name \"a \\\"b\\\"\""
        );
        let number = WidgetData::Input {
            variable: "n".into(),
            input_type: "number".into(),
            value: String::new(),
            multiline: false,
        };
        assert_eq!(set_command(&number, &WidgetValue::Text("x".into())), None);
        assert_eq!(
            set_command(&number, &WidgetValue::Text(" 3 ".into())).unwrap(),
            "set n 3"
        );
    }

    #[test]
    fn agent_wrapping() {
        assert_eq!(for_agents("observer", "fd 1"), "fd 1");
        assert_eq!(for_agents("Turtle", "fd 1"), "ask turtles [\nfd 1\n]");
    }

    #[test]
    fn speeds() {
        assert_eq!(netlogo_speed(100), None);
        assert_eq!(netlogo_speed(50), Some(0.0));
        assert_eq!(netlogo_speed(0), Some(-50.0));
    }
}

/// The app's sessions on the native engine with no NetLogo: a model opens on the
/// native bridge, and its buttons, a forever run, monitors, the Command Center, the view's
/// frames and Apply work through the same calls the front end makes.
pub mod mouse;

#[cfg(test)]
mod native_tests;

#[cfg(test)]
mod read_only_tests {
    use super::{AppError, EngineKind, missing_extension_hint, read_only_place};

    /// A library model under Program Files can't be saved: the view says so. A read-only file counts, a writable folder doesn't, and
    /// the check leaves nothing behind.
    #[test]
    fn a_model_that_cant_be_saved_where_it_is_is_marked_read_only() {
        let dir = tempfile::tempdir().unwrap();
        let model = dir.path().join("m.nlogox");
        std::fs::write(&model, "x").unwrap();
        assert!(!read_only_place(&model));
        assert_eq!(std::fs::read_dir(dir.path()).unwrap().count(), 1);
        let mut p = std::fs::metadata(&model).unwrap().permissions();
        p.set_readonly(true);
        std::fs::set_permissions(&model, p.clone()).unwrap();
        assert!(read_only_place(&model));
        #[allow(clippy::permissions_set_readonly_false)]
        p.set_readonly(false);
        std::fs::set_permissions(&model, p).unwrap();
        // A folder that refuses new files (not for root, who may write anyway).
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            std::fs::set_permissions(dir.path(), std::fs::Permissions::from_mode(0o555)).unwrap();
            let probe = dir.path().join("probe");
            if std::fs::write(&probe, "").is_err() {
                assert!(read_only_place(&model));
            }
            std::fs::set_permissions(dir.path(), std::fs::Permissions::from_mode(0o755)).unwrap();
        }
        // A folder that isn't there can't be checked: not read-only.
        assert!(!read_only_place(&dir.path().join("gone").join("m.nlogox")));
    }

    #[test]
    fn netlogo_missing_the_landscape_extension_is_told_what_to_do() {
        let err = |m: &str| AppError::new(m);
        let errors = [err("Can't find extension: landscape")];
        let hint = missing_extension_hint(EngineKind::NetLogo, &errors).unwrap();
        assert!(
            hint.contains("native engine") && hint.contains("file-read"),
            "{hint}"
        );
        assert!(missing_extension_hint(EngineKind::Native, &errors).is_none());
        assert!(missing_extension_hint(EngineKind::NetLogo, &[err("Nothing named X")]).is_none());
    }
}

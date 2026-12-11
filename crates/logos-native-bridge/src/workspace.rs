//! A workspace: one model on the native engine, on a thread of its own that answers the
//! workspace's requests in the order they arrive (PROTOCOL.md section 4). During a run
//! (`workspace.run`) the requests that may come between iterations are answered there, and the
//! others are refused as busy, as the Java bridge does.

use std::collections::VecDeque;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::mpsc::{Receiver, RecvError, RecvTimeoutError, Sender, TryRecvError};
use std::sync::{Arc, Condvar, Mutex};
use std::thread::JoinHandle;
use std::time::{Duration, Instant};

use logos_bridge_client::protocol::binary::{DataFrame, ViewFrame};
use logos_engine_native::compile::CompileError;
use logos_engine_native::eval::{
    AtDisplay, Error as EvalError, UserAnswer, UserDialog, UserRequest,
};
use logos_engine_native::{Interface, Model, ModelError, Value};
use logos_syntax::Language;
use serde_json::{Value as Json, json};

use crate::flow_pause::FlowPause;
use crate::frames::{self, Indexes};
use crate::model_file::{self, ModelFile};
use crate::outbox::{Outbox, code};
use crate::pace;
use crate::plot_sync::PlotSync;
use crate::render::Renderer;

/// A request for a workspace.
pub struct Job {
    pub id: u64,
    pub method: String,
    pub params: Json,
}

/// A workspace's requests as they come. A `display` inside a run's iteration answers the
/// observations that wait (PROTOCOL.md, `workspace.run`, "display"); a request it takes off
/// the channel and can't answer there (a command, a stop) is held, in order, for the run to
/// take between iterations, and nothing that came after it is answered before it.
pub struct Inbox {
    jobs: Mutex<Receiver<Job>>,
    held: Mutex<VecDeque<Job>>,
}

impl Inbox {
    fn new(jobs: Receiver<Job>) -> Inbox {
        Inbox {
            jobs: Mutex::new(jobs),
            held: Mutex::default(),
        }
    }

    fn held(&self) -> Option<Job> {
        self.held.lock().unwrap().pop_front()
    }

    fn recv(&self) -> Result<Job, RecvError> {
        match self.held() {
            Some(job) => Ok(job),
            None => self.jobs.lock().unwrap().recv(),
        }
    }

    fn try_recv(&self) -> Result<Job, TryRecvError> {
        match self.held() {
            Some(job) => Ok(job),
            None => self.jobs.lock().unwrap().try_recv(),
        }
    }

    fn recv_timeout(&self, timeout: Duration) -> Result<Job, RecvTimeoutError> {
        match self.held() {
            Some(job) => Ok(job),
            None => self.jobs.lock().unwrap().recv_timeout(timeout),
        }
    }

    /// The next request when it is an observation and nothing waits before it.
    fn next_observation(&self) -> Option<Job> {
        let mut held = self.held.lock().unwrap();
        if !held.is_empty() {
            return None;
        }
        match self.jobs.lock().unwrap().try_recv() {
            Ok(job) if job.method == "workspace.observe" => Some(job),
            Ok(job) => {
                held.push_back(job);
                None
            }
            Err(_) => None,
        }
    }

    /// Whether a stop is among the requests held for the run.
    fn stop_waits(&self) -> bool {
        self.held
            .lock()
            .unwrap()
            .iter()
            .any(|j| matches!(j.method.as_str(), "workspace.stop" | "workspace.dispose"))
    }
}

/// What a `display` inside a run's iteration draws with: the run's streams and pace, which
/// the run lends for the iteration and takes back after it.
struct Shown {
    run: u32,
    view: Option<Stream>,
    agents: Option<Stream>,
    speed: Option<f64>,
    frame_rate: f64,
    /// When the iteration began or its last display was done: the pace after it counts from it.
    from: Instant,
    displayed: bool,
}

/// The answers to the `user-*` primitives' questions that the client sent
/// (`workspace.userReply`), each with its request's number, until the question takes it: the
/// server puts them here while the workspace's thread waits inside the model's code.
pub type Replies = (Mutex<Vec<(u64, Json)>>, Condvar);

/// The server's handle on a workspace's thread.
pub struct Handle {
    pub jobs: Sender<Job>,
    /// Set to halt the code that is running, before the workspace is disposed.
    pub halt: Arc<AtomicBool>,
    pub replies: Arc<Replies>,
    /// Watch the flow's pause after a marker line, set by the server at once.
    pub flow: Arc<FlowPause>,
    pub thread: JoinHandle<()>,
}

/// The stack each workspace's thread gets: the interpreter recurses as NetLogo's procedures
/// do, as in the engine's own tests.
const STACK: usize = 512 << 20;

/// Starts a workspace's thread, which opens the model `open` asks for and answers it.
pub fn start(id: u64, open: Job, out: Outbox, jobs: Receiver<Job>, sender: Sender<Job>) -> Handle {
    let halt = Arc::new(AtomicBool::new(false));
    let replies: Arc<Replies> = Arc::default();
    let flow: Arc<FlowPause> = Arc::default();
    let thread = {
        let halt = Arc::clone(&halt);
        let replies = Arc::clone(&replies);
        let flow = Arc::clone(&flow);
        std::thread::Builder::new()
            .name(format!("logos-native-workspace-{id}"))
            .stack_size(STACK)
            .spawn(move || {
                let jobs = Arc::new(Inbox::new(jobs));
                let inbox = Arc::clone(&jobs);
                let Some(mut ws) = Workspace::open(id, &open, out, halt, replies, flow, inbox)
                else {
                    return;
                };
                while let Ok(job) = jobs.recv() {
                    if !ws.handle(job, &jobs) {
                        break;
                    }
                }
            })
            .expect("start a workspace thread")
    };
    Handle {
        jobs: sender,
        halt,
        replies,
        flow,
        thread,
    }
}

/// Byte offsets into `text` as UTF-16 code units, which the protocol's spans count.
fn utf16(text: &str, byte: usize) -> u64 {
    let mut b = byte.min(text.len());
    while !text.is_char_boundary(b) {
        b -= 1;
    }
    text[..b].encode_utf16().count() as u64
}

fn span(start: u64, end: u64, file: Option<&str>) -> Json {
    json!({ "start": start, "end": end, "file": file })
}

/// A compile error in typed commands or a reporter, with its position in the text as typed.
fn snippet_error(e: &ModelError, text: &str, reporter: bool) -> Option<(String, Json)> {
    match e {
        ModelError::Compile(CompileError::Syntax(errors)) => {
            let first = errors.first()?;
            let at = Model::snippet_offset(reporter);
            let start = first.span.start.saturating_sub(at);
            let end = first.span.end.saturating_sub(at).max(start);
            Some((
                first.message.clone(),
                span(utf16(text, start), utf16(text, end), None),
            ))
        }
        ModelError::Compile(CompileError::Invalid(message)) => {
            Some((message.clone(), span(0, utf16(text, text.len()), None)))
        }
        _ => None,
    }
}

/// The protocol's error for something that went wrong running code: its code, message and
/// data. Runtime errors carry NetLogo's message; like the Java bridge, the agent and the
/// procedure are not given.
fn code_error(e: &ModelError, text: &str, reporter: bool) -> (i64, String, Json) {
    if let Some((message, span)) = snippet_error(e, text, reporter) {
        return (code::COMPILER_ERROR, message, json!({ "span": span }));
    }
    let message = match e {
        ModelError::Runtime(EvalError::Halted) => "The model was halted.".to_owned(),
        other => other.to_string(),
    };
    (
        code::RUNTIME_ERROR,
        message.clone(),
        json!({ "agent": null, "procedure": null, "netlogoStack": message }),
    )
}

/// `ErrorData` for observe results and notifications: the code and message with the data.
fn error_data((code, message, data): (i64, String, Json)) -> Json {
    let mut out = json!({ "code": code, "message": message });
    if let (Some(o), Json::Object(d)) = (out.as_object_mut(), data) {
        o.extend(d);
    }
    out
}

fn ticks_json(ticks: Option<f64>) -> Json {
    ticks.map_or(Json::Null, |t| json!(t))
}

/// A stream of frames of one kind during a run.
#[derive(Debug, Clone)]
struct Stream {
    every_ticks: f64,
    gap: Duration,
    on_ticks: bool,
    sequence: u64,
    last_progress: f64,
    last_ticks: Option<f64>,
    last_iteration: u64,
    next_due: Instant,
}

impl Stream {
    fn from_json(v: &Json) -> Option<Stream> {
        if v.is_null() {
            return None;
        }
        let every_ticks = v["everyTicks"].as_f64().unwrap_or(1.0).max(0.0);
        let max_fps = v["maxFps"].as_f64().filter(|f| *f > 0.0).unwrap_or(30.0);
        Some(Stream {
            every_ticks,
            gap: Duration::from_secs_f64(1.0 / max_fps),
            on_ticks: v["update"].as_str() == Some("ticks"),
            sequence: 0,
            last_progress: 0.0,
            last_ticks: None,
            last_iteration: 0,
            next_due: Instant::now(),
        })
    }

    /// A stream set again during a run keeps its sequence numbers.
    fn continuing(mut self, previous: &Stream) -> Stream {
        self.sequence = previous.sequence;
        self.last_progress = previous.last_progress;
        self.last_ticks = previous.last_ticks;
        self.last_iteration = previous.last_iteration;
        self
    }
}

/// An active `workspace.run`.
struct Run {
    id: u64,
    source: String,
    repeat: Option<u64>,
    view: Option<Stream>,
    agents: Option<Stream>,
    observe: Option<(Vec<String>, f64)>,
    speed: Option<f64>,
    delay: Duration,
    stop_when: Option<String>,
    stop_requested: bool,
    /// A `workspace.dispose` that came during the run, answered when it ends.
    dispose: Option<u64>,
}

struct Workspace {
    id: u64,
    out: Outbox,
    language: Arc<Language>,
    file: ModelFile,
    model: Model,
    indexes: Arc<Indexes>,
    renderer: Arc<Renderer>,
    /// The workspace's requests, which a display inside an iteration also looks at.
    inbox: Arc<Inbox>,
    /// The streams and pace of the run's iteration under way, for its displays.
    shown: Arc<Mutex<Option<Shown>>>,
    /// What the client has of each plot, once it asked for them (`workspace.plots`).
    plot_sync: PlotSync,
    /// The drawing layer: what turtles' pens and stamps drew. `export-view` reads it too.
    drawing: Arc<Mutex<Option<tiny_skia::Pixmap>>>,
    /// The run recorder (`workspace.recordStart`): `None` while nothing records.
    recorder: crate::recorder::Shared,
    /// Whether `recorder` holds one, for the hooks to look at before they lock it.
    recording: Arc<AtomicBool>,
    halt: Arc<AtomicBool>,
    /// Whether the client answers the `user-*` primitives' questions (`workspace.userDialogs`).
    dialogs: bool,
    /// Whether the `sound` extension plays through the system's audio output
    /// (`workspace.sound`).
    sound: bool,
    /// Whether the `vid` extension opens the system's movies and cameras (`workspace.video`).
    video: bool,
    /// Parallel mode and GPU diffusion for the model's runs (`workspace.engineOptions`).
    parallel: Option<logos_engine_native::Parallel>,
    gpu: bool,
    /// Machine code for the model's procedures as the client asked
    /// (`workspace.engineOptions`); `None` until it says, which leaves the engine's default.
    jit: Option<bool>,
    /// The Pythons the `py` extension uses (`workspace.engineOptions`).
    python: logos_engine_native::PythonSetting,
    replies: Arc<Replies>,
    flow: Arc<FlowPause>,
    /// Sequence numbers of snapshot frames (run 0): view, agents.
    snapshots: (u64, u64),
    runs: u64,
}

impl Workspace {
    /// Opens the model and answers `open`; None when it can't be opened (the answer is an
    /// error then).
    fn open(
        id: u64,
        open: &Job,
        out: Outbox,
        halt: Arc<AtomicBool>,
        replies: Arc<Replies>,
        flow: Arc<FlowPause>,
        inbox: Arc<Inbox>,
    ) -> Option<Workspace> {
        let read = match open.method.as_str() {
            "workspace.openString" => match open.params["contents"].as_str() {
                Some(text) => ModelFile::read(None, text.to_owned()),
                None => Err("openString needs contents".into()),
            },
            _ => match open.params["path"].as_str() {
                Some(path) => std::fs::read_to_string(path)
                    .map_err(|e| e.to_string())
                    .and_then(|text| ModelFile::read(Some(std::path::Path::new(path)), text)),
                None => Err("open needs a path".into()),
            },
        };
        let file = match read {
            Ok(f) => f,
            Err(cause) => {
                let path = open.params["path"].as_str().unwrap_or("");
                out.error(
                    Some(open.id),
                    code::MODEL_OPEN_FAILED,
                    &format!("the model can't be opened: {cause}"),
                    Some(json!({ "path": path, "cause": cause })),
                );
                return None;
            }
        };
        let language = language_for(&file);
        let seed = logos_experiment::native::time_seed();
        let (model, errors) = build(&language, &file, seed);
        let compiled = errors.is_empty();
        let indexes = Arc::new(Indexes::new(&file));
        let renderer = Arc::new(Renderer::new(&file));
        let unsupported: std::collections::BTreeSet<String> = model
            .unsupported()
            .iter()
            .map(|u| u.name.to_ascii_lowercase())
            .collect();
        let mut ws = Workspace {
            id,
            out,
            language,
            file,
            model,
            indexes,
            renderer,
            inbox,
            shown: Arc::default(),
            drawing: Arc::default(),
            recorder: Arc::default(),
            recording: Arc::default(),
            plot_sync: PlotSync::default(),
            halt,
            dialogs: false,
            sound: false,
            video: false,
            parallel: None,
            gpu: false,
            jit: None,
            python: Default::default(),
            replies,
            flow,
            snapshots: (0, 0),
            runs: 0,
        };
        ws.attach();
        ws.out.result(
            open.id,
            json!({
                "workspace": id,
                "modelVersion": ws.file.version,
                "compiled": compiled,
                "errors": errors,
                "unsupported": unsupported,
            }),
        );
        // A native block that can't be used runs its plain half: say so, as the window would
        // print a message.
        ws.note_native_blocks();
        ws.note_libraries();
        // NetLogo runs `startup` when it opens a model; an error there is printed, as the
        // window would show it.
        if compiled
            && ws.model.program().procedure("startup").is_some()
            && let Err(e) = ws.model.run("startup")
        {
            ws.out.notify(
                "workspace.output",
                json!({ "workspace": id, "text": format!("{e}\n"), "outputArea": false }),
            );
        }
        Some(ws)
    }

    /// Connects the model to the workspace: its folder for file names and its own name, its
    /// printed text as notifications, the halt flag, the drawing layer, `export-view` and the
    /// drawing in a world file.
    fn attach(&mut self) {
        let id = self.id;
        if let Some(folder) = self.file.path.as_deref().and_then(std::path::Path::parent) {
            self.model.set_directory(folder);
        }
        let name = self
            .file
            .path
            .as_deref()
            .and_then(std::path::Path::file_name);
        self.model
            .set_file_name(name.map(|n| n.to_string_lossy().into_owned()));
        // HubNet's activity is named for the model's file, as NetLogo names it ("Untitled"
        // for a model not saved to one).
        let activity = self
            .file
            .path
            .as_deref()
            .and_then(std::path::Path::file_stem)
            .map_or_else(
                || "Untitled".to_string(),
                |s| s.to_string_lossy().into_owned(),
            );
        self.model.set_hubnet_interface(
            logos_hubnet::Interface::of(&self.file.nlogox, &activity),
            self.file.view.font_size as i32,
        );
        // The client is told when HubNet's server starts or stops and when a client logs in
        // or leaves, so that it can show them without asking.
        let out = self.out.clone();
        self.model
            .set_hubnet_watch(Arc::new(move |port: Option<u16>, clients: &[String]| {
                out.notify(
                    "workspace.hubnetChanged",
                    json!({
                        "workspace": id, "port": port,
                        "server": port.map(|_| logos_hubnet::server_name()),
                        "clients": clients,
                    }),
                );
            }));
        let out = self.out.clone();
        let flow = self.flow.clone();
        self.model
            .set_output_sink(Some(Box::new(move |text: &str, output_area: bool| {
                out.notify(
                    "workspace.output",
                    json!({ "workspace": id, "text": text, "outputArea": output_area }),
                );
                // Watch the flow: the model waits here after a marker line, once the client
                // has it.
                flow.after(text);
            })));
        self.model.set_halt(Some(self.halt.clone()));
        self.model.set_display_hook(Some(self.display_hook()));
        self.model.world_mut().record_drawing(true);
        let renderer = self.renderer.clone();
        let drawing = self.drawing.clone();
        self.model
            .set_view_exporter(Some(Box::new(move |world, perspective, path| {
                // What was drawn since the last frame is in the picture, and stays for the next.
                let mut layer = drawing.lock().unwrap().clone();
                renderer.draw_into(&mut layer, world, world.pending_drawing().to_vec());
                let (width, height, rgba) = renderer.render(world, layer.as_ref(), perspective);
                crate::render::write_png(path, width, height, &rgba)
            })));
        let renderer = self.renderer.clone();
        let drawing = self.drawing.clone();
        self.model.set_drawing_exporter(Some(Box::new(move |world| {
            let mut layer = drawing.lock().unwrap().clone();
            renderer.draw_into(&mut layer, world, world.pending_drawing().to_vec());
            let layer = layer?;
            let rgba: Vec<u8> = layer
                .pixels()
                .iter()
                .flat_map(|&p| crate::render::demultiplied(p))
                .collect();
            // Nothing drawn, or all of it cleared: no drawing, as in NetLogo's world files.
            rgba.chunks(4)
                .any(|p| p[3] != 0)
                .then(|| (layer.width(), layer.height(), rgba))
        })));
        let dialog = self.dialogs.then(|| self.user_dialog());
        self.model.set_user_dialog(dialog);
        let player = if self.sound {
            crate::sound::player()
        } else {
            None
        };
        self.model.set_sound_player(player);
        let host = if self.video {
            crate::video::host()
        } else {
            None
        };
        self.model.set_video_host(host);
        let _ = self.model.set_parallel(self.parallel);
        #[cfg(feature = "gpu")]
        self.model
            .set_gpu(if self.gpu { shared_gpu().ok() } else { None });
        self.model.set_python(self.python.clone());
        if let Some(on) = self.jit {
            let _ = self.model.set_jit(on);
        }
    }

    /// `workspace.engineOptions`: parallel mode ("off", "exact" or "fast") and GPU diffusion
    /// for the model's runs, as experiments have them, with lines that say what
    /// each does; and the Pythons the `py` extension uses.
    fn engine_options(&mut self, p: &Json) -> Result<Json, String> {
        use logos_engine_native::{Parallel, ParallelMode};
        let mut notes = Vec::new();
        let named = |key: &str| {
            p["python"][key]
                .as_str()
                .map(str::trim)
                .filter(|s| !s.is_empty())
                .map(str::to_owned)
        };
        self.python = logos_engine_native::PythonSetting {
            project: named("project"),
            held: named("held"),
            settings: named("settings"),
            ..Default::default()
        };
        self.model.set_python(self.python.clone());
        self.parallel = match p["parallel"].as_str().unwrap_or("off") {
            "off" => None,
            mode => {
                let mode = ParallelMode::parse(mode)
                    .ok_or_else(|| format!("no parallel mode {mode}: off, exact or fast"))?;
                let threads = std::thread::available_parallelism().map_or(1, |n| n.get());
                notes.push(format!(
                    "Parallel mode ({}): {} Asks use up to {threads} thread{}.",
                    mode.as_str(),
                    match mode {
                        ParallelMode::Exact => {
                            "asks whose agents draw no random numbers run on several threads, \
                             and the results are NetLogo's."
                        }
                        ParallelMode::Fast => {
                            "asks whose agents are independent run on several threads, each \
                             agent drawing from a generator of its own: the results differ from \
                             NetLogo's wherever agents draw random numbers."
                        }
                    },
                    if threads == 1 { "" } else { "s" }
                ));
                Some(Parallel {
                    mode,
                    ..Parallel::threads(threads)
                })
            }
        };
        self.gpu = p["gpu"].as_bool().unwrap_or(false);
        if self.gpu {
            #[cfg(feature = "gpu")]
            match shared_gpu() {
                Ok(gpu) => notes.push(format!(
                    "GPU diffusion on {}: diffuse and diffuse4 in worlds of {} patches or more; \
                     the results are the same as on the processor.",
                    gpu.adapter().name,
                    gpu.options().min_patches
                )),
                Err(e) => notes.push(format!(
                    "GPU diffusion is off: {e}. Diffusion runs on the processor."
                )),
            }
            #[cfg(not(feature = "gpu"))]
            notes.push(
                "GPU diffusion is off: this build of Logos has no GPU support. Diffusion runs \
                 on the processor."
                    .to_owned(),
            );
        }
        self.model
            .set_parallel(self.parallel)
            .map_err(|e| e.to_string())?;
        #[cfg(feature = "gpu")]
        self.model
            .set_gpu(if self.gpu { shared_gpu().ok() } else { None });
        // Machine code: on or off as asked here, or left to the engine's default. A note
        // says so when that isn't what a model gets anyway.
        let by_default = logos_engine_native::Model::jit_default();
        match p["jit"].as_bool() {
            Some(true) => match self.model.set_jit(true) {
                Ok(()) if by_default => {}
                Ok(()) => notes.push(
                    "Machine code: procedures that run often are compiled to machine code as \
                     they run; the results are the same."
                        .to_owned(),
                ),
                Err(why) => notes.push(format!("Machine code is off: {why}.")),
            },
            Some(false) => {
                let _ = self.model.set_jit(false);
                if by_default {
                    notes.push(
                        "Machine code is off for this model, as its project or Settings asks: \
                         its procedures aren't compiled as they run. The results are the same."
                            .to_owned(),
                    );
                }
            }
            None => {}
        }
        self.jit = p["jit"]
            .as_bool()
            .map(|on| on && self.model.jit_report().is_some());
        Ok(json!({ "notes": notes }))
    }

    /// What parallel mode did in the model's runs so far, for the client to show.
    fn engine_report(&self) -> Json {
        let parallel = self.model.parallel_stats().map(|s| {
            json!({
                "independentAsks": s.independent_asks,
                "threadedAsks": s.threaded_asks,
                "threadedAgents": s.threaded_agents,
                "dependentAsks": s.dependent_asks,
            })
        });
        // What machine code was made, and how much of the code it came from still runs as
        // closures.
        let jit = self.model.jit_report().map(|r| {
            json!({
                "functions": r.functions,
                "bytes": r.bytes,
                "microseconds": r.micros,
                "nativeParts": r.native_parts,
                "closureCalls": r.closure_calls,
                "leftAsClosures": r.left_as_closures,
            })
        });
        json!({ "parallel": parallel, "jit": jit })
    }

    /// Asks the client the `user-*` primitives' questions: a `workspace.userRequest`
    /// notification, then a wait for the `workspace.userReply` with its number, or for the
    /// workspace to be halted.
    fn user_dialog(&self) -> UserDialog {
        let out = self.out.clone();
        let ws = self.id;
        let replies = self.replies.clone();
        let halt = self.halt.clone();
        let next = AtomicU64::new(0);
        Box::new(move |request: UserRequest| {
            let n = next.fetch_add(1, Ordering::Relaxed) + 1;
            let (kind, prompt, choices) = match &request {
                UserRequest::Message(t) => ("message", t.as_str(), None),
                UserRequest::Input(t) => ("input", t.as_str(), None),
                UserRequest::YesOrNo(t) => ("yesOrNo", t.as_str(), None),
                UserRequest::OneOf(t, c) => ("oneOf", t.as_str(), Some(c)),
                UserRequest::LlmServer(_, t) => ("llmServer", t.as_str(), None),
                UserRequest::File => ("file", "", None),
                UserRequest::NewFile => ("newFile", "", None),
                UserRequest::Directory => ("directory", "", None),
            };
            out.notify(
                "workspace.userRequest",
                json!({
                    "workspace": ws, "request": n, "kind": kind, "prompt": prompt,
                    "choices": choices,
                }),
            );
            let (lock, ready) = &*replies;
            let mut got = lock.lock().unwrap();
            loop {
                if let Some(i) = got.iter().position(|(r, _)| *r == n) {
                    let (_, reply) = got.remove(i);
                    return user_answer(&request, &reply);
                }
                if halt.load(Ordering::Relaxed) {
                    return UserAnswer::Halt;
                }
                got = ready
                    .wait_timeout(got, Duration::from_millis(100))
                    .unwrap()
                    .0;
            }
        })
    }

    /// What the model's code does at `display` during a run's iteration (PROTOCOL.md,
    /// `workspace.run`, "display"): NetLogo's window redraws its view there, paced as a tick
    /// is. So the run sends a frame of each stream that is due, answers the observations that
    /// wait, and waits out its pace before the code goes on. Outside a run, and in a run
    /// without streams, it does nothing.
    fn display_hook(&self) -> logos_engine_native::eval::Display {
        let shown = self.shown.clone();
        let inbox = self.inbox.clone();
        let out = self.out.clone();
        let renderer = self.renderer.clone();
        let drawing = self.drawing.clone();
        let indexes = self.indexes.clone();
        let halt = self.halt.clone();
        let recorder = self.recorder.clone();
        let recording = self.recording.clone();
        let id = self.id as u32;
        Box::new(move |at: &mut dyn AtDisplay| {
            // The recorder first, before any stream's pace: every `display` is a frame.
            if recording.load(Ordering::Relaxed)
                && let Some(r) = crate::recorder::lock_recorder(&recorder, &recording).as_mut()
            {
                if r.wants_overlay() {
                    let bounds = crate::recorder::ViewRecorder::bounds_of(at.world());
                    r.sample_overlay(bounds, &mut |rep| at.report(rep).map_err(|e| e.to_string()));
                }
                let perspective = at.perspective();
                r.at_display(at.world(), perspective);
            }
            let mut lent = shown.lock().unwrap();
            let Some(s) = lent.as_mut() else {
                return;
            };
            let answer = |at: &mut dyn AtDisplay| {
                while let Some(job) = inbox.next_observation() {
                    out.result(job.id, observe_at_display(at, &job.params));
                }
            };
            let now = Instant::now();
            s.displayed = true;
            // A frame shows the world part way, whatever the tick counter, so `everyTicks`
            // and `update` don't hold it back; the stream's `maxFps` does.
            if let Some(v) = s.view.as_mut()
                && now >= v.next_due
            {
                let events = at.world().take_drawing();
                let mut drawing = drawing.lock().unwrap();
                renderer.draw_into(&mut drawing, at.world(), events);
                let perspective = at.perspective();
                let world = at.world();
                let (width, height, rgba) = renderer.render(world, drawing.as_ref(), perspective);
                drop(drawing);
                let frame = ViewFrame {
                    workspace: id,
                    run: s.run,
                    sequence: v.sequence,
                    ticks: world.ticks(),
                    width,
                    height,
                    rgba,
                };
                out.frame(DataFrame::View(frame).encode());
                v.sequence += 1;
                v.next_due = now + v.gap;
            }
            if let Some(a) = s.agents.as_mut()
                && now >= a.next_due
            {
                let frame = frames::agents(at.world(), &indexes, id, s.run, a.sequence);
                out.frame(DataFrame::Agents(Box::new(frame)).encode());
                a.sequence += 1;
                a.next_due = now + a.gap;
            }
            // The picture stays for the run's pace before the code goes on, as NetLogo's
            // window holds each redraw; the observations that come meanwhile are answered.
            if let Some(speed) = s.speed {
                let until = now + pace::iteration_gap(speed, s.frame_rate) + pace::slowdown(speed);
                loop {
                    answer(at);
                    let left = until.saturating_duration_since(Instant::now());
                    if left.is_zero() || inbox.stop_waits() || halt.load(Ordering::Relaxed) {
                        break;
                    }
                    std::thread::sleep(left.min(Duration::from_millis(10)));
                }
            }
            answer(at);
            s.from = Instant::now();
        })
    }

    /// Lends the run's streams and pace to the displays of the iteration that starts now.
    fn lend_streams(&self, run: &mut Run, start: Instant) {
        if run.view.is_none() && run.agents.is_none() {
            return;
        }
        *self.shown.lock().unwrap() = Some(Shown {
            run: run.id as u32,
            view: run.view.take(),
            agents: run.agents.take(),
            speed: run.speed,
            frame_rate: self.file.view.frame_rate,
            from: start,
            displayed: false,
        });
    }

    /// Takes the streams back after the iteration; when it displayed, the time of its last
    /// display, which the pace after the iteration counts from.
    fn take_streams(&self, run: &mut Run) -> Option<Instant> {
        let s = self.shown.lock().unwrap().take()?;
        run.view = s.view;
        run.agents = s.agents;
        s.displayed.then_some(s.from)
    }

    /// Answers one request when no run is active. False when the workspace is done.
    fn handle(&mut self, job: Job, jobs: &Inbox) -> bool {
        match job.method.as_str() {
            "workspace.run" => {
                if let Some(run) = self.start_run(&job) {
                    let more = self.run(run, jobs);
                    // A stop held off the flow's pauses until the run ended (server.rs).
                    self.flow.release();
                    return more;
                }
            }
            "workspace.dispose" => {
                self.out.result(job.id, json!({}));
                return false;
            }
            "workspace.stop" => {
                // What was running when the stop came has finished.
                self.flow.release();
                self.out.result(job.id, json!({}));
            }
            "workspace.runSettings" => self.out.result(job.id, json!({ "applied": false })),
            _ => self.between(job),
        }
        true
    }

    /// Answers a request that may come between two iterations of a run, or at any time.
    fn between(&mut self, job: Job) {
        let p = &job.params;
        match job.method.as_str() {
            "workspace.engineOptions" => match self.engine_options(p) {
                Ok(result) => self.out.result(job.id, result),
                Err(e) => self.out.error(Some(job.id), code::INVALID_PARAMS, &e, None),
            },
            "workspace.engineReport" => {
                let report = self.engine_report();
                self.out.result(job.id, report);
            }
            "workspace.hubnet" => {
                let port = self.model.hubnet_port();
                let server = port.map(|_| logos_hubnet::server_name());
                let clients = self.model.hubnet_clients();
                self.out.result(
                    job.id,
                    json!({ "port": port, "server": server, "clients": clients }),
                );
            }
            "workspace.hubnetKick" => match p["client"].as_str() {
                Some(client) => {
                    let kicked = self.model.hubnet_kick(client);
                    self.out.result(job.id, json!({ "kicked": kicked }));
                }
                None => self.out.error(
                    Some(job.id),
                    code::INVALID_PARAMS,
                    "workspace.hubnetKick needs a client",
                    None,
                ),
            },
            "workspace.userDialogs" => {
                self.dialogs = p["on"].as_bool().unwrap_or(true);
                let dialog = self.dialogs.then(|| self.user_dialog());
                self.model.set_user_dialog(dialog);
                self.out.result(job.id, json!({}));
            }
            "workspace.sound" => {
                self.sound = p["on"].as_bool().unwrap_or(true);
                let player = if self.sound {
                    crate::sound::player()
                } else {
                    None
                };
                let audio = player.is_some();
                self.model.set_sound_player(player);
                self.out.result(job.id, json!({ "audio": audio }));
            }
            "workspace.video" => {
                self.video = p["on"].as_bool().unwrap_or(true);
                let host = if self.video {
                    crate::video::host()
                } else {
                    None
                };
                let media = host.is_some();
                self.model.set_video_host(host);
                self.out.result(job.id, json!({ "media": media }));
            }
            "workspace.command" => {
                let source = p["source"].as_str().unwrap_or("");
                let result = self.model.run(source);
                self.record_tick(None);
                if let Some(s) = p.get("snapshot").filter(|s| s.is_object()) {
                    let view = s["view"].as_bool().unwrap_or(false);
                    let agents = s["agents"].as_bool().unwrap_or(false);
                    self.snapshot(view, agents);
                    self.send_plot_changes(0);
                }
                match result {
                    Ok(_) => self.out.result(job.id, json!({})),
                    Err(e) => {
                        let (code, message, data) = code_error(&e, source, false);
                        self.out.error(Some(job.id), code, &message, Some(data));
                    }
                }
            }
            "workspace.recordStart" => self.record_start(job.id, p),
            "workspace.recordStop" => self.record_stop(job.id),
            "workspace.observe" => {
                let reporters: Vec<String> = p["reporters"]
                    .as_array()
                    .into_iter()
                    .flatten()
                    .filter_map(|r| r.as_str().map(str::to_owned))
                    .collect();
                let result = self.observe(&reporters);
                self.out.result(job.id, result);
            }
            "workspace.snapshot" => {
                let view = p["view"].as_bool().unwrap_or(true);
                let agents = p["agents"].as_bool().unwrap_or(false);
                self.snapshot(view, agents);
                self.send_plot_changes(0);
                self.out.result(job.id, json!({}));
            }
            "workspace.plots" => {
                let plots = self.plots();
                self.out.result(job.id, json!({ "plots": plots }));
            }
            "workspace.check" => {
                let source = p["source"].as_str().unwrap_or("");
                let globals = string_list(&p["interfaceGlobals"]);
                let errors = self.check(source, globals.as_deref());
                self.out.result(job.id, json!({ "errors": errors }));
            }
            "workspace.recompile" => {
                let source = p["source"].as_str().unwrap_or("").to_owned();
                let dry_run = p["dryRun"].as_bool().unwrap_or(false);
                let globals = string_list(&p["interfaceGlobals"]);
                match self.recompile(&source, dry_run, globals.as_deref()) {
                    Ok(result) => self.out.result(job.id, result),
                    Err(error) => {
                        self.out
                            .error(Some(job.id), code::COMPILER_ERROR, &error.0, Some(error.1))
                    }
                }
            }
            "workspace.program" => {
                let program = self.program();
                self.out.result(job.id, program);
            }
            "workspace.exportWorld" => match p["path"].as_str() {
                Some(path) => match std::fs::write(path, self.model.world_file()) {
                    Ok(()) => self.out.result(job.id, json!({})),
                    Err(e) => self.out.error(
                        Some(job.id),
                        code::INTERNAL,
                        &format!("export-world failed: {path} ({e})"),
                        None,
                    ),
                },
                None => self.out.error(
                    Some(job.id),
                    code::INVALID_PARAMS,
                    "workspace.exportWorld needs a path",
                    None,
                ),
            },
            other => self.out.error(
                Some(job.id),
                code::METHOD_NOT_FOUND,
                &format!("the native engine doesn't answer {other} yet"),
                None,
            ),
        }
    }

    fn observe(&mut self, reporters: &[String]) -> Json {
        let values: Vec<Json> = reporters
            .iter()
            .map(
                |r| match logos_experiment::native::observe(&mut self.model, r) {
                    Ok(v) => json!({ "ok": self.model.world().to_protocol(&v).to_json() }),
                    Err(e) => json!({ "error": error_data(code_error(&e, r, true)) }),
                },
            )
            .collect();
        json!({ "ticks": ticks_json(self.model.world().ticks()), "values": values })
    }

    fn snapshot(&mut self, view: bool, agents: bool) {
        if view {
            let seq = self.snapshots.0;
            self.snapshots.0 += 1;
            self.send_view(0, seq);
        }
        if agents {
            let seq = self.snapshots.1;
            self.snapshots.1 += 1;
            self.send_agents(0, seq);
        }
    }

    fn send_view(&mut self, run: u32, sequence: u64) {
        let events = self.model.world_mut().take_drawing();
        let mut drawing = self.drawing.lock().unwrap();
        self.renderer
            .draw_into(&mut drawing, self.model.world(), events);
        let world = self.model.world();
        let (width, height, rgba) =
            self.renderer
                .render(world, drawing.as_ref(), self.model.perspective());
        drop(drawing);
        let frame = ViewFrame {
            workspace: self.id as u32,
            run,
            sequence,
            ticks: world.ticks(),
            width,
            height,
            rgba,
        };
        self.out.frame(DataFrame::View(frame).encode());
        // HubNet's clients see the world each time the view is drawn, as NetLogo's window
        // sends it to them.
        self.model.hubnet_view_update();
    }

    fn send_agents(&self, run: u32, sequence: u64) {
        let frame = frames::agents(
            self.model.world(),
            &self.indexes,
            self.id as u32,
            run,
            sequence,
        );
        self.out.frame(DataFrame::Agents(Box::new(frame)).encode());
    }

    /// Every plot, with no points yet: the engine keeps no plot state here.
    /// Every plot with all its points; from now on the client gets the changes as
    /// `run.plots` (PROTOCOL.md, `workspace.plots`).
    fn plots(&mut self) -> Json {
        self.plot_sync.full(self.model.plots())
    }

    /// Sends the plots' changes since they were last sent, once the client has asked for the
    /// plots (`run` is 0 after a command or a snapshot).
    fn send_plot_changes(&mut self, run: u64) {
        let changes = self.plot_sync.changes(self.model.plots());
        if !changes.is_empty() {
            self.out.notify(
                "run.plots",
                json!({
                    "workspace": self.id,
                    "run": run,
                    "ticks": ticks_json(self.model.world().ticks()),
                    "plots": changes,
                }),
            );
        }
    }

    /// Prints a line for each native block (`logos_syntax::native`) that the engine could not use
    /// and so runs the plain half of: its hash didn't match (the block was edited after it was
    /// written), or it is unclosed or malformed. Nothing is printed for a model without blocks.
    fn note_native_blocks(&self) {
        let names: Vec<&str> = self.includes().into_iter().map(|(n, _)| n).collect();
        for b in self.model.native_blocks() {
            let Some(why) = b.block.why.as_deref().filter(|_| !b.block.native) else {
                continue;
            };
            let place = match b.source {
                0 => "the Code tab".to_owned(),
                n => names
                    .get(n - 1)
                    .map_or("an included file".to_owned(), |f| (*f).to_owned()),
            };
            self.out.notify(
                "workspace.output",
                json!({
                    "workspace": self.id,
                    "text": format!(
                        "The native {} block at line {} of {place} is not used and its plain version runs: {why}.
",
                        b.block.feature, b.block.line
                    ),
                    "outputArea": false,
                }),
            );
        }
    }

    /// Prints a line for each shared library (`logos_syntax::library`) among the included files
    /// that the engine recognized, or that has the procedures of one but was edited: what runs
    /// natively and what runs as written. Nothing is printed when no library is recognized.
    fn note_libraries(&self) {
        let names: Vec<&str> = self.includes().into_iter().map(|(n, _)| n).collect();
        for note in self.model.library_notes() {
            let place = match note.source {
                0 => "the Code tab".to_owned(),
                n => names
                    .get(n - 1)
                    .map_or("an included file".to_owned(), |f| (*f).to_owned()),
            };
            self.out.notify(
                "workspace.output",
                json!({
                    "workspace": self.id,
                    "text": format!("{}\n", note.message(&place)),
                    "outputArea": false,
                }),
            );
        }
    }

    /// The include files that were read, with the names the code gives them.
    fn includes(&self) -> Vec<(&str, &str)> {
        self.file
            .includes
            .iter()
            .filter_map(|(name, text)| text.as_deref().ok().map(|t| (name.as_str(), t)))
            .collect()
    }

    /// The interface to compile with: the file's, or, with `globals`, the widgets' globals now.
    /// Those the world has keep their place and their value, as NetLogo keeps them by name
    /// across a recompile, so the code is installed in the same layout and the world is kept;
    /// a global that is new comes after them at 0, for the client to set.
    fn interface(&self, globals: Option<&[String]>) -> Interface {
        let Some(names) = globals else {
            return self.file.interface.clone();
        };
        let world = self.model.world();
        let layout = world.layout();
        let wanted: Vec<String> = names.iter().map(|n| n.to_ascii_uppercase()).collect();
        let mut out: Vec<(String, Value)> = layout.globals[..layout.interface_globals]
            .iter()
            .enumerate()
            .filter(|(_, name)| wanted.contains(name))
            .map(|(i, name)| (name.clone(), world.global(i).clone()))
            .collect();
        for name in wanted {
            if !out.iter().any(|(n, _)| *n == name) {
                out.push((name, Value::Number(0.0)));
            }
        }
        Interface {
            globals: out,
            plots: self.file.interface.plots.clone(),
        }
    }

    /// The include files `code` names, read again now as NetLogo reads them on every compile,
    /// so a file added or changed since the model opened is the one compiled; the System
    /// Dynamics Modeler's procedures stay.
    fn current_includes(&self, code: &str) -> Vec<(String, Result<String, String>)> {
        let mut includes = model_file::read_includes(self.file.path.as_deref(), code);
        includes.extend(
            self.file
                .includes
                .iter()
                .filter(|(name, _)| name == model_file::SYSTEM_DYNAMICS)
                .cloned(),
        );
        includes
    }

    /// Compiles `code` as the model's code with its include files as they are now, without
    /// installing it.
    fn check(&self, code: &str, globals: Option<&[String]>) -> Vec<Json> {
        self.check_with(code, &self.current_includes(code), globals)
    }

    /// Compiles `code` with these include files, without installing it. An include file that
    /// can't be read is the first error.
    fn check_with(
        &self,
        code: &str,
        includes: &[(String, Result<String, String>)],
        globals: Option<&[String]>,
    ) -> Vec<Json> {
        if let Some(why) = includes.iter().find_map(|(_, t)| t.as_ref().err()) {
            return vec![json!({ "message": why, "span": span(0, 0, None) })];
        }
        let mut sources = vec![code];
        sources.extend(includes.iter().filter_map(|(_, t)| t.as_deref().ok()));
        let names: Vec<&str> = std::iter::once("")
            .chain(includes.iter().map(|(n, _)| n.as_str()))
            .collect();
        match Model::new(
            self.language.clone(),
            &sources,
            &self.interface(globals),
            *self.model.world().topology(),
            0,
        ) {
            Ok(_) => Vec::new(),
            Err(e) => compile_errors(
                &self.language,
                &sources,
                &names,
                globals_of(&self.interface(globals)),
                &e,
            ),
        }
    }

    /// Installs new code as NetLogo's Check button does. When the declarations are the same,
    /// the world is kept and the new procedures run on it. When they differ, this engine
    /// can't keep the world: the model is built again and the result says the world was
    /// cleared (`worldCleared`, which the protocol keeps for such an engine).
    fn recompile(
        &mut self,
        code: &str,
        dry_run: bool,
        globals: Option<&[String]>,
    ) -> Result<Json, (String, Json)> {
        let fresh = self.current_includes(code);
        let errors = self.check_with(code, &fresh, globals);
        if let Some(first) = errors.first() {
            let message = first["message"].as_str().unwrap_or("").to_owned();
            return Err((message, json!({ "span": first["span"] })));
        }
        let mut sources = vec![code];
        sources.extend(fresh.iter().filter_map(|(_, t)| t.as_deref().ok()));
        let interface = self.interface(globals);
        let new = logos_syntax::structure_of(sources.iter().copied());
        let old = logos_syntax::structure_of(self.model_sources().iter().map(String::as_str));
        let losses = losses(&old, &new, self.model.world());
        if dry_run {
            return Ok(json!({ "applied": false, "worldCleared": false, "losses": losses }));
        }
        let kept = self
            .model
            .replace_code(&sources, &interface)
            .map_err(|e| (e.to_string(), json!({ "span": span(0, 0, None) })))?;
        let mut cleared = false;
        if !kept {
            let seed = logos_experiment::native::time_seed();
            // The world keeps the size `resize-world` and `set-patch-size` gave it.
            let mut file = self.file.clone();
            file.code = code.to_owned();
            file.includes = fresh.clone();
            file.interface = interface;
            file.topology = *self.model.world().topology();
            file.view.patch_size = self.model.world().patch_size();
            let (mut model, _) = build(&self.language, &file, seed);
            // HubNet's server and its clients stay with the model's new code.
            model.take_hubnet(&mut self.model);
            self.model = model;
            *self.drawing.lock().unwrap() = None;
            self.attach();
            cleared = true;
        }
        self.file.code = code.to_owned();
        self.file.includes = fresh;
        self.note_native_blocks();
        self.note_libraries();
        Ok(json!({ "applied": true, "worldCleared": cleared, "losses": losses }))
    }

    /// The sources the model was last built or recompiled from.
    fn model_sources(&self) -> Vec<String> {
        std::iter::once(self.file.code.clone())
            .chain(self.includes().into_iter().map(|(_, t)| t.to_owned()))
            .collect()
    }

    fn program(&self) -> Json {
        let layout = self.model.world().layout();
        let interface = &layout.globals[..layout.interface_globals];
        let globals = &layout.globals[layout.interface_globals..];
        let mut breeds: Vec<_> = layout.breeds.iter().skip(2).collect();
        breeds.sort_by_key(|b| b.is_link);
        let breeds: Vec<Json> = breeds
            .iter()
            .map(|b| {
                json!({
                    "name": b.name, "singular": b.singular, "isLinkBreed": b.is_link,
                    "isDirected": b.directed, "owns": b.owns,
                })
            })
            .collect();
        let mut procedures = Vec::new();
        let files = std::iter::once((None, self.file.code.as_str()))
            .chain(self.includes().into_iter().map(|(n, t)| (Some(n), t)));
        for (file, text) in files {
            for (name, is_reporter, args) in logos_syntax::structure_of([text]).procedures {
                procedures.push(json!({
                    "name": name, "isReporter": is_reporter, "args": args, "file": file,
                }));
            }
        }
        json!({
            "globals": globals, "interfaceGlobals": interface,
            "turtlesOwn": layout.turtles_own, "patchesOwn": layout.patches_own,
            "linksOwn": layout.links_own, "breeds": breeds, "procedures": procedures,
        })
    }

    // ----------------------------------------------------------------------- runs

    /// Checks a `workspace.run` request and answers it; None when it was refused.
    fn start_run(&mut self, job: &Job) -> Option<Run> {
        let p = &job.params;
        let refuse = |out: &Outbox, code: i64, message: &str, data: Option<Json>| {
            out.error(Some(job.id), code, message, data);
            None
        };
        if let Some(kind) = p["agents"]["kind"].as_str()
            && kind != "observer"
        {
            return refuse(
                &self.out,
                code::INVALID_PARAMS,
                "only the observer can run a forever button's commands",
                None,
            );
        }
        let source = p["source"].as_str().unwrap_or("").to_owned();
        if let Err(e) = self.model.compile(&source, false) {
            let (code, message, data) = code_error(&e, &source, false);
            return refuse(&self.out, code, &message, Some(data));
        }
        let stop_when = p["stopWhen"].as_str().filter(|s| !s.trim().is_empty());
        if let Some(condition) = stop_when
            && let Err(e) = self.model.compile(condition, true)
        {
            let (code, message, data) = code_error(&e, condition, true);
            return refuse(&self.out, code, &message, Some(data));
        }
        self.runs += 1;
        let stream = &p["stream"];
        let observe = stream.get("observe").filter(|o| o.is_object()).map(|o| {
            (
                string_list(&o["reporters"]).unwrap_or_default(),
                o["everyTicks"].as_f64().unwrap_or(1.0),
            )
        });
        let run = Run {
            id: self.runs,
            source,
            repeat: p["repeat"].as_u64(),
            view: stream.get("view").and_then(Stream::from_json),
            agents: stream.get("agents").and_then(Stream::from_json),
            observe,
            speed: p["speed"].as_f64(),
            delay: Duration::from_millis(p["delayMillis"].as_f64().unwrap_or(0.0).max(0.0) as u64),
            stop_when: stop_when.map(str::to_owned),
            stop_requested: false,
            dispose: None,
        };
        self.out.result(job.id, json!({ "run": run.id }));
        Some(run)
    }

    /// `workspace.recordStart`: records the view into a file from now on. Params: `path`
    /// (`.gif`, or `.mp4`), and optionally `everyTicks` (a frame at the end of a tick or
    /// command once that many ticks have passed, as well as at each `display`; absent: only
    /// at `display` and the end of a run), `maxFrames`, `scale` (up to 1), `fps` (default 10),
    /// `maxBytes`. A recording under way is ended first.
    fn record_start(&mut self, id: u64, p: &Json) {
        let parsed = self.record_spec(p).and_then(|spec| {
            crate::recorder::ViewRecorder::new(spec, self.renderer.clone(), self.drawing.clone())
                .map(|r| r.with_overlay(&self.file.code))
        });
        match parsed {
            Ok(r) => {
                let ended =
                    crate::recorder::lock_recorder(&self.recorder, &self.recording).replace(r);
                self.recording.store(true, Ordering::Relaxed);
                let previous = ended.map(|r| summary_json(r.finish()));
                self.out
                    .result(id, json!({ "recording": true, "ended": previous }));
            }
            Err(message) => self
                .out
                .error(Some(id), code::INVALID_PARAMS, &message, None),
        }
    }

    /// The recording `workspace.recordStart`'s params ask for; an error for one of the wrong
    /// type.
    fn record_spec(&self, p: &Json) -> Result<crate::recorder::RecordSpec, String> {
        let path = match &p["path"] {
            Json::String(s) if !s.is_empty() => s,
            _ => return Err("recordStart needs a path, a string".into()),
        };
        let mut spec = crate::recorder::RecordSpec::new(self.file_path_for(path));
        let number = |key: &str| -> Result<Option<f64>, String> {
            match &p[key] {
                Json::Null => Ok(None),
                Json::Number(n) => Ok(n.as_f64()),
                _ => Err(format!("{key} must be a number")),
            }
        };
        let count = |key: &str| -> Result<Option<u64>, String> {
            match &p[key] {
                Json::Null => Ok(None),
                v => v
                    .as_u64()
                    .map(Some)
                    .ok_or_else(|| format!("{key} must be a whole number")),
            }
        };
        if let Some(n) = number("everyTicks")? {
            spec.every = crate::recorder::Every::Ticks(n);
        }
        if let Some(n) = count("maxFrames")? {
            spec.max_frames = usize::try_from(n).unwrap_or(usize::MAX);
        }
        if let Some(n) = number("scale")? {
            spec.scale = n;
        }
        if let Some(n) = number("fps")? {
            spec.fps = n;
        }
        spec.max_bytes = count("maxBytes")?;
        Ok(spec)
    }

    /// `workspace.recordStop`: ends the recording and says what it came to.
    fn record_stop(&mut self, id: u64) {
        self.recording.store(false, Ordering::Relaxed);
        let ended = crate::recorder::lock_recorder(&self.recorder, &self.recording).take();
        match ended {
            Some(r) => self.out.result(id, summary_json(r.finish())),
            None => self.out.error(
                Some(id),
                code::INVALID_PARAMS,
                "nothing is being recorded",
                None,
            ),
        }
    }

    /// Where the file goes: a relative path is the model's folder's, as `export-view`'s.
    fn file_path_for(&self, path: &str) -> std::path::PathBuf {
        let p = std::path::Path::new(path);
        match (&self.file.path, p.is_relative()) {
            (Some(model), true) => model.parent().map_or_else(|| p.to_owned(), |d| d.join(p)),
            _ => p.to_owned(),
        }
    }

    /// The end of a tick or command: a frame for a recording every so many ticks.
    fn record_tick(&mut self, progress: Option<f64>) {
        if !self.recording.load(Ordering::Relaxed) {
            return;
        }
        let mut guard = crate::recorder::lock_recorder(&self.recorder, &self.recording);
        let Some(r) = guard.as_mut() else {
            return;
        };
        let progress = progress.or_else(|| self.model.world().ticks());
        if r.tick_due(progress) {
            sample_overlay_for(&mut self.model, r);
        }
        r.at_tick(self.model.world(), self.model.perspective(), progress);
    }

    /// An iteration ended part way (an error, a halt): the end of the run takes its state.
    fn record_changed(&mut self) {
        if !self.recording.load(Ordering::Relaxed) {
            return;
        }
        if let Some(r) = crate::recorder::lock_recorder(&self.recorder, &self.recording).as_mut() {
            r.mark_changed();
        }
    }

    /// The end of a run: the recording takes its final state.
    fn record_end(&mut self) {
        if !self.recording.load(Ordering::Relaxed) {
            return;
        }
        let mut guard = crate::recorder::lock_recorder(&self.recorder, &self.recording);
        if let Some(r) = guard.as_mut() {
            if r.end_due() {
                sample_overlay_for(&mut self.model, r);
            }
            r.at_end(self.model.world(), self.model.perspective());
        }
    }

    /// The run's progress: ticks once they have started, else iterations.
    fn progress(&self, iterations: u64) -> f64 {
        self.model.world().ticks().unwrap_or(iterations as f64)
    }

    fn frame_due(&self, stream: &mut Stream, iterations: u64, progress: f64) -> bool {
        let now = Instant::now();
        if progress - stream.last_progress < stream.every_ticks || now < stream.next_due {
            return false;
        }
        if stream.on_ticks {
            let t = self.model.world().ticks();
            if t.is_none() || t == stream.last_ticks {
                return false;
            }
        }
        stream.last_progress = progress;
        stream.last_iteration = iterations;
        stream.last_ticks = self.model.world().ticks();
        stream.next_due += stream.gap;
        if stream.next_due < now {
            stream.next_due = now + stream.gap;
        }
        true
    }

    fn send_stream_view(&mut self, run: u32, stream: &mut Stream) {
        self.send_view(run, stream.sequence);
        stream.sequence += 1;
    }

    fn send_stream_agents(&self, run: u32, stream: &mut Stream) {
        self.send_agents(run, stream.sequence);
        stream.sequence += 1;
    }

    /// Runs until the run ends, then sends `run.finished`. False when a `workspace.dispose`
    /// came during it.
    fn run(&mut self, mut run: Run, jobs: &Inbox) -> bool {
        let started = Instant::now();
        let mut iterations: u64 = 0;
        let mut error: Option<Json> = None;
        let mut last_observed = 0.0;
        let id = run.id as u32;
        if let Some(mut s) = run.view.take() {
            self.send_stream_view(id, &mut s);
            s.next_due = Instant::now() + s.gap;
            run.view = Some(s);
        }
        if let Some(mut s) = run.agents.take() {
            self.send_stream_agents(id, &mut s);
            s.next_due = Instant::now() + s.gap;
            run.agents = Some(s);
        }
        // Plot changes go at most at the view's frame rate, or the model's (see `protocol/PROTOCOL.md`).
        let plot_gap = run.view.as_ref().map_or_else(
            || Duration::from_secs_f64(1.0 / self.file.view.frame_rate.max(1.0)),
            |v| v.gap,
        );
        let mut plots_due = Instant::now();
        // The run is one job, as NetLogo's GUI forever button is: its `every`s keep their
        // times across the iterations, and commands run in between have their own.
        let mut every = logos_engine_native::EveryTimes::default();
        let reason = loop {
            self.drain(&mut run, jobs, None);
            if run.stop_requested {
                break "halted";
            }
            if run.repeat.is_some_and(|r| iterations >= r) {
                break "completed";
            }
            let iteration_start = Instant::now();
            self.lend_streams(&mut run, iteration_start);
            let ran = self.model.run_in_job(&run.source, &mut every);
            let paced_from = self.take_streams(&mut run).unwrap_or(iteration_start);
            let stopped = match ran {
                Ok(stopped) => stopped,
                Err(ModelError::Runtime(EvalError::Halted)) => {
                    self.record_changed();
                    break "halted";
                }
                Err(e) => {
                    self.record_changed();
                    error = Some(error_data(code_error(&e, &run.source, false)));
                    break "error";
                }
            };
            iterations += 1;
            let progress = self.progress(iterations);
            self.record_tick(Some(progress));
            if let Some(mut s) = run.view.take() {
                if self.frame_due(&mut s, iterations, progress) {
                    self.send_stream_view(id, &mut s);
                }
                run.view = Some(s);
            }
            if let Some(mut s) = run.agents.take() {
                if self.frame_due(&mut s, iterations, progress) {
                    self.send_stream_agents(id, &mut s);
                }
                run.agents = Some(s);
            }
            if Instant::now() >= plots_due {
                self.send_plot_changes(run.id);
                plots_due = Instant::now() + plot_gap;
            }
            if let Some((reporters, every)) = &run.observe
                && progress - last_observed >= *every
            {
                let mut note = self.observe(reporters);
                note["workspace"] = json!(self.id);
                note["run"] = json!(run.id);
                self.out.notify("run.observed", note);
                last_observed = progress;
            }
            if stopped {
                break "stopped";
            }
            if let Some(condition) = &run.stop_when {
                match logos_experiment::native::observe(&mut self.model, condition) {
                    Ok(Value::Boolean(true)) => break "condition",
                    Ok(Value::Boolean(false)) => {}
                    Ok(other) => {
                        let shown = self.model.world().to_protocol(&other).to_json();
                        let message =
                            format!("The stop condition reported {shown}, not true or false.");
                        error = Some(json!({ "code": code::RUNTIME_ERROR, "message": message }));
                        break "error";
                    }
                    Err(e) => {
                        error = Some(error_data(code_error(&e, condition, true)));
                        break "error";
                    }
                }
            }
            self.pause(&mut run, jobs, paced_from);
        };
        // The client sees the final state.
        if let Some(mut s) = run.view.take()
            && s.last_iteration != iterations
        {
            self.send_stream_view(id, &mut s);
        }
        if let Some(mut s) = run.agents.take()
            && s.last_iteration != iterations
        {
            self.send_stream_agents(id, &mut s);
        }
        self.record_end();
        self.send_plot_changes(run.id);
        self.out.notify(
            "run.finished",
            json!({
                "workspace": self.id,
                "run": run.id,
                "reason": reason,
                "iterations": iterations,
                "ticks": ticks_json(self.model.world().ticks()),
                "elapsedMillis": started.elapsed().as_secs_f64() * 1000.0,
                "error": error,
            }),
        );
        if let Some(dispose) = run.dispose {
            self.out.result(dispose, json!({}));
            return false;
        }
        true
    }

    /// The pause after an iteration that the speed slider and `delayMillis` ask for, during
    /// which requests are still answered.
    fn pause(&mut self, run: &mut Run, jobs: &Inbox, iteration_start: Instant) {
        let mut wait = run.delay;
        if let Some(speed) = run.speed {
            wait += pace::slowdown(speed);
            let gap = pace::iteration_gap(speed, self.file.view.frame_rate);
            wait += gap.saturating_sub(iteration_start.elapsed());
        }
        if !wait.is_zero() {
            self.drain(run, jobs, Some(Instant::now() + wait));
        }
    }

    /// Answers the requests that have come, between two iterations; with `until`, keeps
    /// answering them until then (or until the run is stopped).
    fn drain(&mut self, run: &mut Run, jobs: &Inbox, until: Option<Instant>) {
        loop {
            let job = match until {
                None => match jobs.try_recv() {
                    Ok(job) => job,
                    Err(_) => return,
                },
                Some(deadline) => {
                    let left = deadline.saturating_duration_since(Instant::now());
                    if left.is_zero() || run.stop_requested {
                        return;
                    }
                    match jobs.recv_timeout(left) {
                        Ok(job) => job,
                        Err(RecvTimeoutError::Timeout) => return,
                        Err(RecvTimeoutError::Disconnected) => {
                            run.stop_requested = true;
                            return;
                        }
                    }
                }
            };
            match job.method.as_str() {
                "workspace.stop" => {
                    run.stop_requested = true;
                    self.out.result(job.id, json!({}));
                }
                "workspace.dispose" => {
                    run.stop_requested = true;
                    run.dispose = Some(job.id);
                }
                "workspace.runSettings" => {
                    self.run_settings(run, &job.params);
                    self.out.result(job.id, json!({ "applied": true }));
                }
                "workspace.command"
                | "workspace.observe"
                | "workspace.snapshot"
                | "workspace.plots"
                | "workspace.recordStart"
                | "workspace.recordStop" => self.between(job),
                _ => self.out.error(
                    Some(job.id),
                    code::BUSY,
                    "the workspace is running",
                    Some(json!({ "run": run.id })),
                ),
            }
        }
    }

    fn run_settings(&mut self, run: &mut Run, p: &Json) {
        if let Some(speed) = p.get("speed") {
            run.speed = speed.as_f64();
        }
        if let Some(delay) = p["delayMillis"].as_f64() {
            run.delay = Duration::from_millis(delay.max(0.0) as u64);
        }
        if let Some(condition) = p.get("stopWhen") {
            run.stop_when = condition
                .as_str()
                .filter(|s| !s.trim().is_empty())
                .map(str::to_owned);
        }
        if let Some(stream) = p.get("stream") {
            if let Some(v) = stream.get("view") {
                let previous = run.view.take();
                run.view = Stream::from_json(v).map(|s| match &previous {
                    Some(p) => s.continuing(p),
                    None => s,
                });
            }
            if let Some(a) = stream.get("agents") {
                let previous = run.agents.take();
                run.agents = Stream::from_json(a).map(|s| match &previous {
                    Some(p) => s.continuing(p),
                    None => s,
                });
            }
        }
    }
}

/// Samples the recording's view overlays, when it draws any, for the frame about to be taken.
/// `observe` leaves the model's random numbers as they were.
fn sample_overlay_for(model: &mut Model, r: &mut crate::recorder::ViewRecorder) {
    if !r.wants_overlay() {
        return;
    }
    let bounds = crate::recorder::ViewRecorder::bounds_of(model.world());
    r.sample_overlay(bounds, &mut |rep| {
        logos_experiment::native::observe(model, rep).map_err(|e| e.to_string())
    });
}

/// A finished recording as the answer to `workspace.recordStop`.
fn summary_json(done: Result<crate::recorder::Summary, String>) -> Json {
    crate::recorder::summary_json(done)
}

/// A `workspace.observe` answered at a `display`, part way through an iteration.
fn observe_at_display(at: &mut dyn AtDisplay, params: &Json) -> Json {
    let reporters = string_list(&params["reporters"]).unwrap_or_default();
    let values: Vec<Json> = reporters
        .iter()
        .map(|r| match at.report(r) {
            Ok(v) => json!({ "ok": at.world().to_protocol(&v).to_json() }),
            Err(e) => json!({ "error": error_data(code_error(&e, r, true)) }),
        })
        .collect();
    json!({ "ticks": ticks_json(at.world().ticks()), "values": values })
}

fn string_list(v: &Json) -> Option<Vec<String>> {
    v.as_array().map(|items| {
        items
            .iter()
            .filter_map(|s| s.as_str().map(str::to_owned))
            .collect()
    })
}

fn globals_of(interface: &Interface) -> Vec<String> {
    interface
        .globals
        .iter()
        .map(|(n, _)| n.to_ascii_uppercase())
        .collect()
}

/// The primitive table the model is compiled with: the one `LOGOS_PRIMITIVES` names, or the
/// saved one near the model, else Logos's own.
fn language_for(file: &ModelFile) -> Arc<Language> {
    let start = file
        .path
        .as_deref()
        .and_then(std::path::Path::parent)
        .unwrap_or(std::path::Path::new("."));
    logos_experiment::native::find_primitive_table(start)
        .language()
        .unwrap_or_else(|_| logos_syntax::builtin::language())
}

/// The model built from its file, and the compile errors. A model whose code doesn't compile
/// is built without it, so its interface and world are there (NetLogo opens it too).
fn build(language: &Arc<Language>, file: &ModelFile, seed: u32) -> (Model, Vec<Json>) {
    let mut errors: Vec<Json> = file
        .includes
        .iter()
        .filter_map(|(_, text)| text.as_ref().err())
        .map(|e| json!({ "message": e, "span": span(0, 0, None) }))
        .collect();
    let sources = file.sources();
    let names: Vec<&str> = std::iter::once("")
        .chain(
            file.includes
                .iter()
                .filter(|(_, t)| t.is_ok())
                .map(|(n, _)| n.as_str()),
        )
        .collect();
    let topology = file.topology;
    match Model::new(language.clone(), &sources, &file.interface, topology, seed) {
        Ok(mut model) if errors.is_empty() => {
            model.world_mut().set_patch_size(file.view.patch_size);
            model.set_shapes(logos_experiment::native::turtle_shape_names(&file.nlogox));
            model.set_link_shapes(logos_experiment::native::link_shape_names(&file.nlogox));
            model.set_link_shapes(logos_experiment::native::link_shape_names(&file.nlogox));
            model.set_resources(file.nlogox.resources().unwrap_or_default());
            model.set_output_area(file.output_area);
            model.set_model_settings(model_settings(file));
            model.set_model_opener(Some(logos_experiment::native::child_model_opener(
                language.clone(),
            )));
            (model, errors)
        }
        Ok(_) => (empty_model(language, file, seed), errors),
        Err(e) => {
            errors.extend(compile_errors(
                language,
                &sources,
                &names,
                file.interface_globals(),
                &e,
            ));
            (empty_model(language, file, seed), errors)
        }
    }
}

/// A model with the interface and world but none of the code.
fn empty_model(language: &Arc<Language>, file: &ModelFile, seed: u32) -> Model {
    let mut model = Model::new(
        language.clone(),
        &[""],
        &file.interface,
        file.topology,
        seed,
    )
    .or_else(|_| {
        Model::new(
            language.clone(),
            &[""],
            &Interface::default(),
            file.topology,
            seed,
        )
    })
    .expect("an empty model always builds");
    model.world_mut().set_patch_size(file.view.patch_size);
    model.set_shapes(logos_experiment::native::turtle_shape_names(&file.nlogox));
    model.set_resources(file.nlogox.resources().unwrap_or_default());
    model.set_output_area(file.output_area);
    model.set_model_settings(model_settings(file));
    model.set_model_opener(Some(logos_experiment::native::child_model_opener(
        language.clone(),
    )));
    model
}

/// The first compile error of a program made of `sources`, with its position in the source it
/// is in (`names` gives each source's file name; the first is the code tab), as NetLogo gives
/// one error at a time.
fn compile_errors(
    language: &Arc<Language>,
    sources: &[&str],
    names: &[&str],
    interface_globals: Vec<String>,
    e: &ModelError,
) -> Vec<Json> {
    let error = |message: &str, start: u64, end: u64, file: Option<&str>| {
        vec![json!({ "message": message, "span": span(start, end, file) })]
    };
    let ModelError::Compile(CompileError::Syntax(_)) = e else {
        return error(&e.to_string(), 0, 0, None);
    };
    // Which source the parser stopped in: parse each the way the engine does.
    let structure = logos_syntax::structure_of(sources.iter().copied());
    let context = logos_syntax::Context {
        language,
        structure: &structure,
        interface_globals: &interface_globals,
    };
    for (i, source) in sources.iter().enumerate() {
        let full = logos_syntax::parse_with(source, &context);
        if let Some(first) = full.parse.errors.first() {
            let file = (i > 0).then(|| names.get(i).copied().unwrap_or(""));
            return error(
                &first.message,
                utf16(source, first.span.start),
                utf16(source, first.span.end),
                file,
            );
        }
    }
    // Then the declared names, as the engine checks them after parsing.
    if let Some((i, first)) = logos_syntax::declaration_error(language, sources) {
        let source = sources[i];
        let file = (i > 0).then(|| names.get(i).copied().unwrap_or(""));
        return error(
            &first.message,
            utf16(source, first.span.start),
            utf16(source, first.span.end),
            file,
        );
    }
    error(&e.to_string(), 0, 0, None)
}

/// What the world loses when the declarations change from `old` to `new`, as NetLogo's Check
/// reports it (PROTOCOL.md, `workspace.recompile`): names upper case.
fn losses(
    old: &logos_syntax::ast::Structure,
    new: &logos_syntax::ast::Structure,
    world: &logos_engine_native::World,
) -> Vec<Json> {
    let upper =
        |v: &[String]| -> Vec<String> { v.iter().map(|s| s.to_ascii_uppercase()).collect() };
    let gone = |a: &[String], b: &[String]| -> Vec<String> {
        let b = upper(b);
        upper(a).into_iter().filter(|n| !b.contains(n)).collect()
    };
    let mut out = Vec::new();
    for b in &old.breeds {
        let kept = new
            .breeds
            .iter()
            .any(|n| n.name.eq_ignore_ascii_case(&b.name) && n.is_link == b.is_link);
        if !kept {
            let agents = world
                .layout()
                .breeds
                .iter()
                .position(|l| l.name.eq_ignore_ascii_case(&b.name))
                .map_or(0, |i| {
                    let breed = logos_engine_native::BreedId(i as u16);
                    world.count(&if b.is_link {
                        logos_engine_native::AgentSet::LinkBreed(breed)
                    } else {
                        logos_engine_native::AgentSet::TurtleBreed(breed)
                    })
                });
            out.push(json!({
                "kind": if b.is_link { "linkBreed" } else { "breed" },
                "name": b.name.to_ascii_uppercase(),
                "agents": agents,
            }));
        }
    }
    for name in gone(&old.globals, &new.globals) {
        out.push(json!({ "kind": "global", "name": name }));
    }
    for (kind, a, b) in [
        ("turtleVariable", &old.turtles_own, &new.turtles_own),
        ("patchVariable", &old.patches_own, &new.patches_own),
        ("linkVariable", &old.links_own, &new.links_own),
    ] {
        for name in gone(a, b) {
            out.push(json!({ "kind": kind, "name": name }));
        }
    }
    for b in &old.breeds {
        if let Some(n) = new
            .breeds
            .iter()
            .find(|n| n.name.eq_ignore_ascii_case(&b.name))
        {
            for name in gone(&b.owns, &n.owns) {
                out.push(json!({
                    "kind": "breedVariable",
                    "breed": b.name.to_ascii_uppercase(),
                    "name": name,
                }));
            }
        }
    }
    out
}

/// The answer a `workspace.userReply` gives to a question: `halt`, or `answer` read as the
/// question's kind wants it (nothing for a message, text, true or false, a choice's place in
/// the list, a path or null).
fn user_answer(request: &UserRequest, reply: &Json) -> UserAnswer {
    if reply["halt"].as_bool() == Some(true) {
        return UserAnswer::Halt;
    }
    let answer = &reply["answer"];
    match request {
        UserRequest::Message(_) => UserAnswer::Ok,
        UserRequest::Input(_) => UserAnswer::Text(answer.as_str().unwrap_or_default().to_owned()),
        UserRequest::YesOrNo(_) | UserRequest::LlmServer(..) => {
            UserAnswer::YesOrNo(answer.as_bool().unwrap_or(false))
        }
        UserRequest::OneOf(..) => match answer.as_u64() {
            Some(i) => UserAnswer::Choice(i as usize),
            None => UserAnswer::Halt,
        },
        UserRequest::File | UserRequest::NewFile | UserRequest::Directory => {
            UserAnswer::Path(answer.as_str().map(str::to_owned))
        }
    }
}

/// The GPU every workspace's GPU diffusion shares, opened the first time one asks.
#[cfg(feature = "gpu")]
fn shared_gpu() -> Result<Arc<logos_engine_native::gpu::Gpu>, String> {
    use logos_engine_native::gpu::{Gpu, GpuOptions};
    static GPU: std::sync::OnceLock<Result<Arc<Gpu>, String>> = std::sync::OnceLock::new();
    GPU.get_or_init(|| Gpu::new(GpuOptions::default()).map_err(|e| e.to_string()))
        .clone()
}

/// The interface variables NetLogo lists under "MODEL SETTINGS" of an exported plot: the sliders',
/// switches' and choosers' in the order of the interface (a text value, as an input box's, is
/// left out).
fn model_settings(file: &ModelFile) -> Vec<String> {
    file.interface
        .globals
        .iter()
        .filter(|(_, v)| !matches!(v, logos_engine_native::Value::String(_)))
        .map(|(n, _)| n.clone())
        .collect()
}

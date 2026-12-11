//! One model in a web page, answering the page's calls as the app answers its window: the
//! session's rules (`logos-app`'s `session.rs`: what a button runs, what a widget's value sets,
//! how monitors read) over the workspace's way of running the engine (`logos-native-bridge`'s
//! `workspace.rs`: how the model is built and opened, a forever button's iterations, the
//! view's frames, the plots' changes). The engine is the same, so the same presses give the
//! same numbers as the app, bit for bit.
//!
//! The page drives the run: it calls [`Page::iterate`] for each iteration of a forever button
//! and asks for frames, monitors and plots when they are due, as the workspace sends them.
//! None of those reads changes the run.

use std::sync::{Arc, Mutex};

use logos_bridge_client::protocol::binary::ViewFrame;
use logos_engine_native::eval::Error as EvalError;
use logos_engine_native::{EveryTimes, Interface, Model, ModelError};
use logos_interface::{for_agents, set_command};
use logos_native_bridge::frames::{self, Indexes};
use logos_native_bridge::model_file::ModelFile;
use logos_native_bridge::plot_sync::PlotSync;
use logos_native_bridge::render::Renderer;
use logos_native_bridge::text::Font;
use logos_native_bridge::world_hash::Hashes;
use logos_nlogox::widgets::{AgentKind, WidgetData};
use logos_nlogox::{Widget, WidgetValue};
use logos_protocol::display;
use logos_syntax::Language;
use serde_json::{Value as Json, json};

/// The extensions a web page can't give a model: they need the outside world (files on disk,
/// the network, devices, other programs, sound or video).
pub const NOT_IN_A_PAGE: &[&str] = &[
    "arduino", "fetch", "gis", "gogo", "llm", "ls", "py", "sound", "sr", "vid",
];

type Shared<T> = Arc<Mutex<T>>;

/// A forever button's run, as one job (its `every`s keep their times across its iterations).
struct Run {
    source: String,
    every: EveryTimes,
    iterations: u64,
}

pub struct Page {
    file: ModelFile,
    model: Model,
    widgets: Vec<Widget>,
    renderer: Arc<Renderer>,
    indexes: Indexes,
    drawing: Shared<Option<tiny_skia::Pixmap>>,
    output: Shared<Vec<(String, bool)>>,
    plots: PlotSync,
    run: Option<Run>,
    view_sequence: u64,
    agents_sequence: u64,
    /// The model's compile errors, each as the app shows one.
    errors: Vec<String>,
}

/// When a frame was sent, in milliseconds since 1970 (the frames' header has it).
fn sent_ms() -> f64 {
    (logos_engine_native::platform::unix_nanos() / 1_000) as f64 / 1000.0
}

/// What a model's code ran into: a message, or that it was halted.
fn message(e: &ModelError) -> String {
    e.to_string()
}

fn halted(e: &ModelError) -> bool {
    matches!(e, ModelError::Runtime(EvalError::Halted))
}

impl Page {
    /// Opens a model from its text, with its include files and a font for the view's labels,
    /// as the workspace opens one (`Workspace::open`), then runs `startup` if it has one.
    pub fn open(
        text: String,
        includes: &[(String, String)],
        name: &str,
        font: Option<Font>,
        seed: u32,
        files: logos_platform_fs::table::Table,
    ) -> Result<Page, String> {
        // The files the page carries for this model, for the file reads (they replace the
        // last model's). With some, the model's own folder is the page's virtual one.
        let with_files = !files.is_empty();
        logos_platform_fs::install(files);
        let file = ModelFile::read_given(text, includes)?;
        let language = logos_syntax::builtin::language();
        let (mut model, errors) = build(&language, &file, seed);
        let widgets = file.nlogox.typed_widgets();
        let renderer = Arc::new(Renderer::with_font(&file, font));
        let indexes = Indexes::new(&file);
        let drawing: Shared<Option<tiny_skia::Pixmap>> = Arc::default();
        let output: Shared<Vec<(String, bool)>> = Arc::default();
        // As the workspace attaches a model (`Workspace::attach`): its name, its printed text,
        // the drawing kept as a layer of its own, which a world file holds.
        model.set_file_name(Some(name.to_owned()));
        if with_files {
            model.set_directory(logos_platform_fs::ROOT);
        }
        let sink = output.clone();
        model.set_output_sink(Some(Box::new(move |text: &str, area: bool| {
            sink.lock().unwrap().push((text.to_owned(), area));
        })));
        model.world_mut().record_drawing(true);
        let (r, d) = (renderer.clone(), drawing.clone());
        model.set_drawing_exporter(Some(Box::new(move |world| {
            let mut layer = d.lock().unwrap().clone();
            r.draw_into(&mut layer, world, world.pending_drawing().to_vec());
            let layer = layer?;
            let rgba: Vec<u8> = layer
                .pixels()
                .iter()
                .flat_map(|&p| logos_native_bridge::render::demultiplied(p))
                .collect();
            rgba.chunks(4)
                .any(|p| p[3] != 0)
                .then(|| (layer.width(), layer.height(), rgba))
        })));
        let mut page = Page {
            file,
            model,
            widgets,
            renderer,
            indexes,
            drawing,
            output,
            plots: PlotSync::default(),
            run: None,
            view_sequence: 0,
            agents_sequence: 0,
            errors,
        };
        // NetLogo runs `startup` when it opens a model; an error there is printed.
        if page.errors.is_empty()
            && page.model.program().procedure("startup").is_some()
            && let Err(e) = page.model.run("startup")
        {
            page.print(&format!("{}\n", message(&e)));
        }
        Ok(page)
    }

    fn print(&self, text: &str) {
        self.output.lock().unwrap().push((text.to_owned(), false));
    }

    /// What the page shows of the model (the app's `ModelView`), and what the page lacks for
    /// it: extensions and HubNet.
    pub fn view_json(&self, name: &str) -> Json {
        let nlogox = &self.file.nlogox;
        let code = nlogox.code().unwrap_or_default();
        let structure = logos_syntax::structure_of([code.as_str()]);
        let not_in_page: Vec<String> = structure
            .extensions
            .iter()
            .map(|e| e.to_ascii_lowercase())
            .filter(|e| NOT_IN_A_PAGE.contains(&e.as_str()))
            .collect();
        let hubnet = code.to_ascii_lowercase().contains("hubnet-");
        let unsupported: Vec<String> = self
            .model
            .unsupported()
            .iter()
            .map(|u| u.name.to_ascii_lowercase())
            .collect();
        json!({
            "id": 1,
            "path": name,
            "name": name,
            "version": self.file.version,
            "widgets": self.widgets,
            "code": code,
            "info": nlogox.info().unwrap_or_default(),
            "compiled": self.errors.is_empty(),
            "errors": self.errors.iter().map(|m| json!({ "message": m })).collect::<Vec<_>>(),
            "dirty": false,
            "engine": "native",
            "readOnly": true,
            "notInPage": not_in_page,
            "hubnet": hubnet,
            "unsupported": unsupported,
        })
    }

    // ------------------------------------------------------------------------ commands

    /// Runs commands now, as the app's Command Center and once-buttons do
    /// (`Sessions::command`); during a forever run they come between two iterations.
    pub fn command(&mut self, source: &str) -> Json {
        match self.model.run(source) {
            Ok(_) => json!({ "ok": true }),
            Err(e) => json!({ "ok": false, "halted": halted(&e), "error": message(&e) }),
        }
    }

    /// Presses button `index` (`Sessions::press_button`): a once-button runs its commands; a
    /// forever button starts its run (the page then calls [`Page::iterate`]), or stops it.
    pub fn press(&mut self, index: usize) -> Json {
        let Some(w) = self.widgets.get(index).cloned() else {
            return json!({ "ok": false, "error": format!("no widget {index}") });
        };
        let WidgetData::Button {
            source,
            forever,
            agent_kind,
            ..
        } = w.data
        else {
            return json!({ "ok": false, "error": format!("widget {index} is not a button") });
        };
        let kind = match agent_kind {
            AgentKind::Observer => "observer",
            AgentKind::Turtle => "turtles",
            AgentKind::Patch => "patches",
            AgentKind::Link => "links",
        };
        if !forever {
            return self.command(&for_agents(kind, &source));
        }
        if agent_kind != AgentKind::Observer {
            return json!({ "ok": false, "error": "Forever buttons for turtles, patches, and links: Coming soon." });
        }
        if self.run.is_some() {
            self.run = None;
            return json!({ "ok": true, "running": false });
        }
        self.start(source)
    }

    /// Starts a forever run of `source` (the run strip's Step runs one iteration of it).
    pub fn start(&mut self, source: String) -> Json {
        if let Err(e) = self.model.compile(&source, false) {
            return json!({ "ok": false, "error": message(&e) });
        }
        self.run = Some(Run {
            source,
            every: EveryTimes::default(),
            iterations: 0,
        });
        json!({ "ok": true, "running": true })
    }

    /// The first observer forever button's commands (`Sessions::step`).
    pub fn step_source(&self) -> Option<String> {
        self.widgets.iter().find_map(|w| match &w.data {
            WidgetData::Button {
                source,
                forever: true,
                agent_kind: AgentKind::Observer,
                ..
            } => Some(source.clone()),
            _ => None,
        })
    }

    /// One iteration of the forever run (`Workspace::run`'s loop): whether it goes on, and
    /// why it ended if not.
    pub fn iterate(&mut self) -> Json {
        let Some(run) = self.run.as_mut() else {
            return json!({ "running": false, "reason": "none" });
        };
        let ran = self.model.run_in_job(&run.source, &mut run.every);
        let iterations = match ran {
            Ok(_) => {
                run.iterations += 1;
                run.iterations
            }
            Err(_) => run.iterations,
        };
        let ticks = self.model.world().ticks();
        let (running, reason, error) = match ran {
            Ok(false) => (true, None, None),
            Ok(true) => (false, Some("stopped"), None),
            Err(e) if halted(&e) => (false, Some("halted"), None),
            Err(e) => (false, Some("error"), Some(message(&e))),
        };
        if !running {
            self.run = None;
        }
        json!({
            "running": running, "reason": reason, "error": error,
            "iterations": iterations, "ticks": ticks,
        })
    }

    /// Ends the forever run (the button pressed again, or Stop).
    pub fn stop(&mut self) -> Json {
        let was = self.run.take().is_some();
        json!({ "ok": true, "stopped": was })
    }

    pub fn running(&self) -> bool {
        self.run.is_some()
    }

    /// Sets a slider, switch, chooser or input box (`Sessions::set_value`).
    pub fn set(&mut self, index: usize, value: &WidgetValue) -> Json {
        let Some(w) = self.widgets.get(index) else {
            return json!({ "ok": false, "error": format!("no widget {index}") });
        };
        let Some(cmd) = set_command(&w.data, value) else {
            return json!({ "ok": false, "error": "that value doesn't fit this widget" });
        };
        let result = self.command(&cmd);
        if result["ok"] == json!(true) {
            let _ = self.file.nlogox.set_widget_value(index, value);
            self.widgets = self.file.nlogox.typed_widgets();
        }
        result
    }

    // ------------------------------------------------------------------------ reading

    /// Every monitor's text as the app shows it (`Sessions::emit_monitors`), and the ticks.
    /// Monitors read on a copy of the generator, so reading them never changes a run.
    pub fn monitors(&mut self) -> Json {
        let monitors: Vec<(usize, String, i32)> = self
            .widgets
            .iter()
            .filter_map(|w| match &w.data {
                WidgetData::Monitor {
                    source, precision, ..
                } if !source.trim().is_empty() => Some((w.index, source.clone(), *precision)),
                _ => None,
            })
            .collect();
        let values: Vec<Json> = monitors
            .iter()
            .map(|(index, reporter, precision)| {
                match logos_interface::observe(&mut self.model, reporter) {
                    Ok(v) => {
                        let v = self.model.world().to_protocol(&v);
                        json!({ "index": index, "text": display::display(&v, Some(*precision)), "error": false })
                    }
                    Err(_) => json!({ "index": index, "text": "N/A", "error": true }),
                }
            })
            .collect();
        json!({ "ticks": self.model.world().ticks(), "values": values })
    }

    /// Reporters' values (the app's `observe`), as text.
    pub fn observe(&mut self, reporters: &[String]) -> Json {
        let values: Vec<Json> = reporters
            .iter()
            .map(|r| match logos_interface::observe(&mut self.model, r) {
                Ok(v) => {
                    let v = self.model.world().to_protocol(&v);
                    json!({ "text": display::display(&v, None), "ok": true })
                }
                Err(e) => json!({ "text": message(&e), "ok": false }),
            })
            .collect();
        json!({ "ticks": self.model.world().ticks(), "values": values })
    }

    /// Every plot with all its points (`model-plots` with `full`), from now on changes.
    pub fn plots_full(&mut self) -> Json {
        let plots = self.plots.full(self.model.plots());
        as_protocol_plots(plots)
    }

    /// The plots' changes since they were last sent (`model-plots` without `full`).
    pub fn plot_changes(&mut self) -> Json {
        Json::Array(self.plots.changes(self.model.plots()))
    }

    /// What the model printed since the last call: `[text, outputArea]` pairs.
    pub fn output(&mut self) -> Json {
        let taken = std::mem::take(&mut *self.output.lock().unwrap());
        json!(taken)
    }

    pub fn ticks(&self) -> Option<f64> {
        self.model.world().ticks()
    }

    /// The view as the workspace sends it (`Workspace::send_view`): what was drawn since the
    /// last frame folded into the drawing layer, then the picture, laid out as the app's window
    /// reads it (`logos_interface::frames`).
    pub fn view_frame(&mut self) -> Vec<u8> {
        let events = self.model.world_mut().take_drawing();
        let mut drawing = self.drawing.lock().unwrap();
        self.renderer
            .draw_into(&mut drawing, self.model.world(), events);
        let world = self.model.world();
        let (width, height, rgba) =
            self.renderer
                .render(world, drawing.as_ref(), self.model.perspective());
        drop(drawing);
        let sequence = self.view_sequence;
        self.view_sequence += 1;
        let frame = ViewFrame {
            workspace: 1,
            run: 0,
            sequence,
            ticks: world.ticks(),
            width,
            height,
            rgba,
        };
        logos_interface::frames::encode_view(&frame, sent_ms())
    }

    /// The agents' state as a binary frame (`Workspace::send_agents`), for hovering and
    /// inspecting agents in the view.
    pub fn agents_frame(&mut self) -> Vec<u8> {
        let sequence = self.agents_sequence;
        self.agents_sequence += 1;
        let frame = frames::agents(self.model.world(), &self.indexes, 1, 0, sequence);
        logos_interface::frames::encode_agents(&frame, sent_ms())
    }

    /// Speed pacing (`Workspace::pause`): the pause after an iteration that the speed slider
    /// asks for, in milliseconds, before and after counting the iteration's own time.
    pub fn pace(&self, speed: Option<f64>) -> Json {
        let Some(speed) = speed else {
            return json!({ "slowdownMs": 0.0, "gapMs": 0.0 });
        };
        let slowdown = logos_native_bridge::pace::slowdown(speed);
        let gap = logos_native_bridge::pace::iteration_gap(speed, self.file.view.frame_rate);
        json!({
            "slowdownMs": slowdown.as_secs_f64() * 1000.0,
            "gapMs": gap.as_secs_f64() * 1000.0,
        })
    }

    // ------------------------------------------------------------------------ checking

    /// The world's hashes now, as the `worlds` tool writes them, with what was drawn folded
    /// into the drawing first (`equality::Drawing::fold`).
    pub fn hashes(&mut self) -> String {
        let events = self.model.world_mut().take_drawing();
        let mut drawing = self.drawing.lock().unwrap();
        self.renderer
            .draw_into(&mut drawing, self.model.world(), events);
        drop(drawing);
        Hashes::of(&self.model.world_file()).line()
    }

    /// What the `worlds` tool records for a model (`examples/worlds.rs`), run the page's way:
    /// `random-seed 42`, the setup buttons, then `steps` iterations of go as a forever
    /// button's run, with the world's hashes after setup and after each. The page was opened
    /// with seed 42 and has run `startup`, as the tool does.
    pub fn worlds(
        &mut self,
        setup: Option<&str>,
        until_stopped: Option<&str>,
        go: Option<&str>,
        steps: u32,
    ) -> String {
        let mut lines = String::new();
        let mut set_up = || -> Result<(), String> {
            let pressed = |page: &mut Page, source: &str| -> Result<bool, String> {
                page.model.run(source).map_err(|e| message(&e))
            };
            pressed(self, "random-seed 42")?;
            if let Some(setup) = setup {
                pressed(self, setup)?;
            }
            if let Some(more) = until_stopped {
                for _ in 0..10_000 {
                    if pressed(self, more)? {
                        break;
                    }
                }
            }
            Ok(())
        };
        let set = set_up();
        lines.push_str(&format!("setup {}\n", self.hashes()));
        if let Err(e) = set {
            lines.push_str(&format!(
                "end setup failed: setup: {}\n",
                e.replace(['\n', '\r'], " ")
            ));
            return lines;
        }
        let Some(go) = go else {
            lines.push_str("end no go button\n");
            return lines;
        };
        if let Err(e) = self.model.compile(go, false) {
            lines.push_str(&format!(
                "end error at step 1: {}\n",
                message(&e).replace(['\n', '\r'], " ")
            ));
            return lines;
        }
        self.run = Some(Run {
            source: go.to_owned(),
            every: EveryTimes::default(),
            iterations: 0,
        });
        let mut ended = format!("limit after {steps} steps");
        for step in 1..=steps {
            let r = self.iterate();
            lines.push_str(&format!("{step} {}\n", self.hashes()));
            match r["reason"].as_str() {
                Some("stopped") => {
                    ended = format!("stopped at step {step}");
                    break;
                }
                Some("error") | Some("halted") => {
                    let e = r["error"]
                        .as_str()
                        .unwrap_or("halted")
                        .replace(['\n', '\r'], " ");
                    ended = format!("error at step {step}: {e}");
                    break;
                }
                _ => {}
            }
        }
        self.run = None;
        lines.push_str(&format!("end {ended}\n"));
        lines.push_str(&format!(
            "printed {:016x}\n",
            logos_native_bridge::world_hash::hash(self.model.output())
        ));
        lines
    }
}

/// The plots as the app sends them to its window (`PlotsResult`'s form, as `Sessions` passes
/// the bridge's answer on).
fn as_protocol_plots(plots: Json) -> Json {
    serde_json::from_value::<Vec<logos_protocol::Plot>>(plots.clone())
        .ok()
        .and_then(|p| serde_json::to_value(p).ok())
        .unwrap_or(plots)
}

/// The model built from its file, and its compile errors (`workspace.rs`'s `build`): a model
/// whose code doesn't compile is built without it, so its interface and world are there.
fn build(language: &Arc<Language>, file: &ModelFile, seed: u32) -> (Model, Vec<String>) {
    let mut errors: Vec<String> = file
        .includes
        .iter()
        .filter_map(|(_, text)| text.as_ref().err().cloned())
        .collect();
    let sources = file.sources();
    let made = Model::new(
        language.clone(),
        &sources,
        &file.interface,
        file.topology,
        seed,
    );
    let mut model = match made {
        Ok(model) if errors.is_empty() => model,
        Ok(_) => empty_model(language, file, seed),
        Err(e) => {
            errors.push(message(&e));
            empty_model(language, file, seed)
        }
    };
    model.world_mut().set_patch_size(file.view.patch_size);
    model.set_shapes(logos_interface::turtle_shape_names(&file.nlogox));
    model.set_link_shapes(logos_interface::link_shape_names(&file.nlogox));
    model.set_resources(file.nlogox.resources().unwrap_or_default());
    model.set_output_area(file.output_area);
    (model, errors)
}

/// A model with the interface and world but none of the code (`workspace.rs`'s `empty_model`).
fn empty_model(language: &Arc<Language>, file: &ModelFile, seed: u32) -> Model {
    Model::new(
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
    .expect("an empty model always builds")
}

//! Records what a model's world holds after its setup and after each go step, so one way of
//! running the native engine can be compared with another: the tree, the closures, machine
//! code and parallel mode must leave the same world, bit
//! for bit, from the same model, seed and steps.
//!
//! ```text
//! worlds --one FILE --name NAME --out FILE [--steps N] [--seconds S] [--full STEP]
//!        [--parallel exact:THREADS|fast:THREADS] [--record display|ticks] [--table FILE]
//! worlds --table-to FILE
//! ```
//!
//! The model is opened and set up as the speed tool sets it up (`random-seed 42`, then its
//! setup buttons), and its go button is pressed up to N times (100), fewer when go stops
//! itself, fails, or S seconds (20) of steps have passed. How the engine runs is the
//! environment's, as for any program that uses it (`LOGOS_NATIVE_CLOSURES`, `LOGOS_JIT`).
//!
//! `--out` gets a line for the world after setup (`setup H H H`) and after each step
//! (`3 H H H`): hashes of the whole world, of all but the drawing's pixels, and of that with
//! its numbers read as values (`equality::Hashes`). Each is of the world as `export-world`
//! writes it, made comparable as the equality sweep makes NetLogo's (`logos_native_bridge::equality::comparable`: the date and
//! the model's file left out, the drawing as its pixels): every turtle's, patch's and link's
//! variables, the globals with the tick counter, the plots, the output area, the drawing and
//! the random number generator's state. A `pressed {json}` line first says what was pressed
//! (`equality::Pressed`), for the equality sweep to press the same in NetLogo. Then come
//! how the run ended (`end ...`), a hash of everything printed, and what machine code was
//! made and how often it handed a step back to the engine (`code ...`, `fallbacks ...`), or
//! why this build and process can make none (`unavailable ...`). `--full STEP` also writes that
//! step's world (0 is the one after setup), as written with only its date line left out, to
//! the `--out` file's name with `.world` added, for finding where two runs differ.
//!
//! `--record display|ticks` runs with the run recorder attached as the command line attaches it
//! (`recorder::attach`, the display hook, a frame at the end of each command, the final state,
//! the model's view overlays), writing a GIF beside `--out` (deleted at the end; `display`: a
//! frame at each `display`; `ticks`: also one every tick, at half size). The world's hashes
//! must be those of the run without it; a `record` line says what the recording came to
//! (frames, bytes, how it ended) or why none could be made (`record error ...`).
//!
//! `--table FILE` is NetLogo's primitive table, which has its bundled extensions; without it
//! models that use them don't open. `--table-to FILE` writes that table, as the speed tool
//! makes it for its own sweep (it needs NetLogo 7.0.4 and the bridge jar).

use std::fmt::Write as _;
use std::path::{Path, PathBuf};
use std::process::ExitCode;
use std::time::Instant;

use logos_engine_native::{Model, Parallel, ParallelMode};
use logos_native_bridge::coverage::{
    NETLOGO, Outcome, Verdict, language, netlogo_table, prepare, set_up,
};
use logos_native_bridge::equality::{Drawing, Hashes, Pressed, hash, without_date};
use logos_native_bridge::recorder::{
    Every, RecordSpec, Shared, ViewRecorder, attach, detach, lock_recorder,
};

fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();
    match run(&args) {
        Ok(()) => ExitCode::SUCCESS,
        Err(e) => {
            eprintln!("error: {e}");
            ExitCode::FAILURE
        }
    }
}

fn value<'a>(args: &'a [String], name: &str) -> Option<&'a str> {
    args.iter()
        .position(|a| a == name)
        .and_then(|i| args.get(i + 1))
        .map(String::as_str)
}

fn number<T: std::str::FromStr>(args: &[String], name: &str, default: T) -> Result<T, String> {
    match value(args, name) {
        Some(v) => v.parse().map_err(|_| format!("{name} needs a number")),
        None => Ok(default),
    }
}

/// What to record.
struct Asked {
    file: PathBuf,
    name: String,
    steps: u32,
    seconds: f64,
    /// The step whose world is written whole, and where.
    full: Option<(u32, PathBuf)>,
    parallel: Option<Parallel>,
    /// Record the run's view too (`--record`): the file, and whether a frame is taken every tick.
    record: Option<(PathBuf, bool)>,
}

fn run(args: &[String]) -> Result<(), String> {
    if let Some(table) = value(args, "--table-to") {
        let home =
            logos_bridge_client::find_netlogo_home(NETLOGO).ok_or("NetLogo 7.0.4 was not found")?;
        let holds = netlogo_table(&home, Path::new(table))?;
        println!("{holds}");
        return Ok(());
    }
    let out = PathBuf::from(value(args, "--out").ok_or("--out needs a file")?);
    let parallel = match value(args, "--parallel") {
        None => None,
        Some(text) => {
            let (mode, threads) = text
                .split_once(':')
                .ok_or("--parallel needs a mode and a number of threads, as exact:8")?;
            let mode = match mode {
                "exact" => ParallelMode::Exact,
                "fast" => ParallelMode::Fast,
                _ => return Err("--parallel's mode is exact or fast".into()),
            };
            let threads = threads
                .parse()
                .map_err(|_| "--parallel needs a number of threads")?;
            Some(Parallel {
                mode,
                ..Parallel::threads(threads)
            })
        }
    };
    let full = match value(args, "--full") {
        Some(step) => {
            let step = step.parse().map_err(|_| "--full needs a step")?;
            let mut name = out.clone().into_os_string();
            name.push(".world");
            Some((step, PathBuf::from(name)))
        }
        None => None,
    };
    let record_to = match value(args, "--record") {
        None => None,
        Some(mode) => {
            let ticks = match mode {
                "display" => false,
                "ticks" => true,
                _ => return Err("--record is display or ticks".into()),
            };
            let mut name = out.clone().into_os_string();
            name.push(".gif");
            Some((PathBuf::from(name), ticks))
        }
    };
    let asked = Asked {
        file: PathBuf::from(value(args, "--one").ok_or("--one needs a file")?),
        name: value(args, "--name").unwrap_or("model").to_owned(),
        steps: number(args, "--steps", 100)?,
        seconds: number(args, "--seconds", 20.0)?,
        full,
        parallel,
        record: record_to,
    };
    let (language, known) = language(value(args, "--table").map(Path::new))?;
    // The interpreter recurses as NetLogo's procedures do; models run on a large stack, as in
    // the speed tool.
    let lines = std::thread::Builder::new()
        .stack_size(512 << 20)
        .spawn(move || {
            let mut lines = String::new();
            let mut outcome = Outcome::new(asked.name.clone(), Verdict::Error);
            let mut stage = |_: &str| {};
            match prepare(&language, &asked.file, &known, &mut outcome, &mut stage) {
                Some(mut prepared) => {
                    pressed(&asked.file, &prepared, &mut lines);
                    // The output area and the drawing as the app has them, so the world file
                    // has them.
                    let drawing = Drawing::keep(&mut prepared.model, &asked.file).ok();
                    let recording = asked.record.as_ref().map(|(path, ticks)| {
                        start_recording(&mut prepared.model, &asked.file, path, *ticks)
                    });
                    record(
                        &asked,
                        &mut prepared,
                        drawing.as_ref(),
                        recording.as_ref().and_then(|r| r.as_ref().ok()),
                        &mut outcome,
                        &mut lines,
                    );
                    match recording {
                        Some(Ok(shared)) => end_recording(&mut prepared.model, &shared, &mut lines),
                        Some(Err(why)) => {
                            let _ = writeln!(lines, "record error {}", why.replace('\n', " "));
                        }
                        None => {}
                    }
                    made(&prepared.model, &mut lines);
                    // Said in the record, so a run that could make no machine code can't
                    // pass for one that made some.
                    if let Err(why) = Model::jit_available() {
                        let _ = writeln!(lines, "unavailable {why}");
                    }
                }
                None => {
                    if outcome.verdict == Verdict::Unsupported {
                        let _ = writeln!(lines, "missing {}", outcome.missing.join(" "));
                    }
                    let _ = writeln!(lines, "end not opened: {}", failure(&outcome));
                }
            }
            lines
        })
        .map_err(|e| e.to_string())?
        .join()
        .map_err(|_| "the model's thread panicked".to_owned())?;
    std::fs::write(&out, lines).map_err(|e| format!("{}: {e}", out.display()))
}

/// Where and why a model failed, on one line.
fn failure(outcome: &Outcome) -> String {
    let text = format!(
        "{}: {}",
        outcome.stage.as_deref().unwrap_or("?"),
        outcome.error.as_deref().unwrap_or("?")
    );
    text.replace(['\n', '\r'], " ")
}

/// What is pressed, and whether the model uses HubNet or the wall clock, on a line.
fn pressed(file: &Path, prepared: &logos_native_bridge::coverage::Prepared, lines: &mut String) {
    use logos_native_bridge::speed::{clock_driven, uses_hubnet};
    let code = std::fs::read_to_string(file)
        .ok()
        .and_then(|text| logos_nlogox::Nlogox::parse(text).ok())
        .and_then(|n| n.code().ok())
        .unwrap_or_default();
    let b = &prepared.buttons;
    let pressed = Pressed {
        startup: prepared.has_startup,
        setup: b.setup.clone(),
        until_stopped: b.until_stopped.clone(),
        go: b.go.clone(),
        hubnet: uses_hubnet(&code),
        clock_driven: b.go.as_deref().is_some_and(|go| clock_driven(&code, go)),
    };
    if let Ok(json) = serde_json::to_string(&pressed) {
        let _ = writeln!(lines, "pressed {json}");
    }
}

/// Sets the model up, presses go, and writes a line for the world after each.
fn record(
    asked: &Asked,
    prepared: &mut logos_native_bridge::coverage::Prepared,
    drawing: Option<&Drawing>,
    recording: Option<&Shared>,
    outcome: &mut Outcome,
    lines: &mut String,
) {
    let mut stage = |_: &str| {};
    if let Some(parallel) = asked.parallel
        && let Err(e) = prepared.model.set_parallel(Some(parallel))
    {
        let _ = writeln!(lines, "end parallel mode: {e}");
        return;
    }
    let note = |model: &mut Model, step: u32, lines: &mut String| {
        if let Some(d) = drawing {
            d.fold(model);
        }
        let text = model.world_file();
        let name = if step == 0 {
            "setup".to_owned()
        } else {
            step.to_string()
        };
        let _ = writeln!(lines, "{name} {}", Hashes::of(&text).line());
        if let Some((at, file)) = &asked.full
            && *at == step
        {
            let _ = std::fs::write(file, without_date(&text));
        }
    };
    let set = set_up(prepared, outcome, true, &mut stage);
    if let Some(shared) = recording {
        command_ended(&mut prepared.model, shared);
    }
    note(&mut prepared.model, 0, lines);
    if set.is_err() {
        let _ = writeln!(lines, "end setup failed: {}", failure(outcome));
        return;
    }
    let Some(go) = prepared.buttons.go.clone() else {
        let _ = writeln!(lines, "end no go button");
        return;
    };
    let start = Instant::now();
    let mut ended = format!("limit after {} steps", asked.steps);
    for step in 1..=asked.steps {
        let ran = prepared.model.run(&go);
        if let Some(shared) = recording {
            command_ended(&mut prepared.model, shared);
        }
        note(&mut prepared.model, step, lines);
        match ran {
            Ok(true) => {
                ended = format!("stopped at step {step}");
                break;
            }
            Ok(false) => {}
            Err(e) => {
                let e = e.to_string().replace(['\n', '\r'], " ");
                ended = format!("error at step {step}: {e}");
                break;
            }
        }
        if step < asked.steps && start.elapsed().as_secs_f64() >= asked.seconds {
            ended = format!("time after {step} steps");
            break;
        }
    }
    let _ = writeln!(lines, "end {ended}");
    let _ = writeln!(lines, "printed {:016x}", hash(prepared.model.output()));
    if let Some(stats) = prepared.model.parallel_stats() {
        let _ = writeln!(
            lines,
            "parallel independent {} threaded {} redone {}",
            stats.independent_asks, stats.threaded_asks, stats.redone_asks
        );
    }
}

/// What machine code the model had, and how often it handed a step back to the engine.
#[cfg(feature = "jit")]
fn made(model: &Model, lines: &mut String) {
    use logos_engine_native::closure::{jit_fallbacks, jit_stats, jit_wait_idle};
    jit_wait_idle();
    let Some(report) = model.jit_report() else {
        let _ = writeln!(lines, "code none");
        return;
    };
    let stats = jit_stats();
    let _ = writeln!(
        lines,
        "code functions {} bytes {} parts {} closures {} left {} direct {} reporters {}",
        report.functions,
        report.bytes,
        report.native_parts,
        report.closure_calls,
        report.left_as_closures,
        stats.direct,
        stats.reporters
    );
    let [compared, read, stored, declined, called] = jit_fallbacks();
    let _ = writeln!(
        lines,
        "fallbacks compared {compared} read {read} stored {stored} declined {declined} called {called}"
    );
}

#[cfg(not(feature = "jit"))]
fn made(_: &Model, lines: &mut String) {
    let _ = writeln!(lines, "code none");
}

/// Attaches a recorder as the command line does: the model's view drawn as the app draws it
/// (a renderer of the model's file and a drawing layer of its own), the file's view overlays,
/// and the display hook. With `ticks` a frame is also taken at the end of each command, every
/// tick, at half size. At most 40 frames are kept.
fn start_recording(
    model: &mut Model,
    file: &Path,
    path: &Path,
    ticks: bool,
) -> Result<Shared, String> {
    let text = std::fs::read_to_string(file).map_err(|e| e.to_string())?;
    let model_file = logos_native_bridge::model_file::ModelFile::read(Some(file), text)?;
    let renderer = std::sync::Arc::new(logos_native_bridge::render::Renderer::new(&model_file));
    let mut spec = RecordSpec::new(path);
    spec.max_frames = 40;
    if ticks {
        spec.every = Every::Ticks(1.0);
        spec.scale = 0.5;
    }
    let recorder = ViewRecorder::new(spec, renderer, std::sync::Arc::default())?
        .with_overlay(&model_file.code);
    let shared: Shared = std::sync::Arc::new(std::sync::Mutex::new(Some(recorder)));
    attach(model, shared.clone());
    Ok(shared)
}

/// What a workspace does when a command ends: the overlays sampled for the frame, then the
/// frame if one is due.
fn command_ended(model: &mut Model, shared: &Shared) {
    let on = std::sync::atomic::AtomicBool::new(true);
    let mut guard = lock_recorder(shared, &on);
    let Some(r) = guard.as_mut() else {
        return;
    };
    let progress = model.world().ticks();
    if r.tick_due(progress) {
        sample_overlay(model, r);
    }
    r.at_tick(model.world(), model.perspective(), progress, false);
}

fn sample_overlay(model: &mut Model, r: &mut ViewRecorder) {
    if !r.wants_overlay() {
        return;
    }
    let bounds = ViewRecorder::bounds_of(model.world());
    r.sample_overlay(bounds, &mut |rep| {
        logos_experiment::native::observe(model, rep).map_err(|e| e.to_string())
    });
}

/// The end of the run: the final state's frame, the recording's file, and a line of what it
/// came to.
fn end_recording(model: &mut Model, shared: &Shared, lines: &mut String) {
    let on = std::sync::atomic::AtomicBool::new(true);
    let taken = {
        let mut guard = lock_recorder(shared, &on);
        if let Some(r) = guard.as_mut() {
            if r.end_due() {
                sample_overlay(model, r);
            }
            r.at_end(model.world(), model.perspective());
        }
        guard.take()
    };
    detach(model, false);
    let Some(r) = taken else {
        let _ = writeln!(lines, "record error the recorder was taken out");
        return;
    };
    let path = r.path().to_owned();
    let said = r.error().map(str::to_owned);
    match r.finish() {
        Ok(s) => {
            let _ = writeln!(
                lines,
                "record frames {} written {} dropped {} bytes {} size {}x{} truncated {}{}",
                s.frames,
                s.frames_written,
                s.frames_dropped,
                s.bytes,
                s.width,
                s.height,
                s.truncated.map_or("no".to_owned(), |t| format!("{t:?}")),
                said.map_or(String::new(), |e| format!(" said {}", e.replace('\n', " ")))
            );
        }
        Err(e) => {
            let _ = writeln!(lines, "record error {}", e.replace('\n', " "));
        }
    }
    let _ = std::fs::remove_file(path);
}

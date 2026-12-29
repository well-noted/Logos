//! `logos record`: runs a model and records its view as a GIF or MP4.
//!
//! On the native engine the model is opened in the native bridge, in this process, as the
//! app and `logos serve` open it, so the view is drawn by the same drawing host, including
//! the frames `display` makes in the middle of a procedure. On NetLogo the Java bridge writes
//! NetLogo's own `export-view` of each frame to a spool file, and the native recorder's encoder
//! turns the spool into the file when the run ends, as the app does
//! (docs/record-run-netlogo-design.md). Recording reads the world only: the run's numbers are
//! the same with and without it (tests/record.rs).

use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use logos_bridge_client::protocol::{RunOptions, RunStreams, WorkspaceId};
use logos_bridge_client::{Bridge, BridgeConfig, ClientError, find_netlogo_home};
use logos_native_bridge::recorder::{
    Every, RecordSpec, SpoolReport, ViewRecorder, encode_spool, summary_json,
};
use serde_json::{Value, json};

pub const USAGE: &str = "\
  logos record MODEL OUT.gif|OUT.mp4 [--steps N] [--until REPORTER] [--seed S]
               [--set VAR=VALUE]... [--setup CMD] [--go CMD] [--every display|ticks=N]
               [--scale S] [--fps F] [--max-frames N] [--max-bytes N] [--report REPORTER]...
               [--engine native|netlogo]

  record         run a model and record its view as a GIF (or an MP4, when OUT ends in .mp4):
                 a frame at every `display` the code runs, including the ones in the middle of
                 a procedure, and one of the final state. A model whose `go` calls no `display`
                 gets a frame at every tick.
                 The run is the same with and without recording: same seed, same numbers.
                 Prints one line: frames, size, whether a limit cut it short, and the time.
    --steps N      run `go` N times
    --until R      stop when the reporter R is true (checked after each `go`); with --steps,
                   whichever comes first. One of the two is required
    --seed S       `random-seed S`, before the settings and `setup`
    --set VAR=VALUE  `set VAR VALUE` before `setup`; VALUE is NetLogo code, so a string needs
                   its quotes (--set 'region=\"north\"'); repeat for more
    --setup CMD    the setup commands (default: setup)
    --go CMD       the commands repeated (default: go)
    --every WHEN   display: frames at `display` and at the end only; ticks=N: also one when
                   N more ticks have passed at the end of a `go`. Without --every: as
                   display, or as ticks=1 when `go` calls no `display`
    --scale S      the picture's size relative to the view, up to 1 (default 1; 0.5 is half as
                   wide and high)
    --fps F        frames a second when played (default 10; an MP4 is always 25)
    --max-frames N frames kept before the rest are dropped (default 600)
    --max-bytes N  the file stops at this many bytes (default 64 MiB)
    --report R     print the value of reporter R when the run ends (repeat for more)
    --engine KIND  native (the default: the view as Logos draws it, with its overlays) or
                   netlogo (NetLogo 7.0.4's own export-view of each frame, without overlays)
  example: logos record Dust-Bowl.nlogox storm.gif --seed 1935 --set show-wind?=true --steps 76
";

const NETLOGO_VERSION: &str = "7.0.4";

#[derive(Clone, Copy, PartialEq)]
enum Engine {
    Native,
    NetLogo,
}

struct Args {
    engine: Engine,
    model: PathBuf,
    out: PathBuf,
    steps: Option<u64>,
    until: Option<String>,
    seed: Option<String>,
    sets: Vec<(String, String)>,
    setup: String,
    go: String,
    /// `--every`; `None` when it isn't given ([`Every::Auto`]).
    every: Option<Every>,
    scale: Option<f64>,
    fps: Option<f64>,
    max_frames: Option<u64>,
    max_bytes: Option<u64>,
    reports: Vec<String>,
}

fn number<T: std::str::FromStr>(name: &str, v: &str) -> Result<T, String> {
    v.parse()
        .map_err(|_| format!("{name} needs a number, not {v}"))
}

fn parse(args: &[&str]) -> Result<Args, String> {
    let mut paths = Vec::new();
    let mut a = Args {
        engine: Engine::Native,
        model: PathBuf::new(),
        out: PathBuf::new(),
        steps: None,
        until: None,
        seed: None,
        sets: Vec::new(),
        setup: "setup".into(),
        go: "go".into(),
        every: None,
        scale: None,
        fps: None,
        max_frames: None,
        max_bytes: None,
        reports: Vec::new(),
    };
    let mut it = args.iter();
    while let Some(arg) = it.next() {
        let mut value = |name: &str| {
            it.next()
                .map(|s| s.to_string())
                .ok_or_else(|| format!("{name} needs a value"))
        };
        match *arg {
            "--steps" => a.steps = Some(number("--steps", &value("--steps")?)?),
            "--until" => a.until = Some(value("--until")?),
            "--seed" => {
                let s = value("--seed")?;
                let _: i64 = number("--seed", &s)?;
                a.seed = Some(s);
            }
            "--set" => {
                let s = value("--set")?;
                let (var, val) = s
                    .split_once('=')
                    .filter(|(v, x)| !v.trim().is_empty() && !x.trim().is_empty())
                    .ok_or_else(|| format!("--set needs VAR=VALUE, not {s}"))?;
                a.sets.push((var.trim().to_owned(), val.trim().to_owned()));
            }
            "--setup" => a.setup = value("--setup")?,
            "--go" => a.go = value("--go")?,
            "--every" => {
                let w = value("--every")?;
                match w.as_str() {
                    "display" => a.every = Some(Every::Display),
                    t => {
                        let n = t
                            .strip_prefix("ticks=")
                            .ok_or_else(|| format!("--every is display or ticks=N, not {t}"))?;
                        let n: f64 = number("--every ticks=", n)?;
                        if !(n.is_finite() && n > 0.0) {
                            return Err("--every ticks=N needs N above 0".into());
                        }
                        a.every = Some(Every::Ticks(n));
                    }
                }
            }
            "--scale" => {
                let s: f64 = number("--scale", &value("--scale")?)?;
                if !(s.is_finite() && s > 0.0 && s <= 1.0) {
                    return Err("--scale is above 0 and at most 1".into());
                }
                a.scale = Some(s);
            }
            "--fps" => {
                let f: f64 = number("--fps", &value("--fps")?)?;
                if !(f.is_finite() && f > 0.0) {
                    return Err("--fps needs a number above 0".into());
                }
                a.fps = Some(f);
            }
            "--max-frames" => a.max_frames = Some(number("--max-frames", &value("--max-frames")?)?),
            "--max-bytes" => a.max_bytes = Some(number("--max-bytes", &value("--max-bytes")?)?),
            "--report" => a.reports.push(value("--report")?),
            "--engine" => {
                let k = value("--engine")?;
                a.engine = match k.as_str() {
                    "native" => Engine::Native,
                    "netlogo" => Engine::NetLogo,
                    _ => return Err(format!("--engine is netlogo or native, not {k}")),
                };
            }
            s if s.starts_with("--") => return Err(format!("unknown option {s}\n\n{USAGE}")),
            s => paths.push(PathBuf::from(s)),
        }
    }
    let [model, out] = paths.as_slice() else {
        return Err(format!("usage:\n{USAGE}"));
    };
    if a.steps.is_none() && a.until.is_none() {
        return Err("give --steps N or --until REPORTER: the run needs an end".into());
    }
    let ext = out
        .extension()
        .and_then(|e| e.to_str())
        .map(str::to_ascii_lowercase);
    if !matches!(ext.as_deref(), Some("gif" | "mp4")) {
        return Err(format!(
            "the output file ends in .gif or .mp4, not {}",
            out.display()
        ));
    }
    a.model = model.clone();
    a.out = out.clone();
    Ok(a)
}

fn err(e: ClientError) -> String {
    e.to_string()
}

/// A command run through the workspace, with the time a model's setup can take.
fn command(bridge: &Bridge, ws: WorkspaceId, source: &str) -> Result<(), String> {
    bridge
        .command_with_timeout(ws, source, Duration::from_secs(24 * 3600))
        .map_err(|e| format!("{source}: {}", err(e)))
}

pub fn run(args: &[&str]) -> Result<(), String> {
    if args.iter().any(|a| matches!(*a, "--help" | "-h")) {
        print!("usage:\n{USAGE}");
        return Ok(());
    }
    let a = parse(args)?;
    if !a.model.is_file() {
        return Err(format!("the model {} isn't there", a.model.display()));
    }
    let out = std::path::absolute(&a.out).map_err(|e| e.to_string())?;
    if let Some(dir) = out.parent()
        && !dir.is_dir()
    {
        return Err(format!("the folder {} isn't there", dir.display()));
    }
    let started = Instant::now();
    let bridge = match a.engine {
        Engine::Native => logos_native_bridge::start().map_err(err)?,
        Engine::NetLogo => netlogo_bridge()?,
    };
    let recorded = record(&bridge, &a, &out, started);
    if a.engine == Engine::NetLogo {
        let _ = bridge.shutdown();
    }
    recorded
}

/// The Java bridge on NetLogo 7.0.4, found as `logos export` and `logos check` find it.
fn netlogo_bridge() -> Result<Bridge, String> {
    let home = find_netlogo_home(NETLOGO_VERSION).ok_or_else(|| {
        format!("NetLogo {NETLOGO_VERSION} wasn't found; install it or set LOGOS_NETLOGO_HOME")
    })?;
    let jar = crate::check::bridge_jar().ok_or(
        "the bridge jar wasn't found; build it (cd bridge; ./gradlew jar) or set LOGOS_BRIDGE_JAR",
    )?;
    Bridge::spawn(&BridgeConfig::new(home, NETLOGO_VERSION, jar))
        .map_err(|e| format!("the NetLogo bridge didn't start: {e}"))
}

/// A recording under way.
enum Recording {
    /// The native bridge draws and encodes the frames itself.
    Native,
    /// The Java bridge writes NetLogo's frames to `spool`; they are encoded into the file when
    /// the run ends.
    NetLogo { spec: RecordSpec, spool: PathBuf },
}

/// Starts recording `ws` to `out` with the options of `a`.
fn start_recording(
    bridge: &Bridge,
    ws: WorkspaceId,
    a: &Args,
    out: &Path,
) -> Result<Recording, String> {
    let started =
        |r: Result<Value, ClientError>| r.map_err(|e| format!("can't start recording: {}", err(e)));
    if a.engine == Engine::Native {
        let mut spec = json!({ "workspace": ws, "path": out.display().to_string() });
        match a.every {
            None | Some(Every::Auto) => spec["ticksWithoutDisplay"] = json!(true),
            Some(Every::Ticks(n)) => spec["everyTicks"] = json!(n),
            Some(Every::Display) => {}
        }
        if let Some(n) = a.max_frames {
            spec["maxFrames"] = json!(n);
        }
        if let Some(n) = a.scale {
            spec["scale"] = json!(n);
        }
        if let Some(n) = a.fps {
            spec["fps"] = json!(n);
        }
        if let Some(n) = a.max_bytes {
            spec["maxBytes"] = json!(n);
        }
        started(bridge.call("workspace.recordStart", spec, Duration::from_secs(60)))?;
        return Ok(Recording::Native);
    }
    let mut spec = RecordSpec::new(out);
    spec.every = a.every.unwrap_or(Every::Auto);
    if let Some(n) = a.max_frames {
        spec.max_frames = usize::try_from(n).unwrap_or(usize::MAX);
    }
    if let Some(n) = a.scale {
        spec.scale = n;
    }
    if let Some(n) = a.fps {
        spec.fps = n;
    }
    spec.max_bytes = a.max_bytes;
    // The file is checked as the native recorder checks it, before any frame is taken.
    ViewRecorder::for_frames(spec.clone()).map_err(|e| format!("can't start recording: {e}"))?;
    let spool = std::env::temp_dir().join(format!("logos-record-{}.frames", std::process::id()));
    let mut params = json!({
        "workspace": ws,
        "spool": spool.display().to_string(),
        "maxFrames": spec.max_frames,
    });
    match spec.every {
        Every::Auto => params["ticksWithoutDisplay"] = json!(true),
        Every::Ticks(n) => params["everyTicks"] = json!(n),
        Every::Display => {}
    }
    started(bridge.call(
        "workspace.recordFramesStart",
        params,
        Duration::from_secs(60),
    ))?;
    Ok(Recording::NetLogo { spec, spool })
}

/// Ends the recording and returns its summary (`path`, `frames`, `bytes`, `truncated`,
/// `error`, ...). On NetLogo the frames are encoded here.
fn stop_recording(bridge: &Bridge, ws: WorkspaceId, r: Recording) -> Result<Value, String> {
    let stop = json!({ "workspace": ws });
    let long = Duration::from_secs(600);
    match r {
        Recording::Native => bridge
            .call("workspace.recordStop", stop, long)
            .map_err(|e| format!("can't end recording: {}", err(e))),
        Recording::NetLogo { spec, spool } => {
            let report = bridge.call("workspace.recordFramesStop", stop, long);
            let report = report.map(|r| SpoolReport::from_reply(&r));
            let done = report
                .map_err(|e| format!("can't end recording: {}", err(e)))
                .and_then(|report| encode_spool(&spool, spec, &report));
            let _ = std::fs::remove_file(&spool);
            Ok(summary_json(done))
        }
    }
}

fn record(bridge: &Bridge, a: &Args, out: &Path, started: Instant) -> Result<(), String> {
    let opened = match a.engine {
        Engine::Native => bridge.open_in_interface(&a.model),
        Engine::NetLogo => bridge.open(&a.model),
    }
    .map_err(err)?;
    if a.engine == Engine::NetLogo && !opened.compiled {
        let why = opened.errors.first().map_or("", |e| e.message.as_str());
        return Err(format!(
            "NetLogo can't compile this model: {}",
            why.lines().next().unwrap_or("").trim()
        ));
    }
    if a.engine == Engine::Native && (!opened.compiled || !opened.unsupported.is_empty()) {
        let why = if let Some(e) = opened.errors.first() {
            e.message.lines().next().unwrap_or("").trim().to_owned()
        } else {
            format!("it uses {}", opened.unsupported.join(", "))
        };
        return Err(format!(
            "the native engine can't run this model: {why}\nNetLogo runs it: record it there \
             with --engine netlogo"
        ));
    }
    let ws = opened.workspace;
    if let Some(seed) = &a.seed {
        command(bridge, ws, &format!("random-seed {seed}"))?;
    }
    for (var, val) in &a.sets {
        command(bridge, ws, &format!("set {var} {val}"))?;
    }
    let long = Duration::from_secs(24 * 3600);
    let recording = start_recording(bridge, ws, a, out)?;
    let ran = (|| -> Result<(u64, String), String> {
        command(bridge, ws, &a.setup)?;
        let options = RunOptions {
            stop_when: a.until.clone(),
            ..RunOptions::default()
        };
        let run = bridge
            .run_with(ws, &a.go, a.steps, &RunStreams::default(), &options)
            .map_err(err)?;
        let done = bridge.wait_run_finished(ws, run, long).map_err(err)?;
        if let Some(e) = &done.error {
            return Err(format!(
                "the run stopped with an error: {}",
                e.get("message").and_then(Value::as_str).unwrap_or("?")
            ));
        }
        Ok((done.iterations, format!("{:?}", done.reason).to_lowercase()))
    })();
    // Always end the recording, so the file is closed and says what it holds.
    let ended = stop_recording(bridge, ws, recording);
    while let Some(n) = bridge.try_notification() {
        if n.method == "workspace.output"
            && let Some(t) = n.params.get("text").and_then(Value::as_str)
        {
            eprint!("{t}");
        }
    }
    let (steps_done, reason) = ran?;
    let summary = ended?;
    if let Some(e) = summary.get("error").and_then(Value::as_str) {
        return Err(format!("recording failed: {e}"));
    }
    if !a.reports.is_empty() {
        let names: Vec<&str> = a.reports.iter().map(String::as_str).collect();
        let seen = bridge.observe(ws, &names).map_err(err)?;
        for (name, v) in a.reports.iter().zip(seen.values) {
            match v {
                Ok(v) => println!("{name} = {}", v.to_json()),
                Err(e) => println!("{name} = error: {}", e.message),
            }
        }
    }
    let elapsed = started.elapsed().as_secs_f64();
    let frames = summary["frames"].as_u64().unwrap_or(0);
    let truncated = summary["truncated"].as_str();
    println!(
        "recorded {} ({frames} frames, {}x{}, {:.1} KiB, truncated: {}) after {steps_done} \
         steps ({reason}) in {elapsed:.1} s ({:.2} s a frame)",
        path_text(out),
        summary["width"],
        summary["height"],
        summary["bytes"].as_u64().unwrap_or(0) as f64 / 1024.0,
        truncated.unwrap_or("no"),
        elapsed / frames.max(1) as f64,
    );
    if summary["sizeWarning"].as_bool() == Some(true) {
        eprintln!("logos: the file is large; --scale 0.5 or --max-frames make it smaller");
    }
    let _ = bridge.dispose(ws);
    Ok(())
}

fn path_text(p: &Path) -> String {
    p.display().to_string()
}

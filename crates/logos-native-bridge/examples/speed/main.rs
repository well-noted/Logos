//! The native engine's speed against NetLogo 7.0.4's on the Models Library
//! (`logos_native_bridge::speed`, `docs/native-coverage.md`). Run it with
//! `cargo xtask native-speed`, which builds this in release mode:
//!
//! ```text
//! speed [--models DIR] [--only TEXT]... [--out FILE] [--json FILE] [--resume]
//!       [--before FILE] [--budget SECONDS] [--max-steps N] [--repetitions N]
//!       [--timeout SECONDS] [--netlogo-limit SECONDS] [--native-only] [--profile]
//!       [--commit TEXT] [--pc TEXT]
//! ```
//!
//! Without `--models` it times the Models Library of the NetLogo 7.0.4 install, one model at a
//! time, so the two engines never run at once. `--json` keeps every model's result as a line
//! of its own as it comes, and `--resume` skips the models already in that file, so a long run
//! that stops can go on. `--before` is an earlier run's `--json` file, whose ratios get a
//! column of their own. `--native-only` times only the native engine. `--profile` (with the
//! `profile` feature) also counts where the native engine's time goes and writes each model's
//! largest costs instead of the table; `--sample` (Windows) samples where the model's thread is
//! during the timed steps instead, which changes nothing in the engine (build with
//! `CARGO_PROFILE_RELEASE_DEBUG=line-tables-only` for function names). `--into FILE` puts the table in place of the section
//! of that name in the file (the coverage report), or at its end; `--out FILE` writes it alone.
//!
//! `--one FILE --name NAME [--table FILE] [--budget ...] [--profile]` times one model on the
//! native engine and prints `stage ...` lines and one `result {json}` line; the sweep starts
//! one such process per model.

use std::collections::{BTreeMap, BTreeSet, VecDeque};
use std::fmt::Write as _;
use std::io::{BufRead, BufReader, Write};
use std::path::{Path, PathBuf};
use std::process::{Command, ExitCode, Stdio};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

#[cfg(windows)]
mod sampler;

use logos_native_bridge::coverage::{NETLOGO, Verdict, language, netlogo_table};
use logos_native_bridge::speed::{
    Budget, NativeRun, Row, SpeedInfo, bridge_alive, library_models, mark, netlogo_timed, relative,
    report, spawn_bridge, splice, time_native, time_netlogo,
};

/// mimalloc, the allocator `logos` and the app use, counting allocations while
/// `speed::COUNTING` is set (`--profile`).
struct Counting;

// SAFETY: every call goes to mimalloc as it came; only a counter is added.
unsafe impl std::alloc::GlobalAlloc for Counting {
    unsafe fn alloc(&self, layout: std::alloc::Layout) -> *mut u8 {
        count();
        unsafe { mimalloc::MiMalloc.alloc(layout) }
    }

    unsafe fn dealloc(&self, ptr: *mut u8, layout: std::alloc::Layout) {
        unsafe { mimalloc::MiMalloc.dealloc(ptr, layout) }
    }

    unsafe fn alloc_zeroed(&self, layout: std::alloc::Layout) -> *mut u8 {
        count();
        unsafe { mimalloc::MiMalloc.alloc_zeroed(layout) }
    }

    unsafe fn realloc(&self, ptr: *mut u8, layout: std::alloc::Layout, new_size: usize) -> *mut u8 {
        count();
        unsafe { mimalloc::MiMalloc.realloc(ptr, layout, new_size) }
    }
}

fn count() {
    use std::sync::atomic::Ordering::Relaxed;
    if logos_native_bridge::speed::COUNTING.load(Relaxed) {
        logos_native_bridge::speed::ALLOCATIONS.fetch_add(1, Relaxed);
    }
}

#[global_allocator]
static ALLOCATOR: Counting = Counting;

fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let result = if args.first().map(String::as_str) == Some("--one") {
        one(&args)
    } else {
        sweep(&args)
    };
    match result {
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

fn values<'a>(args: &'a [String], name: &str) -> Vec<&'a str> {
    args.windows(2)
        .filter(|w| w[0] == name)
        .map(|w| w[1].as_str())
        .collect()
}

fn flag(args: &[String], name: &str) -> bool {
    args.iter().any(|a| a == name)
}

fn number<T: std::str::FromStr>(args: &[String], name: &str, default: T) -> Result<T, String> {
    match value(args, name) {
        Some(v) => v.parse().map_err(|_| format!("{name} needs a number")),
        None => Ok(default),
    }
}

fn budget(args: &[String]) -> Result<Budget, String> {
    let d = Budget::default();
    Ok(Budget {
        seconds: number(args, "--budget", d.seconds)?,
        max_steps: number(args, "--max-steps", d.max_steps)?,
        repetitions: number(args, "--repetitions", d.repetitions)?.max(1),
    })
}

// ------------------------------------------------------------------------- one model

fn one(args: &[String]) -> Result<(), String> {
    let file = PathBuf::from(value(args, "--one").ok_or("--one needs a file")?);
    let name = value(args, "--name").unwrap_or("model").to_owned();
    let budget = budget(args)?;
    let profile = flag(args, "--profile");
    let sample = flag(args, "--sample");
    let (language, known) = language(value(args, "--table").map(Path::new))?;
    let (ready, started) = std::sync::mpsc::channel();
    // The interpreter recurses as NetLogo's procedures do; models run on a large stack, as in
    // the engine's own tests.
    let model = std::thread::Builder::new()
        .stack_size(512 << 20)
        .spawn(move || {
            #[cfg(windows)]
            let _ = ready.send(sampler::Target::current());
            #[cfg(not(windows))]
            let _ = ready.send(());
            let mut stage = |s: &str| {
                let mut out = std::io::stdout().lock();
                let _ = writeln!(out, "stage {s}");
                let _ = out.flush();
            };
            time_native(&language, &file, name, &known, &budget, profile, &mut stage)
        })
        .map_err(|e| e.to_string())?;
    // Outside Windows there is no sampler: the target is `()` and the run isn't changed.
    #[cfg_attr(not(windows), allow(clippy::let_unit_value))]
    let target = started.recv().map_err(|e| e.to_string())?;
    let stop = Arc::new(std::sync::atomic::AtomicBool::new(false));
    #[cfg(windows)]
    let watcher = sample.then(|| {
        let stop = Arc::clone(&stop);
        std::thread::spawn(move || {
            sampler::sample(&target, &logos_native_bridge::speed::SAMPLING, stop)
        })
    });
    #[cfg(not(windows))]
    let _ = (target, sample);
    #[cfg_attr(not(windows), allow(unused_mut))]
    let mut run = model
        .join()
        .map_err(|_| "the model's thread panicked".to_owned())?;
    stop.store(true, std::sync::atomic::Ordering::Relaxed);
    #[cfg(windows)]
    if let Some(w) = watcher
        && let Ok(counts) = w.join()
    {
        run.samples = sampler::by_function(&counts).into_iter().take(40).collect();
    }
    let line = serde_json::to_string(&run).map_err(|e| e.to_string())?;
    println!("result {line}");
    Ok(())
}

// ------------------------------------------------------------------------- the sweep

struct Settings {
    exe: PathBuf,
    table: Option<PathBuf>,
    budget: Budget,
    profile: bool,
    sample: bool,
    timeout: Duration,
}

fn sweep(args: &[String]) -> Result<(), String> {
    let home = logos_bridge_client::find_netlogo_home(NETLOGO);
    let models = match value(args, "--models") {
        Some(dir) => PathBuf::from(dir),
        None => home
            .as_ref()
            .map(|h| h.join("models"))
            .ok_or("NetLogo 7.0.4 was not found; name a folder with --models")?,
    };
    let budget = budget(args)?;
    let timeout: u64 = number(args, "--timeout", 300)?;
    let netlogo_limit = Duration::from_secs(number(args, "--netlogo-limit", 120)?);
    let sample = flag(args, "--sample");
    let profile = flag(args, "--profile") || sample;
    let native_only = flag(args, "--native-only") || profile;
    let only = values(args, "--only");

    let mut files = library_models(&models);
    files.retain(|f| {
        let name = relative(&models, f);
        only.is_empty() || only.iter().any(|o| name.contains(o))
    });

    // Rows already timed, from an earlier run that stopped.
    let json_out = value(args, "--json").map(PathBuf::from);
    let mut rows: Vec<Row> = Vec::new();
    if flag(args, "--resume")
        && let Some(path) = &json_out
    {
        rows = read_rows(path);
        // Rows from a build that marked less are marked as this one marks them.
        for r in &mut rows {
            let file = models.join(&r.native.model);
            mark(&mut r.native, &file);
        }
        let done: BTreeSet<&str> = rows.iter().map(|r| r.native.model.as_str()).collect();
        files.retain(|f| !done.contains(relative(&models, f).as_str()));
        eprintln!("{} models already timed in {}", done.len(), path.display());
    } else if let Some(path) = &json_out {
        std::fs::write(path, "").map_err(|e| e.to_string())?;
    }
    eprintln!("{} models in {}", files.len(), models.display());

    let table_file =
        std::env::temp_dir().join(format!("logos-native-speed-{}.json", std::process::id()));
    // Without NetLogo's table, the native engine has only its own primitives' table, which
    // lacks NetLogo's bundled extensions, so models that use them show as unsupported.
    let table = home
        .as_ref()
        .and_then(|h| match netlogo_table(h, &table_file) {
            Ok(_) => Some(table_file.clone()),
            Err(e) => {
                eprintln!(
                    "NetLogo's primitive table couldn't be made ({e}); \
                     models that use its extensions will show as unsupported"
                );
                None
            }
        });
    let settings = Settings {
        exe: std::env::current_exe().map_err(|e| e.to_string())?,
        table,
        budget,
        profile: flag(args, "--profile"),
        sample,
        timeout: Duration::from_secs(timeout),
    };
    let mut bridge = None;
    if !native_only {
        let home = home.as_ref().ok_or("NetLogo 7.0.4 was not found")?;
        bridge = Some(spawn_bridge(home)?);
    }

    let total = files.len();
    let mut profiles = String::new();
    if profile {
        let _ = writeln!(
            profiles,
            "An allocation of 64 bytes and its release take {:.0} ns on this computer.
",
            allocation_cost()
        );
    }
    for (i, file) in files.iter().enumerate() {
        let name = relative(&models, file);
        let native = child(&settings, file, &name);
        let mut row = Row {
            native,
            netlogo: None,
            netlogo_error: None,
        };
        let steps = row.native.timing.as_ref().map(|t| t.steps).unwrap_or(0);
        let mut restart = false;
        // HubNet and clock-driven models aren't compared, so NetLogo isn't timed on them.
        if let Some(b) = &bridge
            && row.native.verdict == Verdict::Runs
            && steps > 0
            && netlogo_timed(&row.native)
        {
            // As many timed runs as the native engine had: more than the budget's for a short
            // model (`speed::repetitions`).
            let times = row
                .native
                .timing
                .as_ref()
                .and_then(|t| u32::try_from(t.seconds.len()).ok())
                .unwrap_or(budget.repetitions);
            match time_netlogo(b, file, &row.native, steps, times, netlogo_limit) {
                Ok(t) => row.netlogo = Some(t),
                Err(e) => {
                    row.netlogo_error = Some(e);
                    restart = !bridge_alive(b);
                }
            }
        }
        // A bridge that stopped answering is started again for the next model.
        if restart && let Some(home) = &home {
            if let Some(old) = bridge.take() {
                let _ = old.close_stdin_and_wait(Duration::from_secs(10));
            }
            bridge = spawn_bridge(home).ok();
        }
        let secs = |t: Option<f64>| t.map(|s| format!("{s:.3} s")).unwrap_or("-".into());
        eprintln!(
            "[{}/{total}] {name}: {} {} steps, native {}, NetLogo {}{}",
            i + 1,
            row.native.verdict.describe(),
            steps,
            secs(row.native.timing.as_ref().and_then(|t| t.median())),
            secs(row.netlogo.as_ref().and_then(|t| t.median())),
            row.ratio()
                .map(|r| format!(", ratio {r:.2}"))
                .unwrap_or_default()
        );
        if profile {
            write_profile(&mut profiles, &row);
        }
        if let Some(path) = &json_out {
            let line = serde_json::to_string(&row).map_err(|e| e.to_string())?;
            let mut f = std::fs::OpenOptions::new()
                .create(true)
                .append(true)
                .open(path)
                .map_err(|e| e.to_string())?;
            writeln!(f, "{line}").map_err(|e| e.to_string())?;
        }
        rows.push(row);
    }
    if let Some(b) = bridge {
        let _ = b.shutdown();
    }
    let _ = std::fs::remove_file(&table_file);

    let text = if profile {
        profiles
    } else {
        let before: BTreeMap<String, f64> = value(args, "--before")
            .map(|p| {
                read_rows(Path::new(p))
                    .iter()
                    .filter_map(|r| r.ratio().map(|x| (r.native.model.clone(), x)))
                    .collect()
            })
            .unwrap_or_default();
        let info = SpeedInfo {
            pc: value(args, "--pc").map(str::to_owned).unwrap_or_else(pc),
            commit: value(args, "--commit").unwrap_or("?").to_owned(),
            date: today(),
            budget,
            command: "cargo xtask native-speed".into(),
        };
        report(&rows, &info, &before)
    };
    match (value(args, "--out"), value(args, "--into")) {
        (Some(out), _) => {
            std::fs::write(out, &text).map_err(|e| e.to_string())?;
            eprintln!("wrote {out}");
        }
        (None, Some(into)) => {
            let old = std::fs::read_to_string(into).unwrap_or_default();
            std::fs::write(into, splice(&old, &text)).map_err(|e| e.to_string())?;
            eprintln!("wrote its section of {into}");
        }
        (None, None) => print!("{text}"),
    }
    Ok(())
}

/// What an allocation and its release cost here, in nanoseconds: a million of 64 bytes, each
/// freed before the next, as the engine's short-lived lists and agentsets are.
fn allocation_cost() -> f64 {
    const N: u32 = 1_000_000;
    let start = Instant::now();
    for i in 0..N {
        let b = std::hint::black_box(Box::new([i as u8; 64]));
        drop(b);
    }
    start.elapsed().as_nanos() as f64 / f64::from(N)
}

fn read_rows(path: &Path) -> Vec<Row> {
    std::fs::read_to_string(path)
        .unwrap_or_default()
        .lines()
        .filter_map(|l| serde_json::from_str(l).ok())
        .collect()
}

fn write_profile(out: &mut String, row: &Row) {
    let _ = writeln!(out, "## {}\n", row.native.model);
    if let Some(t) = &row.native.timing {
        let _ = writeln!(
            out,
            "{} go steps in {:.3} s (median, unprofiled).\n",
            t.steps,
            t.median().unwrap_or(0.0)
        );
    }
    if !row.native.samples.is_empty() {
        let _ = writeln!(out, "| Function (sampled) | Share |\n| :--- | ---: |");
        for (name, share) in &row.native.samples {
            let _ = writeln!(
                out,
                "| `{}` | {:.1}% |",
                name.replace('|', "\\|"),
                share * 100.0
            );
        }
        let _ = writeln!(out);
    }
    if let Some(n) = row.native.allocations_per_step {
        let _ = writeln!(out, "{n:.0} allocations a go step.\n");
    }
    if row.native.profile.is_empty() {
        let _ = writeln!(
            out,
            "No profile: {}\n",
            row.native.error.as_deref().unwrap_or("nothing ran")
        );
        return;
    }
    let _ = writeln!(
        out,
        "| Primitive or procedure | Calls | Own s | Total s |\n| :--- | ---: | ---: | ---: |"
    );
    for l in &row.native.profile {
        let _ = writeln!(
            out,
            "| `{}` | {} | {:.3} | {:.3} |",
            l.name, l.calls, l.own_secs, l.total_secs
        );
    }
    let _ = writeln!(out);
}

/// Times one model on the native engine in a process of its own, within the time limit.
fn child(settings: &Settings, file: &Path, name: &str) -> NativeRun {
    let b = &settings.budget;
    let mut cmd = Command::new(&settings.exe);
    cmd.arg("--one")
        .arg(file)
        .args(["--name", name])
        .args(["--budget", &b.seconds.to_string()])
        .args(["--max-steps", &b.max_steps.to_string()])
        .args(["--repetitions", &b.repetitions.to_string()]);
    if let Some(table) = &settings.table {
        cmd.arg("--table").arg(table);
    }
    if settings.profile {
        cmd.arg("--profile");
    }
    if settings.sample {
        cmd.arg("--sample");
    }
    cmd.stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    let failed = |verdict: Verdict, stage: Option<String>, error: String| NativeRun {
        model: name.into(),
        verdict,
        stage,
        error: Some(error),
        startup: false,
        setup: None,
        until_stopped: None,
        go: None,
        clock_driven: false,
        hubnet: false,
        timing: None,
        profile: Vec::new(),
        allocations_per_step: None,
        samples: Vec::new(),
    };
    let start = Instant::now();
    let mut proc = match cmd.spawn() {
        Ok(p) => p,
        Err(e) => return failed(Verdict::Crash, None, format!("cannot start: {e}")),
    };
    let lines: Arc<Mutex<Vec<String>>> = Arc::default();
    let stdout = proc.stdout.take().expect("piped");
    let reader = {
        let lines = Arc::clone(&lines);
        std::thread::spawn(move || {
            for line in BufReader::new(stdout).lines().map_while(Result::ok) {
                lines.lock().unwrap().push(line);
            }
        })
    };
    let stderr = proc.stderr.take().expect("piped");
    let err_reader = std::thread::spawn(move || {
        let mut tail = VecDeque::new();
        for line in BufReader::new(stderr).lines().map_while(Result::ok) {
            if tail.len() == 8 {
                tail.pop_front();
            }
            tail.push_back(line);
        }
        tail.into_iter().collect::<Vec<_>>().join(" ")
    });
    let deadline = start + settings.timeout;
    let status = loop {
        match proc.try_wait() {
            Ok(Some(status)) => break Some(status),
            Ok(None) if Instant::now() >= deadline => {
                let _ = proc.kill();
                let _ = proc.wait();
                break None;
            }
            Ok(None) => std::thread::sleep(Duration::from_millis(20)),
            Err(_) => break None,
        }
    };
    let _ = reader.join();
    let stderr_tail = err_reader.join().unwrap_or_default();
    let lines = std::mem::take(&mut *lines.lock().unwrap());
    if let Some(result) = lines.iter().rev().find_map(|l| l.strip_prefix("result "))
        && let Ok(run) = serde_json::from_str::<NativeRun>(result)
    {
        return run;
    }
    let last_stage = lines
        .iter()
        .rev()
        .find_map(|l| l.strip_prefix("stage "))
        .map(str::to_owned);
    match status {
        None => failed(
            Verdict::Timeout,
            last_stage,
            format!("stopped after {} seconds", settings.timeout.as_secs()),
        ),
        Some(s) => failed(
            Verdict::Crash,
            last_stage,
            format!("the process ended ({s}): {stderr_tail}"),
        ),
    }
}

/// The processor and how many threads it runs, as Windows names them.
fn pc() -> String {
    let cpu = std::env::var("PROCESSOR_IDENTIFIER").unwrap_or_else(|_| "an unnamed PC".into());
    match std::env::var("NUMBER_OF_PROCESSORS") {
        Ok(n) => format!("{cpu}, {n} logical processors"),
        Err(_) => cpu,
    }
}

/// Today's date as YYYY-MM-DD, in UTC, without a date library.
fn today() -> String {
    let secs = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0);
    let days = (secs / 86_400) as i64;
    // Civil-from-days (Howard Hinnant's algorithm).
    let z = days + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z - era * 146_097;
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let y = yoe + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    format!("{}-{m:02}-{d:02}", if m <= 2 { y + 1 } else { y })
}

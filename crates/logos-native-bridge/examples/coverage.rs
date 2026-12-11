//! The Models Library sweep on the native engine (`docs/native-coverage.md`). Run it with
//! `cargo xtask native-coverage`, which builds this in release mode:
//!
//! ```text
//! coverage [--models DIR] [--out FILE] [--json FILE] [--jobs N]
//!          [--timeout SECONDS] [--iterations N] [--only TEXT]...
//! ```
//!
//! Without `--models` it sweeps the Models Library of the NetLogo 7.0.4 install. When NetLogo
//! and the bridge jar are found, the primitive table is NetLogo's own with every bundled
//! extension's primitives, asked from NetLogo through the bridge and kept in a temporary file
//! (NetLogo's table stays out of the repository); otherwise it is Logos's own,
//! which has no extensions. A library model whose file has the hash of a conformance model
//! (`corpus/conformance.toml`) is labeled Verified (`logos_native_bridge::label`).
//! `--only` keeps the models whose path contains the text.
//!
//! `--one FILE --name NAME [--table FILE] --iterations N` runs one model and prints `stage ...`
//! lines and one `result {json}` line; the sweep starts one such process per model.

use std::collections::{BTreeSet, VecDeque};
use std::io::{BufRead, BufReader, Write};
use std::path::{Path, PathBuf};
use std::process::{Command, ExitCode, Stdio};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use logos_native_bridge::coverage::{
    NETLOGO, Outcome, SweepInfo, Verdict, language, netlogo_table, report, run_one,
};
use logos_native_bridge::label::is_verified_file;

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

// ------------------------------------------------------------------------- one model

fn one(args: &[String]) -> Result<(), String> {
    let file = PathBuf::from(value(args, "--one").ok_or("--one needs a file")?);
    let name = value(args, "--name").unwrap_or("model").to_owned();
    let iterations: u32 = value(args, "--iterations")
        .unwrap_or("100")
        .parse()
        .map_err(|_| "--iterations needs a number")?;
    let (language, known) = language(value(args, "--table").map(Path::new))?;
    // The interpreter recurses as NetLogo's procedures do; models run on a large stack, as in
    // the engine's own tests.
    let outcome = std::thread::Builder::new()
        .stack_size(512 << 20)
        .spawn(move || {
            let mut stage = |s: &str| {
                let mut out = std::io::stdout().lock();
                let _ = writeln!(out, "stage {s}");
                let _ = out.flush();
            };
            run_one(&language, &file, name, iterations, &known, &mut stage)
        })
        .map_err(|e| e.to_string())?
        .join()
        .map_err(|_| "the model's thread panicked".to_owned())?;
    let line = serde_json::to_string(&outcome).map_err(|e| e.to_string())?;
    println!("result {line}");
    Ok(())
}

// ------------------------------------------------------------------------- the sweep

struct Settings {
    exe: PathBuf,
    table: Option<PathBuf>,
    iterations: u32,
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
    let iterations: u32 = value(args, "--iterations")
        .unwrap_or("100")
        .parse()
        .map_err(|_| "--iterations needs a number")?;
    let timeout_secs: u64 = value(args, "--timeout")
        .unwrap_or("60")
        .parse()
        .map_err(|_| "--timeout needs a number of seconds")?;
    let jobs: usize = match value(args, "--jobs") {
        Some(n) => n.parse().map_err(|_| "--jobs needs a number")?,
        None => std::thread::available_parallelism()
            .map(|n| (n.get() / 2).clamp(1, 8))
            .unwrap_or(2),
    };
    let only = values(args, "--only");

    let mut files = Vec::new();
    collect(&models, &mut files);
    files.retain(|f| {
        let name = relative(&models, f);
        only.is_empty() || only.iter().any(|o| name.contains(o))
    });
    files.sort();
    let verified: BTreeSet<String> = files
        .iter()
        .filter(|f| is_verified_file(f))
        .map(|f| relative(&models, f))
        .collect();
    eprintln!("{} models in {}", files.len(), models.display());

    let table_file =
        std::env::temp_dir().join(format!("logos-native-coverage-{}.json", std::process::id()));
    let table_note = match home
        .as_ref()
        .and_then(|h| netlogo_table(h, &table_file).ok())
    {
        Some(note) => {
            eprintln!("{note}");
            Some(note)
        }
        None => None,
    };
    let settings = Arc::new(Settings {
        exe: std::env::current_exe().map_err(|e| e.to_string())?,
        table: table_note.as_ref().map(|_| table_file.clone()),
        iterations,
        timeout: Duration::from_secs(timeout_secs),
    });

    let queue: Arc<Mutex<VecDeque<PathBuf>>> = Arc::new(Mutex::new(files.into()));
    let total = queue.lock().unwrap().len();
    let results: Arc<Mutex<Vec<Outcome>>> = Arc::default();
    let workers: Vec<_> = (0..jobs)
        .map(|_| {
            let queue = Arc::clone(&queue);
            let results = Arc::clone(&results);
            let settings = Arc::clone(&settings);
            let models = models.clone();
            std::thread::spawn(move || {
                loop {
                    let Some(file) = queue.lock().unwrap().pop_front() else {
                        break;
                    };
                    let name = relative(&models, &file);
                    let outcome = child(&settings, &file, &name);
                    let mut results = results.lock().unwrap();
                    results.push(outcome.clone());
                    eprintln!(
                        "[{}/{total}] {name}: {} ({:.1} s)",
                        results.len(),
                        outcome.verdict.describe(),
                        outcome.millis as f64 / 1000.0
                    );
                }
            })
        })
        .collect();
    for w in workers {
        let _ = w.join();
    }
    let _ = std::fs::remove_file(&table_file);
    let outcomes = std::mem::take(&mut *results.lock().unwrap());

    let info = SweepInfo {
        models: format!("NetLogo {NETLOGO}'s Models Library (`models` in the install)"),
        table: table_note.unwrap_or_else(|| {
            "Logos's own (no extensions), since NetLogo or the bridge jar was not found"
                .into()
        }),
        iterations,
        timeout_secs,
        date: today(),
        command: "cargo xtask native-coverage".into(),
    };
    let mut text = report(&outcomes, &info, &verified);
    match value(args, "--out") {
        Some(out) => {
            // The speed table (`examples/speed.rs`) keeps its place in the file.
            if let Some(speed) = std::fs::read_to_string(out)
                .ok()
                .as_deref()
                .and_then(logos_native_bridge::speed::section)
            {
                text = logos_native_bridge::speed::splice(&text, speed);
            }
            std::fs::write(out, &text).map_err(|e| e.to_string())?;
            eprintln!("wrote {out}");
        }
        None => print!("{text}"),
    }
    if let Some(json_out) = value(args, "--json") {
        let json = serde_json::to_string_pretty(&outcomes).map_err(|e| e.to_string())?;
        std::fs::write(json_out, json).map_err(|e| e.to_string())?;
    }
    Ok(())
}

fn collect(dir: &Path, out: &mut Vec<PathBuf>) {
    let Ok(entries) = std::fs::read_dir(dir) else {
        return;
    };
    for entry in entries.flatten() {
        let path = entry.path();
        if path.is_dir() {
            collect(&path, out);
        } else if path.extension().is_some_and(|e| e == "nlogox") {
            out.push(path);
        }
    }
}

fn relative(root: &Path, file: &Path) -> String {
    file.strip_prefix(root)
        .unwrap_or(file)
        .components()
        .map(|c| c.as_os_str().to_string_lossy().into_owned())
        .collect::<Vec<_>>()
        .join("/")
}

/// Runs one model in a process of its own, within the time limit.
fn child(settings: &Settings, file: &Path, name: &str) -> Outcome {
    let start = Instant::now();
    let mut cmd = Command::new(&settings.exe);
    cmd.arg("--one")
        .arg(file)
        .args(["--name", name])
        .args(["--iterations", &settings.iterations.to_string()]);
    if let Some(table) = &settings.table {
        cmd.arg("--table").arg(table);
    }
    cmd.stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    let mut proc = match cmd.spawn() {
        Ok(p) => p,
        Err(e) => {
            let mut o = Outcome::new(name.into(), Verdict::Crash);
            o.error = Some(format!("cannot start: {e}"));
            return o;
        }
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
        && let Ok(outcome) = serde_json::from_str::<Outcome>(result)
    {
        return outcome;
    }
    let last_stage = lines
        .iter()
        .rev()
        .find_map(|l| l.strip_prefix("stage "))
        .map(str::to_owned);
    let mut o = Outcome::new(
        name.into(),
        if status.is_none() {
            Verdict::Timeout
        } else {
            Verdict::Crash
        },
    );
    o.stage = last_stage;
    o.millis = start.elapsed().as_millis() as u64;
    o.error = Some(match status {
        None => format!("stopped after {} seconds", settings.timeout.as_secs()),
        Some(s) => format!("the process ended ({s}): {stderr_tail}"),
    });
    o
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

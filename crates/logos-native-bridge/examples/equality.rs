//! The equality sweep: whether the native engine leaves exactly the world NetLogo 7.0.4
//! leaves, model by model, from the same model, seed and steps.
//!
//! ```text
//! equality --out DIR [--models DIR] [--only TEXT]... [--every K] [--steps N] [--seconds S]
//!          [--netlogo-seconds S] [--also MODE] [--twice K] [--worlds EXE] [--timeout S]
//!          [--dump-step K] [--commit TEXT] [--resume]
//! ```
//!
//! Each model of the library (the NetLogo 7.0.4 install's `models`, or `--models`) is run by
//! the `worlds` example (`--worlds`, else the one beside this program) on the native engine as
//! the app ships it (nothing set: the closures, and machine code where it is on by default),
//! and in `--also` MODE too (`tree`, `closures`, `jit`, `jit-at-once`), each in a process of
//! its own: setup, then go up to N steps (100) or S seconds (20). NetLogo then opens it
//! through the bridge, presses what the native engine pressed and exports its world after
//! setup and after each step, for at most `--netlogo-seconds` (60) of steps; every world is
//! compared with the native engine's at the same step (`logos_native_bridge::equality`).
//!
//! A model is identical through the steps both made, differs first at a step K (both worlds
//! at K are written to `DIR/dumps` and the first differing section and line are named; a
//! difference only in how numbers are written, or only in the drawing, is named as such and
//! the rest is still compared through every step), is
//! not repeatable on NetLogo itself (its own second run differs: every difference is checked
//! so, and every `--twice` Kth compared model is run twice in NetLogo whatever it gave), or is
//! not compared, with the reason. `DIR` gets `results.tsv` (a line a model and way),
//! `results.jsonl` (the same, for `--resume`), `summary.md`, `runs/` (the native records) and
//! `dumps/`. `--dump-step K` also writes both worlds at step K of every model compared, as
//! written (only the date line left out), to see the comparison at work on worlds that are the
//! same. It ends with 1 when a world differs, and 2 when no model was compared.

use std::collections::BTreeSet;
use std::fmt::Write as _;
use std::io::Write as _;
use std::path::{Path, PathBuf};
use std::process::{Command, ExitCode, Stdio};
use std::time::{Duration, Instant};

use logos_bridge_client::Bridge;
use logos_native_bridge::coverage::{NETLOGO, netlogo_table};
use logos_native_bridge::equality::{
    Difference, Hashes, NORMALIZATIONS, NetLogoEnd, NetLogoRun, Pressed, first_difference,
    netlogo_worlds, without_date,
};
use logos_native_bridge::speed::{bridge_alive, library_models, relative, spawn_bridge};
use serde::{Deserialize, Serialize};

fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();
    match sweep(&args) {
        Ok(code) => ExitCode::from(code),
        Err(e) => {
            eprintln!("error: {e}");
            ExitCode::from(3)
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

fn number<T: std::str::FromStr>(args: &[String], name: &str, default: T) -> Result<T, String> {
    match value(args, name) {
        Some(v) => v.parse().map_err(|_| format!("{name} needs a number")),
        None => Ok(default),
    }
}

/// The ways the native engine can run, as the environment says (`compare.py`'s ways): what a
/// way sets after the engine's own variables are cleared.
fn way_env(way: &str) -> Option<&'static [(&'static str, &'static str)]> {
    Some(match way {
        // Nothing set: the closures, and machine code where it is on by default, as the app.
        "shipped" => &[],
        "tree" => &[("LOGOS_NATIVE_CLOSURES", "0")],
        "closures" => &[("LOGOS_NATIVE_CLOSURES", "1"), ("LOGOS_JIT", "0")],
        "jit" => &[("LOGOS_NATIVE_CLOSURES", "1"), ("LOGOS_JIT", "1")],
        "jit-at-once" => &[
            ("LOGOS_NATIVE_CLOSURES", "1"),
            ("LOGOS_JIT", "1"),
            ("LOGOS_JIT_WARM", "0"),
            ("LOGOS_JIT_SYNC", "1"),
        ],
        _ => return None,
    })
}

struct Settings {
    worlds: PathBuf,
    table: Option<PathBuf>,
    out: PathBuf,
    steps: u32,
    seconds: f64,
    netlogo_limit: Duration,
    timeout: Duration,
    dump_step: Option<u32>,
}

/// A native run's record (`worlds --out`).
#[derive(Default)]
struct Record {
    pressed: Option<Pressed>,
    missing: Option<String>,
    hashes: Vec<Hashes>,
    end: String,
    /// Why there is no record: the process failed or took too long.
    failed: Option<String>,
    seconds: f64,
}

impl Record {
    fn steps(&self) -> u32 {
        self.hashes.len().saturating_sub(1) as u32
    }
}

/// Runs the `worlds` example on one model, one way.
#[allow(clippy::too_many_arguments)]
fn native(
    s: &Settings,
    file: &Path,
    name: &str,
    way: &str,
    tag: &str,
    steps: u32,
    seconds: f64,
    full: Option<u32>,
) -> (Record, PathBuf) {
    let path = s.out.join("runs").join(format!("{tag}-{way}.txt"));
    let world = PathBuf::from(format!("{}.world", path.display()));
    let _ = std::fs::remove_file(&path);
    let _ = std::fs::remove_file(&world);
    let mut cmd = Command::new(&s.worlds);
    cmd.arg("--one")
        .arg(file)
        .args(["--name", name])
        .arg("--out")
        .arg(&path)
        .args(["--steps", &steps.to_string()])
        .args(["--seconds", &seconds.to_string()]);
    if let Some(t) = &s.table {
        cmd.arg("--table").arg(t);
    }
    if let Some(k) = full {
        cmd.args(["--full", &k.to_string()]);
    }
    for (k, _) in std::env::vars() {
        if k.starts_with("LOGOS_JIT") || k == "LOGOS_NATIVE_CLOSURES" {
            cmd.env_remove(k);
        }
    }
    for (k, v) in way_env(way).unwrap_or(&[]) {
        cmd.env(k, v);
    }
    cmd.env("LOGOS_HUBNET_ADDRESS", "127.0.0.1");
    let err = std::fs::File::create(path.with_extension("err"))
        .map(Stdio::from)
        .unwrap_or_else(|_| Stdio::null());
    cmd.stdin(Stdio::null()).stdout(Stdio::null()).stderr(err);
    let start = Instant::now();
    let mut rec = Record::default();
    let status = match cmd.spawn() {
        Err(e) => {
            rec.failed = Some(format!("cannot start the worlds tool: {e}"));
            return (rec, world);
        }
        Ok(mut child) => loop {
            match child.try_wait() {
                Ok(Some(status)) => break Some(status),
                Ok(None) if start.elapsed() >= s.timeout => {
                    let _ = child.kill();
                    let _ = child.wait();
                    break None;
                }
                Ok(None) => std::thread::sleep(Duration::from_millis(20)),
                Err(_) => break None,
            }
        },
    };
    rec.seconds = start.elapsed().as_secs_f64();
    match status {
        None => {
            rec.failed = Some(format!("no end within {} s", s.timeout.as_secs()));
            return (rec, world);
        }
        Some(st) if !st.success() => {
            let tail = std::fs::read_to_string(path.with_extension("err")).unwrap_or_default();
            let last = tail.lines().last().unwrap_or("?").to_owned();
            rec.failed = Some(format!("the worlds tool ended ({st}): {}", cut(&last, 200)));
            return (rec, world);
        }
        Some(_) => {}
    }
    let text = std::fs::read_to_string(&path).unwrap_or_default();
    for line in text.lines() {
        let (word, rest) = line.split_once(' ').unwrap_or((line, ""));
        match word {
            "pressed" => rec.pressed = serde_json::from_str(rest).ok(),
            "missing" => rec.missing = Some(rest.to_owned()),
            "end" => rec.end = rest.to_owned(),
            w if w == "setup" || w.bytes().all(|b| b.is_ascii_digit()) => {
                if let Some(h) = Hashes::parse(rest) {
                    rec.hashes.push(h);
                }
            }
            _ => {}
        }
    }
    if rec.end.is_empty() {
        rec.failed = Some("the record has no end".into());
    }
    (rec, world)
}

fn cut(text: &str, n: usize) -> String {
    let one = text.replace(['\n', '\r', '\t'], " ");
    if one.chars().count() <= n {
        one
    } else {
        one.chars().take(n).collect::<String>() + "…"
    }
}

/// One model's result for one way.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
struct Line {
    model: String,
    way: String,
    /// `IDENTICAL`, `DIFFERS`, `NOT-REPEATABLE` (on NetLogo) or `NOT-COMPARED`.
    verdict: String,
    /// The steps both engines made and whose worlds were compared (0 is setup alone).
    steps: u32,
    /// The first step whose world differs.
    step: Option<u32>,
    section: String,
    line: usize,
    /// What differs, or why it wasn't compared, or how the steps ended.
    detail: String,
    /// NetLogo's second run, where there was one.
    netlogo_repeat: String,
    native_seconds: f64,
    netlogo_seconds: f64,
    /// Where the drawing differs: the share of its pixels that do, at the first step it does.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    drawing_share: Option<f64>,
}

impl Line {
    fn new(model: &str, way: &str, verdict: &str, detail: String) -> Line {
        Line {
            model: model.into(),
            way: way.into(),
            verdict: verdict.into(),
            steps: 0,
            step: None,
            section: String::new(),
            line: 0,
            detail,
            netlogo_repeat: String::new(),
            native_seconds: 0.0,
            netlogo_seconds: 0.0,
            drawing_share: None,
        }
    }
}

fn sweep(args: &[String]) -> Result<u8, String> {
    let home = logos_bridge_client::find_netlogo_home(NETLOGO);
    let models = match value(args, "--models") {
        Some(dir) => PathBuf::from(dir),
        None => home
            .as_ref()
            .map(|h| h.join("models"))
            .ok_or("NetLogo 7.0.4 was not found; name a folder with --models")?,
    };
    let home = home.ok_or("NetLogo 7.0.4 was not found")?;
    let out = PathBuf::from(value(args, "--out").ok_or("--out needs a folder")?);
    for dir in ["runs", "dumps", "scratch"] {
        std::fs::create_dir_all(out.join(dir)).map_err(|e| e.to_string())?;
    }
    let worlds = match value(args, "--worlds") {
        Some(w) => PathBuf::from(w),
        None => {
            let me = std::env::current_exe().map_err(|e| e.to_string())?;
            me.with_file_name(format!("worlds{}", std::env::consts::EXE_SUFFIX))
        }
    };
    if !worlds.exists() {
        return Err(format!("no worlds tool at {}", worlds.display()));
    }
    let also: Vec<String> = values(args, "--also")
        .into_iter()
        .map(str::to_owned)
        .collect();
    for a in &also {
        if way_env(a).is_none() {
            return Err(format!(
                "--also {a}: the ways are tree, closures, jit and jit-at-once"
            ));
        }
    }
    let mut ways = vec!["shipped".to_owned()];
    ways.extend(also);
    let every: usize = number(args, "--every", 1)?;
    let twice: usize = number(args, "--twice", 10)?;
    let only = values(args, "--only");
    let mut files = library_models(&models);
    files.retain(|f| {
        let name = relative(&models, f);
        only.is_empty() || only.iter().any(|o| name.contains(o))
    });
    let files: Vec<(usize, PathBuf)> = files
        .into_iter()
        .enumerate()
        .filter(|(i, _)| i % every.max(1) == 0)
        .collect();

    let table_file = out.join("table.json");
    let table = if table_file.exists() {
        Some(table_file)
    } else {
        match netlogo_table(&home, &table_file) {
            Ok(_) => Some(table_file),
            Err(e) => {
                eprintln!("NetLogo's primitive table couldn't be made ({e})");
                None
            }
        }
    };
    let settings = Settings {
        worlds,
        table,
        out: out.clone(),
        steps: number(args, "--steps", 100)?,
        seconds: number(args, "--seconds", 20.0)?,
        netlogo_limit: Duration::from_secs_f64(number(args, "--netlogo-seconds", 60.0)?),
        timeout: Duration::from_secs(number(args, "--timeout", 300)?),
        dump_step: value(args, "--dump-step")
            .map(|k| k.parse().map_err(|_| "--dump-step needs a step"))
            .transpose()?,
    };

    // Lines already written by a run that stopped.
    let jsonl = out.join("results.jsonl");
    let mut lines: Vec<Line> = Vec::new();
    if args.iter().any(|a| a == "--resume") {
        lines = std::fs::read_to_string(&jsonl)
            .unwrap_or_default()
            .lines()
            .filter_map(|l| serde_json::from_str(l).ok())
            .collect();
    } else {
        std::fs::write(&jsonl, "").map_err(|e| e.to_string())?;
    }
    let done: BTreeSet<String> = lines.iter().map(|l| l.model.clone()).collect();
    let started = Instant::now();
    let mut bridge = Some(spawn_bridge(&home)?);
    let mut compared = lines
        .iter()
        .filter(|l| l.way == "shipped" && l.verdict != "NOT-COMPARED")
        .count();
    let total = files.len();
    for (n, (index, file)) in files.iter().enumerate() {
        let name = relative(&models, file);
        if done.contains(&name) {
            continue;
        }
        let t = Instant::now();
        if bridge.as_ref().is_none_or(|b| !bridge_alive(b)) {
            if let Some(old) = bridge.take() {
                let _ = old.close_stdin_and_wait(Duration::from_secs(10));
            }
            bridge = spawn_bridge(&home).ok();
        }
        let Some(b) = bridge.as_ref() else {
            return Err("the bridge to NetLogo can't be started".into());
        };
        let twice_here = twice > 0 && compared % twice == 0;
        let found = one(&settings, b, file, &name, *index, &ways, twice_here);
        if found.first().is_some_and(|l| l.verdict != "NOT-COMPARED") {
            compared += 1;
        }
        let mut f = std::fs::OpenOptions::new()
            .append(true)
            .create(true)
            .open(&jsonl)
            .map_err(|e| e.to_string())?;
        for l in &found {
            let json = serde_json::to_string(l).map_err(|e| e.to_string())?;
            writeln!(f, "{json}").map_err(|e| e.to_string())?;
            eprintln!(
                "[{}/{total}] {name} ({}): {} {} ({:.1} s)",
                n + 1,
                l.way,
                l.verdict,
                cut(&l.detail, 160),
                t.elapsed().as_secs_f64()
            );
        }
        lines.extend(found);
    }
    if let Some(b) = bridge {
        let _ = b.shutdown();
    }
    let _ = std::fs::remove_dir_all(out.join("scratch"));
    let commit = value(args, "--commit").unwrap_or("?");
    let info = format!(
        "commit {commit}; up to {} steps or {} s of native steps, {} s of NetLogo's; {} models in {}",
        settings.steps,
        settings.seconds,
        settings.netlogo_limit.as_secs_f64(),
        total,
        models.display()
    );
    std::fs::write(out.join("results.tsv"), tsv(&lines)).map_err(|e| e.to_string())?;
    std::fs::write(
        out.join("summary.md"),
        summary(&lines, &info, started.elapsed().as_secs_f64()),
    )
    .map_err(|e| e.to_string())?;
    let differs = lines.iter().any(|l| l.verdict == "DIFFERS");
    let any = lines.iter().any(|l| l.verdict != "NOT-COMPARED");
    Ok(if differs {
        1
    } else if !any {
        2
    } else {
        0
    })
}

/// How a native run ended, in the words of its record (`worlds`): stopped at a step, an error
/// at a step, or neither.
fn native_stop(end: &str) -> Option<u32> {
    end.strip_prefix("stopped at step ")
        .and_then(|s| s.trim().parse().ok())
}

fn native_error(end: &str) -> Option<u32> {
    end.strip_prefix("error at step ")
        .and_then(|s| s.split(':').next())
        .and_then(|s| s.trim().parse().ok())
}

/// One way's state while NetLogo's worlds come in: the first step whose world holds a value
/// that differs (the drawing's pixels left out), the first whose numbers are written
/// differently though their values are the same, and the first whose drawing differs.
struct Watch {
    hashes: Vec<Hashes>,
    differs_at: Option<u32>,
    text_at: Option<u32>,
    drawing_at: Option<u32>,
}

/// Models whose go reaches `every`, `timer` or `reset-timer` only where the sweep never goes
/// (read from each model's code and its interface defaults), so the wall clock cannot change
/// what a step does. The comparison itself is unchanged: every world is compared exactly. The
/// sweep presses no mouse and leaves every switch and chooser at its default.
fn clock_dormant(name: &str) -> Option<&'static str> {
    const DORMANT: [(&str, &str); 5] = [
        (
            "Curricular Models/NIELS/Electrostatics.nlogox",
            "go's every is inside if mouse-down?, which is false headless",
        ),
        (
            "Sample Models/Mathematics/Unverified/PANDA BEAR Solo.nlogox",
            "go's every is inside the mouse-down? branch, false headless",
        ),
        (
            "Sample Models/Chemistry & Physics/Sandpile.nlogox",
            "every is only in drop-patch for drop-location mouse-click with mouse-down?; the default is random",
        ),
        (
            "Curricular Models/ProbLab/Histo Blocks.nlogox",
            "every .1 [handle-mouse]: with the mouse up it only sets the same constant texts, so how often it runs changes nothing",
        ),
        (
            "Curricular Models/BEAGLE Evolution/DNA Replication Fork.nlogox",
            "timer feeds time-remaining only when time-limit is not none (default none); final-time only after the divide-the-cell button",
        ),
    ];
    DORMANT
        .iter()
        .find(|(n, _)| *n == name)
        .map(|(_, why)| *why)
}

/// One model, every way.
fn one(
    s: &Settings,
    bridge: &Bridge,
    file: &Path,
    name: &str,
    index: usize,
    ways: &[String],
    twice: bool,
) -> Vec<Line> {
    let tag = format!("{index:04}");
    let mut records = Vec::new();
    for way in ways {
        let (rec, _) = native(s, file, name, way, &tag, s.steps, s.seconds, None);
        records.push(rec);
    }
    let first = &records[0];
    let not = |why: String| {
        ways.iter()
            .zip(&records)
            .map(|(w, r)| {
                let mut l = Line::new(name, w, "NOT-COMPARED", why.clone());
                l.native_seconds = r.seconds;
                l
            })
            .collect::<Vec<_>>()
    };
    if let Some(f) = &first.failed {
        return not(format!("native error: {f}"));
    }
    if let Some(m) = &first.missing {
        return not(format!("missing on the native engine: {m}"));
    }
    if first.end.starts_with("not opened") {
        return not(format!("native error: {}", first.end));
    }
    let Some(pressed) = first.pressed.clone() else {
        return not("native error: no buttons in the record".into());
    };
    if pressed.hubnet {
        return not("HubNet: go waits for clients".into());
    }
    if pressed.clock_driven && clock_dormant(name).is_none() {
        return not("clock-driven: go reaches every, timer or reset-timer".into());
    }
    if first.end.starts_with("setup failed") {
        return not(format!("native error: {}", first.end));
    }
    if first.end.starts_with("parallel") {
        return not(format!("native error: {}", first.end));
    }
    // A model with no go button is compared after setup alone.
    let mut pressed = pressed;
    let no_go = pressed.go.is_none();
    if no_go {
        pressed.go = Some("stop".into());
    }
    let steps = if no_go { 0 } else { first.steps() };
    let mut watches: Vec<Watch> = records
        .iter()
        .map(|r| Watch {
            hashes: r.hashes.clone(),
            differs_at: None,
            text_at: None,
            drawing_at: None,
        })
        .collect();
    let dumps = s.out.join("dumps");
    let slug: String = name
        .rsplit('/')
        .next()
        .unwrap_or(name)
        .trim_end_matches(".nlogox")
        .chars()
        .map(|c| if c.is_alphanumeric() { c } else { '-' })
        .collect();
    let scratch = s.out.join("scratch");
    let asked = |k: u32| dumps.join(format!("{tag}-{slug}-step{k}.netlogo.csv"));
    let mut each = |step: u32, h: Hashes, text: &str| -> bool {
        if s.dump_step == Some(step) {
            let _ = std::fs::write(asked(step), without_date(text));
        }
        for (w, way) in watches.iter_mut().zip(ways) {
            if w.differs_at.is_some() {
                continue;
            }
            let Some(mine) = w.hashes.get(step as usize) else {
                continue;
            };
            let path = dumps.join(format!("{tag}-{slug}-{way}-step{step}.netlogo.csv"));
            if mine.values != h.values {
                w.differs_at = Some(step);
                let _ = std::fs::write(path, without_date(text));
            } else if mine.state != h.state {
                if w.text_at.is_none() {
                    w.text_at = Some(step);
                    let _ = std::fs::write(path, without_date(text));
                }
            } else if mine.whole != h.whole && w.drawing_at.is_none() {
                w.drawing_at = Some(step);
                let _ = std::fs::write(path, without_date(text));
            }
        }
        // On while a way that hasn't differed has steps still to compare.
        watches
            .iter()
            .any(|w| w.differs_at.is_none() && (step as usize) + 1 < w.hashes.len())
    };
    let ran = netlogo_worlds(
        bridge,
        file,
        &pressed,
        steps,
        s.netlogo_limit,
        &scratch,
        &mut each,
    );
    let netlogo = match ran {
        Ok(r) => r,
        Err(e) => return not(format!("NetLogo failed: {}", cut(&e, 300))),
    };
    // NetLogo's second run: on every `--twice` model, and wherever a way differs.
    let any_differs = watches
        .iter()
        .any(|w| w.differs_at.is_some() || w.text_at.is_some() || w.drawing_at.is_some());
    let again = (twice || any_differs).then(|| {
        let upto = watches
            .iter()
            .flat_map(|w| [w.differs_at, w.text_at, w.drawing_at])
            .flatten()
            .max()
            .unwrap_or_else(|| netlogo.hashes.len().saturating_sub(1) as u32);
        let mut keep = |step: u32, _: Hashes, _: &str| step < upto;
        netlogo_worlds(
            bridge,
            file,
            &pressed,
            upto,
            s.netlogo_limit * 2,
            &scratch,
            &mut keep,
        )
    });
    let repeat = match &again {
        None => (String::new(), None),
        Some(Err(e)) => (format!("second run failed: {}", cut(e, 120)), None),
        Some(Ok(r)) => {
            let own = r
                .hashes
                .iter()
                .zip(&netlogo.hashes)
                .position(|(a, b)| a != b);
            match own {
                Some(j) => (format!("differs at step {j}"), Some(j as u32)),
                None => (format!("same through step {}", r.hashes.len() - 1), None),
            }
        }
    };
    if let Some(k) = s.dump_step
        && asked(k).exists()
    {
        let (_, world) = native(
            s,
            file,
            name,
            "shipped",
            &format!("{tag}-dump"),
            k,
            1e9,
            Some(k),
        );
        let _ = std::fs::rename(
            &world,
            dumps.join(format!("{tag}-{slug}-step{k}.native.csv")),
        );
    }
    let mut out = Vec::new();
    for ((way, rec), w) in ways.iter().zip(&records).zip(&watches) {
        let mut l = judge(name, way, rec, w, &netlogo, &repeat, no_go);
        // Every value the same through every step, but numbers written differently or the
        // drawing not the same: a difference of its own, which doesn't hide the rest.
        let lesser = match (w.text_at, w.drawing_at) {
            (Some(t), d) => Some((
                t,
                format!(
                    "only how numbers are written differs, first at step {t}{}; every value is the same {}",
                    d.map(|d| format!(" (and the drawing, first at step {d})"))
                        .unwrap_or_default(),
                    l.detail
                ),
            )),
            (None, Some(d)) => Some((
                d,
                format!(
                    "only the drawing differs, first at step {d}; the rest of the world is identical {}",
                    l.detail
                ),
            )),
            (None, None) => None,
        };
        if l.verdict == "IDENTICAL"
            && let Some((d, detail)) = lesser
        {
            l.detail = detail;
            l.step = Some(d);
            l.verdict = match repeat.1 {
                Some(j) if j <= d => {
                    l.detail = format!(
                        "NetLogo's own second run differs from its first at step {j}; {}",
                        l.detail
                    );
                    "NOT-REPEATABLE".into()
                }
                _ => "DIFFERS".into(),
            };
        }
        l.native_seconds = rec.seconds;
        l.netlogo_seconds = netlogo.seconds;
        l.netlogo_repeat = repeat.0.clone();
        let nl_dump = |k: u32| dumps.join(format!("{tag}-{slug}-{way}-step{k}.netlogo.csv"));
        if l.verdict == "DIFFERS"
            && let Some(k) = l.step
            && nl_dump(k).exists()
        {
            // Both worlds at K, and where they differ.
            let (again, world) =
                native(s, file, name, way, &format!("{tag}-full"), k, 1e9, Some(k));
            let nl = nl_dump(k);
            let nat = dumps.join(format!("{tag}-{slug}-{way}-step{k}.native.csv"));
            let native_text = std::fs::read_to_string(&world).unwrap_or_default();
            let _ = std::fs::write(&nat, &native_text);
            let _ = std::fs::remove_file(&world);
            if again.hashes.get(k as usize) != rec.hashes.get(k as usize) {
                l.detail = format!(
                    "{}; the native engine's second run differs from its first at step {k}",
                    l.detail
                );
            }
            match std::fs::read_to_string(&nl)
                .ok()
                .and_then(|t| first_difference(&t, &native_text))
            {
                Some(Difference {
                    section,
                    line,
                    detail,
                    drawing_only,
                }) => {
                    l.section = section;
                    l.line = line;
                    if self::drawing_only(&l) {
                        l.drawing_share = drawing_only;
                    }
                    l.detail = match drawing_only {
                        // Pen lines drawn a few pixels
                        // differently are a known visual quirk with no effect on any number,
                        // so the world's state is what is judged. A drawing that differs more
                        // than the quirk does stays a difference, to be looked at.
                        Some(share) if self::drawing_only(&l) && share <= PEN_QUIRK => {
                            l.verdict = "IDENTICAL-WORLD-STATE".into();
                            format!(
                                "identical in world state; the drawing differs by the known pen-line quirk, {:.3}% of its pixels at step {k}; {}",
                                share * 100.0,
                                l.detail
                            )
                        }
                        Some(share) if self::drawing_only(&l) => format!(
                            "{}; at step {k}, {:.3}% of its pixels differ, more than the known pen-line quirk ({}% at most)",
                            l.detail,
                            share * 100.0,
                            PEN_QUIRK * 100.0
                        ),
                        Some(share) => format!(
                            "only the drawing differs: {:.3}% of its pixels; {detail}",
                            share * 100.0
                        ),
                        None if text_only(&l) => format!("{}; at step {k}: {detail}", l.detail),
                        None => detail,
                    };
                }
                None if l.section.is_empty() => {
                    l.detail = format!(
                        "{} (the worlds written out at step {k} are the same)",
                        l.detail
                    );
                }
                None => {}
            }
        }
        out.push(l);
    }
    out
}

/// One way's verdict from the hashes and how each side's steps ended.
fn judge(
    name: &str,
    way: &str,
    rec: &Record,
    w: &Watch,
    netlogo: &NetLogoRun,
    repeat: &(String, Option<u32>),
    no_go: bool,
) -> Line {
    let made = netlogo.hashes.len().saturating_sub(1) as u32;
    let mine = rec.steps();
    if let Some(f) = &rec.failed {
        return Line::new(name, way, "NOT-COMPARED", format!("native error: {f}"));
    }
    let differs = |step: u32, detail: String| {
        let mut l = Line::new(name, way, "DIFFERS", detail);
        l.step = Some(step);
        l.steps = step.saturating_sub(1);
        if step == 0 {
            l.steps = 0;
        }
        if let Some(j) = repeat.1
            && j <= step
        {
            l.verdict = "NOT-REPEATABLE".into();
            l.detail = format!(
                "NetLogo's own second run differs from its first at step {j}; {}",
                l.detail
            );
        }
        l
    };
    if let Some(k) = w.differs_at {
        let what = if k == 0 {
            "the world after setup differs".to_owned()
        } else {
            format!("the world after step {k} differs")
        };
        return differs(k, what);
    }
    // Every world both made is the same: then how each side's steps ended.
    let compared = made.min(mine);
    let end_netlogo = &netlogo.end;
    let identical = |detail: String| {
        let mut l = Line::new(name, way, "IDENTICAL", detail);
        l.steps = compared;
        l
    };
    if no_go {
        return identical("no go button: the world after setup".into());
    }
    match end_netlogo {
        // NetLogo run through the bridge has no one to answer a `user-*` dialog, where the
        // native engine answers as the sweep says (`coverage::headless_host`): not compared.
        NetLogoEnd::Error(_, e) if e.contains("headless") => Line::new(
            name,
            way,
            "NOT-COMPARED",
            format!(
                "NetLogo failed: {} (no one to answer a dialog)",
                cut(e, 160)
            ),
        ),
        NetLogoEnd::Error(k, e) => {
            if native_error(&rec.end) == Some(*k) {
                identical(format!(
                    "through {} steps; both stop with an error at step {k}",
                    k - 1
                ))
            } else {
                differs(
                    *k,
                    format!(
                        "NetLogo has an error at step {k} ({}); the native engine {}",
                        cut(e, 120),
                        rec.end
                    ),
                )
            }
        }
        NetLogoEnd::Stopped(k) => {
            if native_stop(&rec.end) == Some(*k) {
                identical(format!(
                    "through {k} steps; both stop themselves at step {k}"
                ))
            } else {
                differs(
                    *k + 1,
                    format!(
                        "NetLogo's go stops itself at step {k}; the native engine's {}",
                        rec.end
                    ),
                )
            }
        }
        NetLogoEnd::Time(k) => identical(format!(
            "through {k} steps (NetLogo's time limit; the native engine made {mine})"
        )),
        NetLogoEnd::Enough(k) => identical(format!("through {k} steps")),
        NetLogoEnd::Limit => {
            if let Some(k) = native_stop(&rec.end)
                && k == made
                && compared == made
            {
                differs(
                    k + 1,
                    format!("the native engine's go stops itself at step {k}; NetLogo's doesn't"),
                )
            } else if let Some(k) = native_error(&rec.end)
                && k <= made
            {
                differs(
                    k,
                    format!(
                        "the native engine has an error at step {k} ({}); NetLogo doesn't",
                        cut(&rec.end, 160)
                    ),
                )
            } else {
                identical(format!("through {compared} steps ({})", rec.end))
            }
        }
    }
}

fn tsv(lines: &[Line]) -> String {
    let mut s = String::from(
        "model\tway\tverdict\tsteps compared\tfirst differing step\tsection\tline\tdetail\tNetLogo's second run\tnative s\tNetLogo s\n",
    );
    for l in lines {
        let _ = writeln!(
            s,
            "{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}\t{:.1}\t{:.1}",
            l.model,
            l.way,
            l.verdict,
            l.steps,
            l.step.map(|k| k.to_string()).unwrap_or_default(),
            l.section,
            if l.line > 0 {
                l.line.to_string()
            } else {
                String::new()
            },
            cut(&l.detail, 600),
            l.netlogo_repeat,
            l.native_seconds,
            l.netlogo_seconds
        );
    }
    s
}

/// The most of a drawing's pixels the known pen-line quirk changes: native pen lines may be
/// rasterized a few pixels differently from Java2D's (docs/equality-sweep.md). Across the
/// library pen-line drawings differed by 0.6% at most; drawings that differed
/// more (stamps, imported pictures) are left as differences to look at.
const PEN_QUIRK: f64 = 0.01;

/// Whether a difference is in the drawing's pixels alone (a larger one than the known
/// quirk; the quirk itself is `IDENTICAL-WORLD-STATE`).
fn drawing_only(l: &Line) -> bool {
    l.detail.starts_with("only the drawing differs")
}

/// Whether a difference is in how numbers are written alone, every value the same.
fn text_only(l: &Line) -> bool {
    l.detail.starts_with("only how numbers are written differs")
}

fn summary(lines: &[Line], info: &str, seconds: f64) -> String {
    let mut s = String::from("# Equality with NetLogo 7.0.4\n\n");
    let _ = writeln!(s, "{info}; {:.0} min in all.\n", seconds / 60.0);
    let ways: BTreeSet<&str> = lines.iter().map(|l| l.way.as_str()).collect();
    let _ = writeln!(
        s,
        "| Way | Identical | Identical in world state (known pen-line quirk) | Differs | of which only how numbers are written | of which only the drawing, more than the quirk | Not repeatable on NetLogo | Not compared |"
    );
    let _ = writeln!(
        s,
        "| :--- | ---: | ---: | ---: | ---: | ---: | ---: | ---: |"
    );
    for way in &ways {
        let count = |v: &str| {
            lines
                .iter()
                .filter(|l| l.way == *way && l.verdict == v)
                .count()
        };
        let drawing = lines
            .iter()
            .filter(|l| l.way == *way && l.verdict == "DIFFERS" && drawing_only(l))
            .count();
        let text = lines
            .iter()
            .filter(|l| l.way == *way && l.verdict == "DIFFERS" && text_only(l))
            .count();
        let _ = writeln!(
            s,
            "| {way} | {} | {} | {} | {text} | {drawing} | {} | {} |",
            count("IDENTICAL"),
            count("IDENTICAL-WORLD-STATE"),
            count("DIFFERS"),
            count("NOT-REPEATABLE"),
            count("NOT-COMPARED")
        );
    }
    let _ = writeln!(s, "\n## What is not compared in a world file\n");
    for (what, why) in NORMALIZATIONS {
        let _ = writeln!(s, "- **{what}:** {why}.\n");
    }
    let _ = writeln!(s, "## Worlds that differ\n");
    let mut any = false;
    for l in lines.iter().filter(|l| l.verdict == "DIFFERS") {
        any = true;
        let _ = writeln!(
            s,
            "- `{}` ({}), step {}: {}{}\n",
            l.model,
            l.way,
            l.step.map(|k| k.to_string()).unwrap_or_default(),
            if l.section.is_empty() {
                String::new()
            } else {
                format!("{}, line {}: ", l.section, l.line)
            },
            cut(&l.detail, 400)
        );
    }
    if !any {
        let _ = writeln!(s, "None.\n");
    }
    let _ = writeln!(
        s,
        "## Identical in world state: the known pen-line quirk\n\nEvery number is the same through every step compared; the drawing differs by at most {}% of its pixels (pen lines rasterized a few pixels differently from Java2D; no primitive reports a drawing's pixel to a model). Largest first:\n",
        PEN_QUIRK * 100.0
    );
    let mut quirk: Vec<&Line> = lines
        .iter()
        .filter(|l| l.verdict == "IDENTICAL-WORLD-STATE")
        .collect();
    quirk.sort_by(|a, b| {
        b.drawing_share
            .unwrap_or(0.0)
            .total_cmp(&a.drawing_share.unwrap_or(0.0))
    });
    for l in &quirk {
        let _ = writeln!(
            s,
            "- `{}` ({}): {:.3}% of the drawing's pixels, first at step {}\n",
            l.model,
            l.way,
            l.drawing_share.unwrap_or(0.0) * 100.0,
            l.step.map(|k| k.to_string()).unwrap_or_default()
        );
    }
    if quirk.is_empty() {
        let _ = writeln!(s, "None.\n");
    }
    let _ = writeln!(s, "## Not repeatable on NetLogo\n");
    for l in lines.iter().filter(|l| l.verdict == "NOT-REPEATABLE") {
        let _ = writeln!(s, "- `{}` ({}): {}\n", l.model, l.way, cut(&l.detail, 300));
    }
    let _ = writeln!(s, "## Not compared, by reason\n");
    let mut reasons: std::collections::BTreeMap<String, Vec<&str>> = Default::default();
    for l in lines
        .iter()
        .filter(|l| l.verdict == "NOT-COMPARED" && l.way == "shipped")
    {
        let kind = l.detail.split(':').next().unwrap_or("?").to_owned();
        reasons.entry(kind).or_default().push(&l.model);
    }
    for (kind, models) in &reasons {
        let _ = writeln!(
            s,
            "- **{kind}** ({}): {}\n",
            models.len(),
            models.join(", ")
        );
    }
    let _ = writeln!(s, "## Every model\n");
    let _ = writeln!(s, "| Model | Way | Verdict | Steps | Detail |");
    let _ = writeln!(s, "| :--- | :--- | :--- | ---: | :--- |");
    for l in lines {
        let _ = writeln!(
            s,
            "| {} | {} | {} | {} | {} |",
            l.model,
            l.way,
            l.verdict,
            l.steps,
            cut(&l.detail, 200).replace('|', "\\|")
        );
    }
    s
}

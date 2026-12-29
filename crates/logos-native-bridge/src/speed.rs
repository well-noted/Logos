//! The native engine's speed against NetLogo 7.0.4's, model by model (`docs/native-coverage.md`, "Speed against NetLogo"). Each model is set up on both engines as
//! the coverage sweep sets it up ([`crate::coverage::set_up`]: `random-seed 42`, then its setup
//! buttons), then its go button is pressed the same number of times on each: as many times as
//! the native engine presses it within a time budget, fewer when go stops itself, at most a
//! limit. Each engine does setup and those steps several times over, and the report gives the
//! median time of the steps. Opening, compiling, setup and the view are not timed.
//!
//! The native engine runs in a process of its own per model ([`time_native`]), so a model that
//! never ends or overflows the stack is recorded and the sweep goes on. NetLogo runs headless
//! through the bridge, one JVM for the whole sweep ([`time_netlogo`]); each model runs once
//! more first, not timed, so the JVM has compiled the model's code and NetLogo's primitives.
//! NetLogo's time is the bridge's own count of the run (`run.finished`'s `elapsedMillis`, a
//! forever button's run with nothing streamed).

use std::collections::{BTreeMap, BTreeSet};
use std::fmt::Write as _;
use std::path::Path;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::time::{Duration, Instant};

use logos_bridge_client::Bridge;
use logos_bridge_client::protocol::{RunEnd, RunStreams, WorkspaceId};
use logos_engine_native::Model;
use logos_syntax::Language;
use serde::{Deserialize, Serialize};

use crate::coverage::{Outcome, Prepared, SEED, SETUP_PRESSES, Verdict, prepare, set_up};

/// Allocations counted while [`COUNTING`] is set, by a binary whose global allocator adds to
/// it (the speed tool's, with `--profile`): how much a model's go steps allocate.
pub static ALLOCATIONS: AtomicU64 = AtomicU64::new(0);
pub static COUNTING: AtomicBool = AtomicBool::new(false);

/// Set while go steps are being timed, for a sampling profiler watching the model's thread
/// (the speed tool's `--sample`).
pub static SAMPLING: AtomicBool = AtomicBool::new(false);

/// How much each model runs.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Budget {
    /// The native engine's go steps are counted until this many seconds have passed.
    pub seconds: f64,
    /// The most go steps.
    pub max_steps: u32,
    /// How many times each engine does setup and the steps, timed.
    pub repetitions: u32,
}

/// A model whose untimed run takes less than this many seconds is timed more times than the
/// budget says ([`repetitions`]): a run this short is mostly the first steps and the system's
/// noise, and three of them say little.
pub const SHORT_RUN: f64 = 0.1;

/// About how many seconds the timed runs of a short model add up to.
pub const SHORT_RUNS_REACH: f64 = 1.0;

/// The most timed runs a short model gets.
pub const MOST_REPETITIONS: u32 = 30;

/// How many times a model is timed, from how long its untimed run took: the budget's
/// repetitions, or for a run under [`SHORT_RUN`] seconds enough to add up to about
/// [`SHORT_RUNS_REACH`] seconds, at most [`MOST_REPETITIONS`] (never fewer than the budget's).
pub fn repetitions(budget: &Budget, untimed_secs: f64) -> u32 {
    let at_least = budget.repetitions.max(1);
    // Not a number is not short.
    if untimed_secs.is_nan() || untimed_secs >= SHORT_RUN {
        return at_least;
    }
    let shortest = SHORT_RUNS_REACH / f64::from(MOST_REPETITIONS);
    let want = (SHORT_RUNS_REACH / untimed_secs.max(shortest)).ceil();
    // `want` is at most a little over MOST_REPETITIONS here, so the cast keeps it.
    (want as u32).clamp(at_least, MOST_REPETITIONS.max(at_least))
}

impl Default for Budget {
    fn default() -> Budget {
        Budget {
            seconds: 2.0,
            max_steps: 10_000,
            repetitions: 3,
        }
    }
}

/// Go steps done and the seconds they took, each time they were done.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Timing {
    /// The steps of the first timed repetition.
    pub steps: u32,
    /// Whether go stopped itself at the last of them.
    pub stopped: bool,
    pub seconds: Vec<f64>,
    /// The CPU cycles the model's thread used in each repetition, where the system counts them
    /// (Windows): unlike seconds, they leave out the time the thread waited for a processor, so
    /// they compare two builds on a busy machine.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub cycles: Vec<u64>,
    /// The steps of each repetition, when one did other than `steps`.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub other_steps: Vec<u32>,
}

impl Timing {
    /// The median of the repetitions' seconds.
    pub fn median(&self) -> Option<f64> {
        median(&self.seconds)
    }
}

pub fn median(values: &[f64]) -> Option<f64> {
    let mut v = values.to_vec();
    v.sort_by(f64::total_cmp);
    match v.len() {
        0 => None,
        n if n % 2 == 1 => Some(v[n / 2]),
        n => Some((v[n / 2 - 1] + v[n / 2]) / 2.0),
    }
}

/// What the native engine did with one model, and what NetLogo is to press.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct NativeRun {
    pub model: String,
    pub verdict: Verdict,
    pub stage: Option<String>,
    pub error: Option<String>,
    /// The commands pressed: `startup` first when it is true.
    pub startup: bool,
    pub setup: Option<String>,
    pub until_stopped: Option<String>,
    pub go: Option<String>,
    /// Whether go reaches `every`, `timer` or `reset-timer` ([`clock_driven`]): what such a
    /// step does depends on the wall clock, so its time is no measure of the engine.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub clock_driven: bool,
    /// Whether the model uses HubNet ([`uses_hubnet`]): its go waits for clients, which no
    /// timing run has, so NetLogo isn't timed and there is no ratio.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub hubnet: bool,
    pub timing: Option<Timing>,
    /// With the `profile` feature: the primitives and procedures with the most own time, over
    /// one more setup and the steps (`logos_engine_native::profile`).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub profile: Vec<ProfileLine>,
    /// With the profile: the allocations each of those steps made, where the binary counts
    /// them ([`ALLOCATIONS`]).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub allocations_per_step: Option<f64>,
    /// With `--sample`: the functions the timed go steps were found in, and each one's share
    /// of the samples, most first.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub samples: Vec<(String, f64)>,
}

/// One line of a model's profile.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ProfileLine {
    pub name: String,
    pub calls: u64,
    pub total_secs: f64,
    pub own_secs: f64,
}

/// Opens `file` on the native engine, sets it up and times its go steps as the module's header
/// says. With `profile` (and the `profile` feature), it then does setup and the steps once more
/// with the engine counting, untimed.
pub fn time_native(
    language: &Arc<Language>,
    file: &Path,
    name: String,
    known_extensions: &BTreeSet<String>,
    budget: &Budget,
    profile: bool,
    stage: &mut dyn FnMut(&str),
) -> NativeRun {
    let mut out = Outcome::new(name, Verdict::Error);
    let prepared = prepare(language, file, known_extensions, &mut out, stage);
    let mut run = NativeRun {
        model: out.model.clone(),
        verdict: out.verdict,
        stage: out.stage.clone(),
        error: out.error.clone(),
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
    let Some(mut prepared) = prepared else {
        return run;
    };
    run.startup = prepared.has_startup;
    run.setup = prepared.buttons.setup.clone();
    run.until_stopped = prepared.buttons.until_stopped.clone();
    run.go = prepared.buttons.go.clone();
    mark(&mut run, file);
    let fail = |run: &mut NativeRun, out: &Outcome| {
        run.verdict = Verdict::Error;
        run.stage = out.stage.clone();
        run.error = out.error.clone();
    };
    if set_up(&mut prepared, &mut out, true, stage).is_err() {
        fail(&mut run, &out);
        return run;
    }
    let Some(go) = prepared.buttons.go.clone() else {
        run.verdict = Verdict::RunsWithoutGo;
        return run;
    };
    stage("go");
    // A run untimed first, as NetLogo gets one ([`time_netlogo`]), so the native engine has made
    // its machine code before the timing. It counts the steps, and how long it took sets how
    // many timed runs follow ([`repetitions`]).
    let mut timing = Timing::default();
    let untimed = match steps(&mut prepared.model, &go, Count::Budget(budget)) {
        Ok((n, stopped, secs, _)) => {
            timing.steps = n;
            timing.stopped = stopped;
            secs
        }
        Err((at, e)) => {
            run.stage = Some(format!("go {at}"));
            run.error = Some(e);
            return run;
        }
    };
    for _ in 0..repetitions(budget, untimed) {
        if set_up(&mut prepared, &mut out, false, stage).is_err() {
            fail(&mut run, &out);
            return run;
        }
        stage("go");
        match steps(&mut prepared.model, &go, Count::Exactly(timing.steps)) {
            Ok((n, _, secs, cycles)) => {
                timing.seconds.push(secs);
                timing.cycles.extend(cycles);
                if n != timing.steps {
                    timing.other_steps.push(n);
                }
            }
            Err((at, e)) => {
                run.stage = Some(format!("go {at}"));
                run.error = Some(e);
                return run;
            }
        }
    }
    run.verdict = Verdict::Runs;
    run.stage = None;
    run.timing = Some(timing.clone());
    if profile {
        let before = ALLOCATIONS.load(Ordering::Relaxed);
        COUNTING.store(true, Ordering::Relaxed);
        run.profile = profile_steps(&mut prepared, &mut out, &go, timing.steps, stage);
        COUNTING.store(false, Ordering::Relaxed);
        let made = ALLOCATIONS.load(Ordering::Relaxed) - before;
        run.allocations_per_step = (made > 0).then(|| made as f64 / f64::from(timing.steps));
    }
    run
}

/// Marks `run` as clock-driven ([`clock_driven`]) or HubNet ([`uses_hubnet`]) from the code of
/// `file`, the model it was timed on. The sweep marks rows read back from an earlier run too, so
/// a resumed run marks all its rows alike.
pub fn mark(run: &mut NativeRun, file: &Path) {
    let code = std::fs::read_to_string(file)
        .ok()
        .and_then(|text| logos_nlogox::Nlogox::parse(text).ok())
        .and_then(|n| n.code().ok());
    let Some(code) = code else {
        return;
    };
    run.hubnet = uses_hubnet(&code);
    run.clock_driven = run.go.as_deref().is_some_and(|go| clock_driven(&code, go));
}

/// Whether `code` uses HubNet: any primitive named `hubnet-...` (`hubnet-reset` and the rest),
/// outside comments and strings.
pub fn uses_hubnet(code: &str) -> bool {
    let (tokens, _) = logos_syntax::lex(code);
    tokens.into_iter().any(|t| {
        t.kind == logos_syntax::SyntaxKind::IDENT
            && code[t.span]
                .get(..7)
                .is_some_and(|w| w.eq_ignore_ascii_case("hubnet-"))
    })
}

/// Whether NetLogo is timed on a model the native engine ran: not when it uses HubNet (its go
/// waits for clients) or is clock-driven (its time would be no measure, and is not compared).
pub fn netlogo_timed(native: &NativeRun) -> bool {
    !native.hubnet && !native.clock_driven
}

/// The primitives that make what a step does depend on the wall clock.
const CLOCK: [&str; 3] = ["every", "timer", "reset-timer"];

/// Whether the commands `go` reach one of [`CLOCK`]: in `go` itself or in a procedure of `code`
/// it calls, at any depth. Names are read as NetLogo's lexer reads them (comments and strings
/// left out, any case); a procedure named in a string for `run` isn't followed.
pub fn clock_driven(code: &str, go: &str) -> bool {
    let words = |text: &str| -> Vec<String> {
        let (tokens, _) = logos_syntax::lex(text);
        tokens
            .into_iter()
            .filter(|t| t.kind == logos_syntax::SyntaxKind::IDENT)
            .map(|t| text[t.span].to_ascii_lowercase())
            .collect()
    };
    // Each procedure's words, from `to` or `to-report` and its name to `end`.
    let mut procedures: BTreeMap<String, Vec<String>> = BTreeMap::new();
    let mut words_in = words(code).into_iter();
    while let Some(w) = words_in.next() {
        if (w == "to" || w == "to-report")
            && let Some(name) = words_in.next()
        {
            let body: Vec<String> = words_in.by_ref().take_while(|w| w != "end").collect();
            procedures.insert(name, body);
        }
    }
    let mut seen = BTreeSet::new();
    let mut waiting = words(go);
    while let Some(w) = waiting.pop() {
        if CLOCK.contains(&w.as_str()) {
            return true;
        }
        if let Some(body) = procedures.get(&w)
            && seen.insert(w)
        {
            waiting.extend(body.iter().cloned());
        }
    }
    false
}

enum Count<'a> {
    Budget(&'a Budget),
    Exactly(u32),
}

/// What timing go steps found: the steps done, whether go stopped itself, the seconds, and
/// the CPU cycles where the system counts them.
type Ran = (u32, bool, f64, Option<u64>);

/// Presses go and times it: the steps done, whether go stopped itself, and the seconds. An
/// error comes with the step it happened in.
fn steps(model: &mut Model, go: &str, count: Count) -> Result<Ran, (u32, String)> {
    // Compiled before the clock starts.
    model.compile(go, false).map_err(|e| (1, e.to_string()))?;
    let (limit, budget) = match count {
        Count::Budget(b) => (b.max_steps.max(1), Some(b.seconds)),
        Count::Exactly(n) => (n, None),
    };
    let start = Instant::now();
    let cycles = thread_cycles();
    SAMPLING.store(true, Ordering::Relaxed);
    let mut done = Ok((0, false, 0.0, None));
    // One job, as the NetLogo side's one run of go: `every` keeps its times across the steps.
    let mut every = logos_engine_native::EveryTimes::default();
    for i in 1..=limit {
        let stopped = match model.run_in_job(go, &mut every) {
            Ok(stopped) => stopped,
            Err(e) => {
                done = Err((i, e.to_string()));
                break;
            }
        };
        let secs = start.elapsed().as_secs_f64();
        if stopped || budget.is_some_and(|b| secs >= b) || i == limit {
            let used = cycles.zip(thread_cycles()).map(|(a, b)| b - a);
            done = Ok((i, stopped, secs, used));
            break;
        }
    }
    SAMPLING.store(false, Ordering::Relaxed);
    done
}

/// The CPU cycles the calling thread has used, where the system counts them.
fn thread_cycles() -> Option<u64> {
    #[cfg(windows)]
    {
        #[link(name = "kernel32")]
        unsafe extern "system" {
            fn GetCurrentThread() -> *mut std::ffi::c_void;
            fn QueryThreadCycleTime(thread: *mut std::ffi::c_void, cycles: *mut u64) -> i32;
        }
        let mut cycles = 0u64;
        // SAFETY: the pseudo handle names the calling thread; the out value is a local.
        let ok = unsafe { QueryThreadCycleTime(GetCurrentThread(), &mut cycles) } != 0;
        ok.then_some(cycles)
    }
    #[cfg(not(windows))]
    {
        None
    }
}

#[cfg(feature = "profile")]
fn profile_steps(
    prepared: &mut Prepared,
    out: &mut Outcome,
    go: &str,
    n: u32,
    stage: &mut dyn FnMut(&str),
) -> Vec<ProfileLine> {
    if set_up(prepared, out, false, stage).is_err() {
        return Vec::new();
    }
    stage("profile");
    logos_engine_native::profile::reset();
    let _ = steps(&mut prepared.model, go, Count::Exactly(n));
    let names: Vec<String> = prepared
        .model
        .program()
        .procedures
        .iter()
        .map(|p| p.name.clone())
        .collect();
    let lines = logos_engine_native::profile::report(&names);
    logos_engine_native::profile::reset();
    lines
        .into_iter()
        .take(40)
        .map(|l| ProfileLine {
            name: l.name,
            calls: l.calls,
            total_secs: l.total_secs,
            own_secs: l.own_secs,
        })
        .collect()
}

#[cfg(not(feature = "profile"))]
fn profile_steps(
    _: &mut Prepared,
    _: &mut Outcome,
    _: &str,
    _: u32,
    _: &mut dyn FnMut(&str),
) -> Vec<ProfileLine> {
    Vec::new()
}

/// Opens `file` in NetLogo, presses what the native engine pressed ([`NativeRun`]), once
/// untimed and then `repetitions` times timed, `steps` go steps each, and disposes of the
/// workspace. A run of the steps that takes more than `limit` is stopped where it is; the
/// steps it did are in the result. Once the runs so far, the untimed one too, add up to
/// [`netlogo_total`] of `limit`, no more are made (one timed run at least): a model whose steps
/// wait on something takes at most that long, however many repetitions it was to have.
pub fn time_netlogo(
    bridge: &Bridge,
    file: &Path,
    native: &NativeRun,
    steps: u32,
    repetitions: u32,
    limit: Duration,
) -> Result<Timing, String> {
    let total = netlogo_total(limit).as_secs_f64();
    let go = native.go.as_deref().ok_or("no go button")?;
    let opened = bridge.open(file).map_err(|e| e.to_string())?;
    let ws = opened.workspace;
    let result = (|| {
        if !opened.compiled {
            let first = opened.errors.first().map(|e| e.message.clone());
            return Err(format!(
                "NetLogo didn't compile it: {}",
                first.unwrap_or_default()
            ));
        }
        if native.startup {
            command(bridge, ws, "startup")?;
        }
        let mut timing = Timing::default();
        let mut spent = 0.0;
        for round in 0..=repetitions {
            if round >= 2 && spent >= total {
                break;
            }
            command(bridge, ws, &format!("random-seed {SEED}"))?;
            if let Some(setup) = &native.setup {
                command(bridge, ws, setup)?;
            }
            if let Some(more) = &native.until_stopped {
                run(bridge, ws, more, SETUP_PRESSES, SETUP_LIMIT)?;
            }
            let (n, stopped, secs) = run(bridge, ws, go, steps, limit)?;
            spent += secs;
            if round == 0 {
                continue;
            }
            if round == 1 {
                timing.steps = n;
                timing.stopped = stopped;
            } else if n != timing.steps {
                timing.other_steps.push(n);
            }
            timing.seconds.push(secs);
        }
        Ok(timing)
    })();
    let _ = bridge.dispose(ws);
    result
}

/// The most NetLogo's runs of one model add up to: an untimed run and three timed ones that each
/// reach `limit`; short models, which are timed more times, don't raise it.
pub fn netlogo_total(limit: Duration) -> Duration {
    limit * 4
}

/// How long NetLogo may take over one setup command or a setup button pressed until it stops.
const SETUP_LIMIT: Duration = Duration::from_secs(300);

pub(crate) fn command(bridge: &Bridge, ws: WorkspaceId, source: &str) -> Result<(), String> {
    bridge
        .command_with_timeout(ws, source, SETUP_LIMIT)
        .map_err(|e| format!("{source}: {e}"))
}

/// Runs `source` as a forever button for at most `repeat` iterations and `limit` seconds:
/// the iterations done, whether it stopped itself, and the seconds NetLogo counted.
pub(crate) fn run(
    bridge: &Bridge,
    ws: WorkspaceId,
    source: &str,
    repeat: u32,
    limit: Duration,
) -> Result<(u32, bool, f64), String> {
    let id = bridge
        .run(ws, source, Some(u64::from(repeat)), &RunStreams::default())
        .map_err(|e| format!("{source}: {e}"))?;
    let finished = match bridge.wait_run_finished(ws, id, limit) {
        Ok(f) => f,
        Err(_) => {
            bridge.stop(ws).map_err(|e| e.to_string())?;
            bridge
                .wait_run_finished(ws, id, SETUP_LIMIT)
                .map_err(|e| format!("{source} didn't stop: {e}"))?
        }
    };
    if finished.reason == RunEnd::Error {
        let message = finished
            .error
            .as_ref()
            .and_then(|e| e.get("message"))
            .and_then(|m| m.as_str())
            .unwrap_or("a runtime error")
            .to_owned();
        return Err(format!(
            "{source}, iteration {}: {message}",
            finished.iterations + 1
        ));
    }
    Ok((
        finished.iterations as u32,
        finished.reason == RunEnd::Stopped,
        finished.elapsed_millis / 1000.0,
    ))
}

/// One model's line of the table.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Row {
    pub native: NativeRun,
    pub netlogo: Option<Timing>,
    /// Why NetLogo wasn't timed, or what failed there.
    pub netlogo_error: Option<String>,
}

impl Row {
    /// The native engine's time per go step over NetLogo's: below 1, the native engine is
    /// faster.
    pub fn ratio(&self) -> Option<f64> {
        if self.native.clock_driven || self.native.hubnet {
            return None;
        }
        let native = self.native.timing.as_ref()?;
        let netlogo = self.netlogo.as_ref()?;
        let a = native.median()? / f64::from(native.steps.max(1));
        let b = netlogo.median()? / f64::from(netlogo.steps.max(1));
        (b > 0.0 && netlogo.steps > 0).then(|| a / b)
    }
}

/// The section's hand-written part: why the models still slower are, and proposals.
const NOTES: &str = include_str!("speed-notes.md");

/// Ratios within this far of 1 count as as fast: the runs' own spread is about that.
pub const SAME: f64 = 0.05;

/// Where a ratio puts a model.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum Standing {
    Faster,
    AsFast,
    Slower,
}

pub fn standing(ratio: f64) -> Standing {
    if ratio < 1.0 - SAME {
        Standing::Faster
    } else if ratio <= 1.0 + SAME {
        Standing::AsFast
    } else {
        Standing::Slower
    }
}

/// What the timing ran on, for the table's header.
#[derive(Debug, Clone, Default)]
pub struct SpeedInfo {
    pub pc: String,
    pub commit: String,
    pub date: String,
    pub budget: Budget,
    pub command: String,
}

/// The table's section of `docs/native-coverage.md`: the counts, the models still slower, and
/// every model. `before` gives each model's ratio from an earlier run, for a column of its own.
pub fn report(rows: &[Row], info: &SpeedInfo, before: &BTreeMap<String, f64>) -> String {
    let mut out = String::new();
    let b = &info.budget;
    let _ = writeln!(out, "## Speed against NetLogo\n");
    let _ = writeln!(
        out,
        "Generated by `{}` on {}, at commit `{}`, on {}. Each model the native engine runs was set \
         up on both engines as the sweep above sets it up, then its go button was pressed the \
         same number of times on each: as many times as the native engine pressed it in {} \
         seconds, at most {}, fewer when go stopped itself. Each engine did setup and those \
         steps {} times, timed; the table gives the median. NetLogo {} ran headless through \
         the bridge, one JVM for the whole run, and did each model once more first, untimed, so \
         the JVM had compiled it. Opening, compiling, setup and the view are not timed. The \
         ratio is the native engine's time per step over NetLogo's: below 1 the native engine is \
         faster. Within {:.0}% of 1 counts as as fast.\n",
        info.command,
        info.date,
        info.commit,
        info.pc,
        b.seconds,
        b.max_steps,
        b.repetitions,
        crate::coverage::NETLOGO,
        SAME * 100.0
    );
    let _ = writeln!(
        out,
        "Each engine also did each model once first, untimed (the native engine makes its \
         machine code then). A model whose untimed native run took under {SHORT_RUN} seconds was \
         timed more times on both engines, enough to add up to about {SHORT_RUNS_REACH} second, \
         at most {MOST_REPETITIONS} times; its note says how many. NetLogo's runs of one model \
         stop once they add up to four times its limit for one run. A model whose go reaches \
         `every`, `timer` or `reset-timer` is clock-driven: what its steps do depends on the \
         wall clock, so it is timed on the native engine only and not compared; a model that \
         uses HubNet waits for clients, so it is not compared either.\n"
    );
    let mut counts: BTreeMap<Standing, usize> = BTreeMap::new();
    let mut not_compared: BTreeMap<String, usize> = BTreeMap::new();
    for r in rows {
        match r.ratio() {
            Some(x) => *counts.entry(standing(x)).or_default() += 1,
            None => *not_compared.entry(reason(r)).or_default() += 1,
        }
    }
    let compared: usize = counts.values().sum();
    let _ = writeln!(out, "| Native engine | Models |\n| :--- | ---: |");
    for (s, label) in [
        (Standing::Faster, "Faster"),
        (Standing::AsFast, "As fast"),
        (Standing::Slower, "Slower"),
    ] {
        let _ = writeln!(
            out,
            "| {label} | {} |",
            counts.get(&s).copied().unwrap_or(0)
        );
    }
    let _ = writeln!(out, "| Compared | {compared} |");
    for (why, n) in &not_compared {
        let _ = writeln!(out, "| Not compared: {why} | {n} |");
    }
    let mut ratios: Vec<f64> = rows.iter().filter_map(Row::ratio).collect();
    if let Some(m) = median(&ratios) {
        ratios.sort_by(f64::total_cmp);
        let _ = writeln!(
            out,
            "\nMedian ratio (native ÷ NetLogo) {m:.2}; fastest {:.2}, slowest {:.2}.",
            ratios[0],
            ratios[ratios.len() - 1]
        );
    }
    let mut slower: Vec<(&Row, f64)> = rows
        .iter()
        .filter_map(|r| r.ratio().map(|x| (r, x)))
        .filter(|(_, x)| standing(*x) == Standing::Slower)
        .collect();
    slower.sort_by(|a, b| b.1.total_cmp(&a.1));
    let _ = writeln!(out, "\n### Slower than NetLogo\n");
    if slower.is_empty() {
        let _ = writeln!(out, "None.");
    } else {
        let _ = writeln!(out, "| Model | Ratio (native ÷ NetLogo) |\n| :--- | ---: |");
        for (r, x) in &slower {
            let _ = writeln!(out, "| {} | {x:.2} |", r.native.model);
        }
    }
    // Why those models are slower, and what would change that: written by hand.
    let _ = writeln!(out, "\n{}", NOTES.trim_end());
    let with_before = !before.is_empty();
    let _ = writeln!(out, "\n### Every model\n");
    let _ = write!(
        out,
        "| Model | Go steps | Native s | NetLogo s | Ratio (native ÷ NetLogo) |{} Note |\n\
         | :--- | ---: | ---: | ---: | ---: |{} :--- |\n",
        if with_before { " Before |" } else { "" },
        if with_before { " ---: |" } else { "" }
    );
    let mut sorted: Vec<&Row> = rows.iter().collect();
    sorted.sort_by(|a, b| a.native.model.cmp(&b.native.model));
    for r in sorted {
        let native = r.native.timing.as_ref();
        let steps = match (native, r.netlogo.as_ref()) {
            (Some(a), Some(b)) if a.steps != b.steps => format!("{} / {}", a.steps, b.steps),
            (Some(a), _) => a.steps.to_string(),
            _ => String::new(),
        };
        let secs = |t: Option<&Timing>| {
            t.and_then(Timing::median)
                .map(|s| format!("{s:.3}"))
                .unwrap_or_default()
        };
        let ratio = r.ratio().map(|x| format!("{x:.2}")).unwrap_or_default();
        let before = if with_before {
            let b = before
                .get(&r.native.model)
                .map(|x| format!("{x:.2}"))
                .unwrap_or_default();
            format!(" {b} |")
        } else {
            String::new()
        };
        let note = note(r, b.repetitions);
        let _ = writeln!(
            out,
            "| {} | {steps} | {} | {} | {ratio} |{before} {note} |",
            r.native.model,
            secs(native),
            secs(r.netlogo.as_ref())
        );
    }
    out
}

/// The heading [`report`]'s section starts with.
pub const HEADING: &str = "## Speed against NetLogo";

/// Where the section that starts with [`HEADING`] is in `document`: from its heading up to the
/// next heading of that level, or the end.
fn section_range(document: &str) -> Option<std::ops::Range<usize>> {
    let start = document.find(&format!("{HEADING}\n"))?;
    let after = start + HEADING.len();
    let end = document[after..]
        .find("\n## ")
        .map(|i| after + i + 1)
        .unwrap_or(document.len());
    Some(start..end)
}

/// `document` with `section` in place of its section that starts with [`HEADING`], or at its
/// end when it has none.
pub fn splice(document: &str, section: &str) -> String {
    let section = section.trim_end();
    let Some(range) = section_range(document) else {
        let mut out = document.trim_end().to_owned();
        if !out.is_empty() {
            out.push_str("\n\n");
        }
        out.push_str(section);
        out.push('\n');
        return out;
    };
    let mut out = document[..range.start].to_owned();
    out.push_str(section);
    out.push('\n');
    if range.end < document.len() {
        out.push('\n');
        out.push_str(&document[range.end..]);
    }
    out
}

/// The section [`report`] wrote in `document`, if it has one: what [`splice`] would replace.
pub fn section(document: &str) -> Option<&str> {
    section_range(document).map(|r| document[r].trim_end())
}

/// Why a model has no ratio, in a few words.
fn reason(r: &Row) -> String {
    match r.native.verdict {
        Verdict::Runs if r.native.hubnet => "HubNet, needs clients".into(),
        Verdict::Runs if r.native.clock_driven => "clock-driven".into(),
        Verdict::Runs if r.netlogo_error.is_some() => "NetLogo failed".into(),
        Verdict::Runs => "no time".into(),
        v => format!("native {}", v.describe().to_ascii_lowercase()),
    }
}

/// The row's note: what failed, whether go stopped itself, other step counts, and how many timed
/// runs it had when that is more than the budget's `repetitions`.
fn note(r: &Row, repetitions: u32) -> String {
    let mut parts = Vec::new();
    if r.native.verdict != Verdict::Runs {
        parts.push(r.native.verdict.describe().to_owned());
    }
    if let Some(e) = &r.native.error {
        parts.push(cell(e));
    }
    if let Some(e) = &r.netlogo_error {
        parts.push(format!("NetLogo: {}", cell(e)));
    }
    if r.native.timing.as_ref().is_some_and(|t| t.stopped) {
        parts.push("stopped itself".into());
    }
    if r.native.hubnet {
        parts.push("HubNet, not compared: needs clients".into());
    } else if r.native.clock_driven {
        parts.push("clock-driven, not compared: go uses every or timer".into());
    }
    for (engine, t) in [
        ("native", r.native.timing.as_ref()),
        ("NetLogo", r.netlogo.as_ref()),
    ] {
        if let Some(t) = t
            && !t.other_steps.is_empty()
        {
            parts.push(format!("{engine} also did {:?} steps", t.other_steps));
        }
    }
    let times = |t: Option<&Timing>| t.map_or(0, |t| t.seconds.len());
    let (native, netlogo) = (times(r.native.timing.as_ref()), times(r.netlogo.as_ref()));
    let budget = repetitions as usize;
    if native > budget && (netlogo == native || r.netlogo.is_none()) {
        parts.push(format!("timed {native} times"));
    } else if native > budget || netlogo > budget {
        parts.push(format!(
            "timed {native} times natively, {netlogo} in NetLogo"
        ));
    }
    parts.join("; ")
}

/// Text for a table cell: one line, no `|`, at most 120 characters.
fn cell(text: &str) -> String {
    let one: String = text
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
        .replace('|', "\\|");
    if one.chars().count() > 120 {
        format!("{}...", one.chars().take(117).collect::<String>())
    } else {
        one
    }
}

/// The library's models under `dir`: every `.nlogox` file, at any depth, sorted.
pub fn library_models(dir: &Path) -> Vec<std::path::PathBuf> {
    fn collect(dir: &Path, out: &mut Vec<std::path::PathBuf>) {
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
    let mut files = Vec::new();
    collect(dir, &mut files);
    files.sort();
    files
}

/// A model's name in the sweeps: its path under `root`, with forward slashes.
pub fn relative(root: &Path, file: &Path) -> String {
    file.strip_prefix(root)
        .unwrap_or(file)
        .components()
        .map(|c| c.as_os_str().to_string_lossy().into_owned())
        .collect::<Vec<_>>()
        .join("/")
}

/// Starts the bridge to NetLogo 7.0.4 at `home`, with the jar `LOGOS_BRIDGE_JAR` names or the
/// one this checkout builds.
pub fn spawn_bridge(home: &Path) -> Result<Bridge, String> {
    let jar = std::env::var_os("LOGOS_BRIDGE_JAR")
        .map(std::path::PathBuf::from)
        .unwrap_or_else(|| {
            // The source tree this was built from; none in a release package, which carries no path of
            // the computer that built it (`cargo xtask release-build`).
            const CHECKOUT: Option<&str> = match option_env!("LOGOS_PACKAGED") {
                None => Some(env!("CARGO_MANIFEST_DIR")),
                Some(_) => None,
            };
            // Without a checkout the path stays empty, and starting the bridge says so.
            CHECKOUT
                .map(|c| Path::new(c).join("../../bridge/build/libs/logos-bridge-0.0.0.jar"))
                .unwrap_or_default()
        });
    Bridge::spawn(&logos_bridge_client::BridgeConfig::new(
        home.into(),
        crate::coverage::NETLOGO,
        jar,
    ))
    .map_err(|e| e.to_string())
}

/// Whether the bridge still answers: any answer, an error among them, says it does.
pub fn bridge_alive(bridge: &Bridge) -> bool {
    let asked = bridge.call(
        "workspace.observe",
        serde_json::json!({ "workspace": u64::MAX >> 12, "reporters": [] }),
        Duration::from_secs(30),
    );
    matches!(asked, Ok(_) | Err(logos_bridge_client::ClientError::Rpc(_)))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn row(model: &str, native: (u32, &[f64]), netlogo: Option<(u32, &[f64])>) -> Row {
        let timing = |(steps, secs): (u32, &[f64])| Timing {
            steps,
            stopped: false,
            seconds: secs.to_vec(),
            cycles: Vec::new(),
            other_steps: Vec::new(),
        };
        Row {
            native: NativeRun {
                model: model.into(),
                verdict: Verdict::Runs,
                stage: None,
                error: None,
                startup: false,
                setup: Some("setup".into()),
                until_stopped: None,
                go: Some("go".into()),
                clock_driven: false,
                hubnet: false,
                timing: Some(timing(native)),
                profile: Vec::new(),
                allocations_per_step: None,
                samples: Vec::new(),
            },
            netlogo: netlogo.map(timing),
            netlogo_error: None,
        }
    }

    #[test]
    fn the_ratio_is_per_step_and_from_medians() {
        assert_eq!(median(&[3.0, 1.0, 2.0]), Some(2.0));
        assert_eq!(median(&[4.0, 1.0]), Some(2.5));
        assert_eq!(median(&[]), None);
        // 10 steps in a median 2 s natively; NetLogo did 5 steps in a median 2 s.
        let r = row("a", (10, &[2.0, 9.0, 1.0]), Some((5, &[2.0, 2.0, 2.0])));
        assert_eq!(r.ratio(), Some(0.5));
        assert_eq!(standing(0.5), Standing::Faster);
        assert_eq!(standing(1.04), Standing::AsFast);
        assert_eq!(standing(1.2), Standing::Slower);
        assert_eq!(row("b", (1, &[1.0]), None).ratio(), None);
    }

    #[test]
    fn a_short_run_is_timed_until_it_adds_up_to_about_a_second() {
        let b = Budget::default();
        assert_eq!(b.repetitions, 3);
        // Runs of a tenth of a second or more get the budget's repetitions.
        for secs in [2.0, 0.5, 0.1, f64::NAN, f64::INFINITY] {
            assert_eq!(repetitions(&b, secs), 3, "{secs}");
        }
        // Shorter runs: enough to reach about a second, at most 30.
        assert_eq!(repetitions(&b, 0.099), 11);
        assert_eq!(repetitions(&b, 0.05), 20);
        assert_eq!(repetitions(&b, 0.034), 30);
        assert_eq!(repetitions(&b, 0.012), 30);
        assert_eq!(repetitions(&b, 0.0), 30);
        // Never fewer than the budget asks for.
        let many = Budget {
            repetitions: 40,
            ..b
        };
        assert_eq!(repetitions(&many, 0.05), 40);
        assert_eq!(repetitions(&many, 1.0), 40);
        let none = Budget {
            repetitions: 0,
            ..b
        };
        assert_eq!(repetitions(&none, 1.0), 1);
        // The note says how many times a row was timed when that is more than the budget's.
        let mut short = row("short.nlogox", (100, &[0.01; 30]), Some((100, &[0.02; 30])));
        assert_eq!(note(&short, 3), "timed 30 times");
        short.netlogo = None;
        assert_eq!(note(&short, 3), "timed 30 times");
        let odd = row("odd.nlogox", (100, &[0.01; 30]), Some((100, &[0.02; 3])));
        assert_eq!(note(&odd, 3), "timed 30 times natively, 3 in NetLogo");
        let usual = row("usual.nlogox", (100, &[1.0; 3]), Some((100, &[1.0; 3])));
        assert_eq!(note(&usual, 3), "");
        let text = report(
            &[row(
                "short.nlogox",
                (100, &[0.01; 30]),
                Some((100, &[0.02; 30])),
            )],
            &SpeedInfo::default(),
            &BTreeMap::new(),
        );
        assert!(
            text.contains("| short.nlogox | 100 | 0.010 | 0.020 | 0.50 | timed 30 times |"),
            "{text}"
        );
        assert!(text.contains("under 0.1 seconds"), "{text}");
    }

    #[test]
    fn a_model_whose_go_reaches_every_or_timer_is_clock_driven_and_not_compared() {
        let code = "globals [ x ] ; every timer
            to go move if x > 3 [ tick ] end
            to move every 0.5 [ fd 1 ] end
            to Wait-A-Bit while [ TIMER < 1 ] [ ] end
            to go-2 set x \"every\" wait-a-bit end
            to go-3 set x every-day end
            to-report every-day report 1 end
            to go-4 reset-timer end
            to go-5 go-3 go-6 end
            to go-6 go-5 end";
        assert!(clock_driven(code, "go"));
        assert!(clock_driven(code, "go-2"));
        assert!(!clock_driven(code, "go-3"));
        assert!(clock_driven(code, "go-4"));
        assert!(clock_driven(code, "go-3 go"));
        assert!(clock_driven(code, "every 1 [ go-3 ]"));
        // Calls that go round in a circle end.
        assert!(!clock_driven(code, "go-5"));
        assert!(!clock_driven(code, "tick"));
        let mut r = row("pacman.nlogox", (10000, &[0.004]), Some((23, &[0.005])));
        r.native.clock_driven = true;
        assert_eq!(r.ratio(), None);
        assert_eq!(
            note(&r, 3),
            "clock-driven, not compared: go uses every or timer"
        );
        assert!(!netlogo_timed(&r.native));
        let text = report(&[r], &SpeedInfo::default(), &BTreeMap::new());
        assert!(
            text.contains("| Not compared: clock-driven | 1 |"),
            "{text}"
        );
        assert!(text.contains("| Compared | 0 |"), "{text}");
    }

    #[test]
    fn a_hubnet_model_is_not_compared_and_netlogo_is_not_timed() {
        assert!(uses_hubnet("to setup hubnet-reset end"));
        assert!(uses_hubnet("to go HUBNET-Fetch-Message end"));
        assert!(!uses_hubnet(
            "; hubnet-reset\nto go show \"hubnet-reset\" end"
        ));
        assert!(!uses_hubnet(
            "to go hubnet end to-report hubnetx report 1 end"
        ));
        let mut r = row("hub.nlogox", (10000, &[0.003]), Some((10000, &[20.0])));
        assert!(netlogo_timed(&r.native));
        r.native.hubnet = true;
        r.native.clock_driven = true;
        assert!(!netlogo_timed(&r.native));
        assert_eq!(r.ratio(), None);
        assert_eq!(note(&r, 3), "HubNet, not compared: needs clients");
        let text = report(&[r], &SpeedInfo::default(), &BTreeMap::new());
        assert!(
            text.contains("| Not compared: HubNet, needs clients | 1 |"),
            "{text}"
        );
        // NetLogo's runs of one model add up to at most four times the limit of one.
        assert_eq!(
            netlogo_total(Duration::from_secs(20)),
            Duration::from_secs(80)
        );
    }

    #[test]
    fn the_section_goes_in_place_of_the_old_one() {
        let doc = "# Coverage\n\n## Summary\n\nx\n";
        let with = splice(doc, "## Speed against NetLogo\n\nfirst\n");
        assert_eq!(
            with,
            "# Coverage\n\n## Summary\n\nx\n\n## Speed against NetLogo\n\nfirst\n"
        );
        let doc = format!("{with}\n## Every model\n\ny\n");
        let again = splice(&doc, "## Speed against NetLogo\n\nsecond\n");
        assert_eq!(
            again,
            "# Coverage\n\n## Summary\n\nx\n\n## Speed against NetLogo\n\nsecond\n\n\
             ## Every model\n\ny\n"
        );
        assert_eq!(section(&again), Some("## Speed against NetLogo\n\nsecond"));
        assert_eq!(section(doc.split("## Speed").next().unwrap()), None);
    }

    #[test]
    fn the_report_counts_and_lists_the_slower_models() {
        let rows = vec![
            row("fast.nlogox", (10, &[1.0]), Some((10, &[2.0]))),
            row("same.nlogox", (10, &[1.0]), Some((10, &[1.0]))),
            row("slow.nlogox", (10, &[3.0]), Some((10, &[1.0]))),
            {
                let mut r = row("broken.nlogox", (10, &[1.0]), None);
                r.netlogo_error = Some("setup: boom".into());
                r
            },
        ];
        let before = BTreeMap::from([("slow.nlogox".to_owned(), 6.0)]);
        let text = report(&rows, &SpeedInfo::default(), &before);
        assert!(text.contains("| Faster | 1 |"), "{text}");
        assert!(text.contains("| As fast | 1 |"), "{text}");
        assert!(text.contains("| Slower | 1 |"), "{text}");
        assert!(
            text.contains("| Not compared: NetLogo failed | 1 |"),
            "{text}"
        );
        assert!(text.contains("| slow.nlogox | 3.00 |"), "{text}");
        assert!(
            text.contains("| slow.nlogox | 10 | 3.000 | 1.000 | 3.00 | 6.00 |  |"),
            "{text}"
        );
        assert!(text.contains("NetLogo: setup: boom"), "{text}");
        assert!(text.contains("### Why, and what would change it"), "{text}");
    }
}

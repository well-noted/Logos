//! `logos compare-engines`: whether the native engine gives a model NetLogo's results,
//! by the statistical gate over N seeds (`logos_experiment::compare`).

use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};

use logos_bridge_client::{Bridge, BridgeConfig, find_netlogo_home};
use logos_experiment::compare::{
    CompareOptions, DEFAULT_SEEDS, MIN_SEEDS, Progress, compare_engines,
};
use logos_experiment::runner::ExperimentSource;
use logos_project::{PROJECT_FILE, Project};

pub const USAGE: &str = "\
  logos compare-engines MODEL EXPERIMENT [--seeds N] [--workers N] [--setup-file FILE]
            [--report FILE]

  compare-engines  run EXPERIMENT of MODEL on NetLogo and on the native engine, each of its
                 combinations of settings at seeds 1 to N on both, and test each reporter's
                 final value and each run's length for the same distribution on both engines
                 (the two-sample Kolmogorov-Smirnov test at 1% over all the reporters). Runs
                 are as long as the experiment makes them. Prints each reporter as same or
                 different, with the statistic and p-value, and a verdict; exits with an error
                 when a reporter differs. Needs NetLogo and the bridge jar. Ctrl-C stops it
    --seeds N        seeds per combination of settings, in place of the experiment's
                     repetitions (default 20, at least 5)
    --workers N      runs at the same time on each engine (default: three quarters of the
                     processors)
    --setup-file F   read the experiment from a BehaviorSpace XML file instead of the model
    --report FILE    also write the report as JSON to FILE";

struct Args {
    model: PathBuf,
    experiment: String,
    seeds: usize,
    workers: Option<usize>,
    setup_file: Option<PathBuf>,
    report: Option<PathBuf>,
}

fn parse(args: &[&str]) -> Result<Args, String> {
    let mut positional = Vec::new();
    let mut seeds = DEFAULT_SEEDS;
    let mut workers = None;
    let mut setup_file = None;
    let mut report = None;
    let mut it = args.iter();
    while let Some(a) = it.next() {
        let mut value = |name: &str| {
            it.next()
                .map(|s| s.to_string())
                .ok_or_else(|| format!("{name} needs a value"))
        };
        match *a {
            "--seeds" => {
                seeds = value("--seeds")?
                    .parse()
                    .map_err(|_| "--seeds needs a number".to_owned())?;
                if seeds < MIN_SEEDS {
                    return Err(format!("--seeds must be at least {MIN_SEEDS}"));
                }
            }
            "--workers" => {
                let n: usize = value("--workers")?
                    .parse()
                    .map_err(|_| "--workers needs a number".to_owned())?;
                if n == 0 {
                    return Err("--workers must be at least 1".into());
                }
                workers = Some(n);
            }
            "--setup-file" => setup_file = Some(PathBuf::from(value("--setup-file")?)),
            "--report" => report = Some(PathBuf::from(value("--report")?)),
            s if s.starts_with("--") => return Err(format!("unknown option {s}\n\n{USAGE}")),
            s => positional.push(s.to_owned()),
        }
    }
    let [model, experiment] = <[String; 2]>::try_from(positional)
        .map_err(|_| format!("compare-engines needs MODEL and EXPERIMENT\n\n{USAGE}"))?;
    Ok(Args {
        model: PathBuf::from(model),
        experiment,
        seeds,
        workers,
        setup_file,
        report,
    })
}

/// Set by the first Ctrl-C; a second one quits at once.
static CANCEL: AtomicBool = AtomicBool::new(false);

fn install_ctrl_c() {
    let _ = ctrlc::set_handler(|| {
        if CANCEL.swap(true, Ordering::SeqCst) {
            std::process::exit(130);
        }
        eprintln!("\nStopping after the current step of each run. Press Ctrl-C again to quit.");
    });
}

/// NetLogo's bridge for the model: its project's NetLogo version and secrets when it has a
/// `logos.toml`.
fn bridge_config(model: &Path) -> Result<BridgeConfig, String> {
    let dir = model.parent().unwrap_or(Path::new("."));
    let project = if dir.join(PROJECT_FILE).is_file() {
        Some(Project::open(dir).map_err(|e| e.to_string())?)
    } else {
        None
    };
    let version = project
        .as_ref()
        .and_then(|p| p.engine())
        .and_then(|e| e.strip_prefix("netlogo-").map(str::to_owned))
        .unwrap_or_else(|| "7.0.4".into());
    let home = find_netlogo_home(&version).ok_or_else(|| {
        format!(
            "NetLogo {version} not found; comparing engines needs it (install it or set \
             LOGOS_NETLOGO_HOME)"
        )
    })?;
    let jar = crate::check::bridge_jar().ok_or(
        "bridge jar not found; build it (cd bridge; .\\gradlew.bat jar) or set LOGOS_BRIDGE_JAR",
    )?;
    let mut config = BridgeConfig::new(home, &version, jar);
    if let Some(p) = &project {
        config.env = crate::run::secret_env(p)?;
    }
    Ok(config)
}

pub fn run(args: &[&str]) -> Result<(), String> {
    let a = parse(args)?;
    let model = std::path::absolute(&a.model).map_err(|e| format!("{}: {e}", a.model.display()))?;
    if !model.is_file() {
        return Err(format!("{} is not a file", model.display()));
    }
    let dir = model.parent().unwrap_or(Path::new("."));
    let language = logos_experiment::native::find_primitive_table(dir)
        .language()
        .map_err(|e| e.to_string())?;
    let config = bridge_config(&model)?;
    let workers = a.workers.unwrap_or_else(|| {
        let n = std::thread::available_parallelism().map_or(1, |n| n.get());
        (n * 3 / 4).max(1)
    });
    let source = ExperimentSource {
        model: model.clone(),
        name: a.experiment.clone(),
        file: a.setup_file.clone(),
    };
    install_ctrl_c();
    let bridge = Bridge::spawn(&config).map_err(|e| format!("bridge failed to start: {e}"))?;
    let options = CompareOptions {
        seeds: a.seeds,
        workers,
        cancel: Some(&CANCEL),
    };
    let progress = |p: Progress| {
        if p.done == 0 {
            println!("Running on {}: {} runs.", p.engine.name(), p.total);
        } else if p.done == p.total || p.done.is_multiple_of((p.total / 4).max(1)) {
            println!("  {} of {} runs done", p.done, p.total);
        }
    };
    let result = compare_engines(&bridge, &language, &source, &options, &progress);
    let _ = bridge.shutdown();
    let report = result.map_err(|e| e.to_string())?;
    print!("{}", report.text());
    if let Some(path) = &a.report {
        let json = serde_json::to_string_pretty(&report).map_err(|e| e.to_string())?;
        std::fs::write(path, json).map_err(|e| format!("cannot write {}: {e}", path.display()))?;
        println!("Report: {}", path.display());
    }
    if report.same {
        Ok(())
    } else {
        Err(format!(
            "{} reporter(s) differ between NetLogo and the native engine",
            report.different
        ))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_arguments() {
        let a = parse(&["m.nlogox", "exp", "--seeds", "30", "--report", "r.json"]).unwrap();
        assert_eq!(
            (a.model, a.experiment, a.seeds, a.report),
            (
                PathBuf::from("m.nlogox"),
                "exp".to_owned(),
                30,
                Some(PathBuf::from("r.json"))
            )
        );
        assert_eq!(parse(&["m.nlogox", "exp"]).unwrap().seeds, DEFAULT_SEEDS);
        assert!(parse(&["m.nlogox"]).is_err());
        assert!(parse(&["m.nlogox", "exp", "--seeds", "4"]).is_err());
        assert!(parse(&["m.nlogox", "exp", "--workers", "0"]).is_err());
        assert!(parse(&["m.nlogox", "exp", "--fast"]).is_err());
    }
}

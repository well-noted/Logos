//! Compare engines on Fire: the native engine against NetLogo passes,
//! and with one primitive changed on purpose (`random-float`, through the native engine's
//! `test-hooks` feature) it fails. Without NetLogo, the same gate on two native samples: the
//! engine against itself passes and against the changed engine fails.
//!
//! ```text
//! cargo test -p logos-experiment --release --test compare -- --include-ignored --nocapture
//! ```

use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};

use logos_engine_native::test_hooks::skew_random_float;
use logos_experiment::compare::{
    CompareOptions, Outcome, Progress, Report, compare_engines, compare_outcomes,
    run_seeded_native, seeded,
};
use logos_experiment::native::find_primitive_table;
use logos_experiment::runner::ExperimentSource;
use logos_syntax::Language;

/// The change to `random-float` is the whole process's, so the tests take turns.
static ONE_AT_A_TIME: Mutex<()> = Mutex::new(());

fn language() -> Arc<Language> {
    find_primitive_table(Path::new(env!("CARGO_MANIFEST_DIR")))
        .language()
        .expect("the table reads")
}

/// Fire from the conformance corpus with an experiment that runs to the model's own `stop`
/// and measures at the end.
fn fire() -> (tempfile::TempDir, ExperimentSource) {
    let corpus = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../corpus/conformance-models/Sample Models/Earth Science/Fire.nlogox");
    let text = std::fs::read_to_string(&corpus).expect("the corpus's Fire");
    let experiment = "<experiment name=\"burn\" repetitions=\"1\" sequentialRunOrder=\"true\" \
        runMetricsEveryStep=\"false\"><setup>setup</setup><go>go</go><metrics>\
        <metric>burned-trees</metric><metric>initial-trees</metric>\
        <metric>(burned-trees / initial-trees) * 100</metric><metric>count turtles</metric>\
        </metrics></experiment>";
    let text = if text.contains("</experiments>") {
        text.replace("</experiments>", &format!("{experiment}</experiments>"))
    } else {
        text.replace(
            "</model>",
            &format!("<experiments>{experiment}</experiments>\n</model>"),
        )
    };
    let dir = tempfile::tempdir().unwrap();
    let model = dir.path().join("Fire.nlogox");
    std::fs::write(&model, text).unwrap();
    let source = ExperimentSource {
        model,
        name: "burn".into(),
        file: None,
    };
    (dir, source)
}

fn options() -> CompareOptions<'static> {
    CompareOptions {
        seeds: 20,
        workers: 4,
        cancel: None,
    }
}

fn quiet(_: Progress) {}

fn outcome_of<'a>(report: &'a Report, reporter: &str) -> &'a Outcome {
    &report
        .reporters
        .iter()
        .find(|r| r.reporter == reporter)
        .unwrap_or_else(|| panic!("no {reporter} in {report:#?}"))
        .outcome
}

/// The gate without NetLogo: Fire on the native engine against itself at the same 20 seeds
/// passes, every run identical; against the engine with `random-float` changed it fails, on the
/// trees that burn and the trees there were.
#[test]
fn the_gate_passes_the_same_engine_and_fails_a_changed_one() {
    let _turn = ONE_AT_A_TIME.lock().unwrap_or_else(|e| e.into_inner());
    let (_dir, source) = fire();
    let language = language();
    let seeded = seeded(&source, 20).unwrap();
    let progress = Mutex::new(Vec::new());
    let record = |p: Progress| progress.lock().unwrap().push(p);
    skew_random_float(false);
    let a = run_seeded_native(&language, &seeded, &options(), &record).unwrap();
    let b = run_seeded_native(&language, &seeded, &options(), &quiet).unwrap();
    let report = compare_outcomes(&a, &b, &seeded.seeds).unwrap();
    println!("{}", report.text());
    assert!(report.same, "{}", report.text());
    assert_eq!((report.runs, report.identical_runs), (20, 20));
    assert_eq!(report.seeds, (1..=20).collect::<Vec<i64>>());
    // `count turtles` is 0 at every end: not a test.
    assert_eq!(outcome_of(&report, "count turtles"), &Outcome::Constant);
    // The runs differ from seed to seed, so the trees are tested.
    assert_eq!(outcome_of(&report, "burned-trees"), &Outcome::Same);
    let progress = progress.into_inner().unwrap();
    assert_eq!(progress.first().map(|p| (p.done, p.total)), Some((0, 20)));
    assert_eq!(progress.last().map(|p| (p.done, p.total)), Some((20, 20)));

    skew_random_float(true);
    let changed = run_seeded_native(&language, &seeded, &options(), &quiet);
    skew_random_float(false);
    let report = compare_outcomes(&a, &changed.unwrap(), &seeded.seeds).unwrap();
    println!("{}", report.text());
    assert!(!report.same, "{}", report.text());
    for reporter in ["burned-trees", "initial-trees"] {
        assert_eq!(
            outcome_of(&report, reporter),
            &Outcome::Different,
            "{}",
            report.text()
        );
    }
    assert!(report.verdict.starts_with("The engines differ"));
}

/// Too few seeds, too many, and an experiment the model lacks are refused before anything
/// runs.
#[test]
fn bad_requests_are_refused() {
    let (_dir, source) = fire();
    assert!(seeded(&source, 4).is_err());
    assert!(seeded(&source, 501).is_err());
    let missing = ExperimentSource {
        name: "nothing".into(),
        ..source.clone()
    };
    let e = seeded(&missing, 20).err().unwrap();
    assert!(e.to_string().contains("no experiment named nothing"), "{e}");
    // The copy is removed with its handle.
    let s = seeded(&source, 20).unwrap();
    let file = s.source.file.clone().unwrap();
    assert!(file.is_file());
    drop(s);
    assert!(!file.exists());
}

fn bridge() -> logos_bridge_client::Bridge {
    let jar = std::env::var_os("LOGOS_BRIDGE_JAR")
        .map(PathBuf::from)
        .unwrap_or_else(|| {
            Path::new(env!("CARGO_MANIFEST_DIR"))
                .join("../../bridge/build/libs/logos-bridge-0.0.0.jar")
        });
    let home = logos_bridge_client::find_netlogo_home("7.0.4")
        .expect("NetLogo 7.0.4 isn't installed; set LOGOS_NETLOGO_HOME");
    logos_bridge_client::Bridge::spawn(&logos_bridge_client::BridgeConfig::new(home, "7.0.4", jar))
        .expect("the bridge starts")
}

/// Compare engines on Fire, against NetLogo 7.0.4 at 20 seeds: the native engine passes (and
/// gives NetLogo's runs bit for bit); with `random-float` changed it fails.
#[test]
#[ignore = "needs NetLogo 7.0.4 and the bridge jar"]
fn fire_passes_compare_engines_and_a_changed_primitive_fails() {
    let _turn = ONE_AT_A_TIME.lock().unwrap_or_else(|e| e.into_inner());
    let (_dir, source) = fire();
    let language = language();
    let bridge = bridge();
    skew_random_float(false);
    let report = compare_engines(&bridge, &language, &source, &options(), &quiet).unwrap();
    println!("{}", report.text());
    assert!(report.same, "{}", report.text());
    assert_eq!(report.identical_runs, report.runs, "{}", report.text());
    assert!(report.tests >= 3, "{}", report.text());

    skew_random_float(true);
    let changed = compare_engines(&bridge, &language, &source, &options(), &quiet);
    skew_random_float(false);
    let report = changed.unwrap();
    println!("{}", report.text());
    assert!(!report.same, "{}", report.text());
    assert_eq!(
        outcome_of(&report, "burned-trees"),
        &Outcome::Different,
        "{}",
        report.text()
    );
    let _ = bridge.shutdown();
}

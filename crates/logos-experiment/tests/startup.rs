//! An experiment doesn't run the model's `startup`, as in NetLogo 7.0.4 headless (measured as a
//! black box: `netlogo-headless.sh --model startup.nlogox --experiment NAME --table FILE`, with
//! one thread and with two).
//!
//! In `data/startup.nlogox` it would set a slider's value, which `clear-all` keeps, and leave
//! turtles, a line in `log.txt` and a word in the global `trace`, which an experiment whose
//! setup clears nothing would find.

use std::path::Path;

use logos_experiment::native::{
    find_primitive_table, open_model, run_native, unsupported_primitives,
};
use logos_experiment::runner::{ExperimentSource, RunHooks, RunOptions};

struct NoHooks;

impl RunHooks for NoHooks {}

#[test]
fn an_experiment_does_not_run_startup() {
    let language = find_primitive_table(Path::new(env!("CARGO_MANIFEST_DIR")))
        .language()
        .expect("the table reads");
    let dir = tempfile::tempdir().unwrap();
    let model = dir.path().join("startup.nlogox");
    std::fs::write(&model, include_str!("data/startup.nlogox")).unwrap();
    // The last row of each run in NetLogo's tables with one thread: `trace`, `n` and the
    // number of turtles.
    let netlogo: [(&str, [[&str; 3]; 2]); 3] = [
        ("cleared", [["As Au ", "5", "0"], ["As Au ", "5", "0"]]),
        (
            "kept",
            [
                ["0setup go go ", "5", "0"],
                ["0setup go go setup go go ", "5", "0"],
            ],
        ),
        ("own-value", [["As Au ", "4", "0"], ["As Au ", "4", "0"]]),
    ];
    for (name, want) in netlogo {
        let source = ExperimentSource {
            model: model.clone(),
            name: name.into(),
            file: None,
        };
        let options = RunOptions {
            workers: 1,
            ..RunOptions::default()
        };
        let outcome = run_native(&language, &source, &options, &NoHooks).unwrap();
        let got: Vec<Vec<&str>> = outcome
            .runs
            .iter()
            .map(|r| {
                let last = r.result.measurements.last().unwrap();
                last.values.iter().map(|c| c.text.as_str()).collect()
            })
            .collect();
        assert_eq!(got, want, "{name}");
    }
    assert!(
        unsupported_primitives(&language, &model)
            .unwrap()
            .is_empty()
    );
    let log = dir.path().join("log.txt");
    assert!(!log.exists(), "startup ran");
    // Opening the model to use it does run it.
    open_model(&language, &model, 0).unwrap();
    assert!(log.exists());
}

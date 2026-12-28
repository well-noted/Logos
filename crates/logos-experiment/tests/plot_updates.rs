//! Which plot code runs in an experiment, with and without `--update-plots`, as in NetLogo
//! 7.0.4 headless (measured as a black box): without it only `tick` leaves the plots as they
//! are, in the experiment's own commands before and after the runs too. `reset-ticks`,
//! `setup-plots`, `update-plots` and `plot` do all they do with it.
//!
//! In `data/plot_updates.nlogox` each piece of the plots' code notes in the global `trace` that
//! it ran, some with a number it drew, and an experiment for each way to a plot's code
//! measures it at every step. `data/plot_updates.tsv` has NetLogo's tables: the experiment,
//! whether `--update-plots` was given, the run, the step and the metrics' values. Each came from
//!
//! ```text
//! netlogo-headless.sh --model plot_updates.nlogox --experiment NAME --table FILE --threads 1 [--update-plots]
//! ```

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use logos_experiment::native::{find_primitive_table, run_native};
use logos_experiment::runner::{ExperimentSource, RunHooks, RunOptions};

struct NoHooks;

impl RunHooks for NoHooks {}

fn data(name: &str) -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("tests/data")
        .join(name)
}

#[test]
fn plots_update_in_an_experiment_as_in_netlogo() {
    let language = find_primitive_table(Path::new(env!("CARGO_MANIFEST_DIR")))
        .language()
        .expect("the table reads");
    let recorded = std::fs::read_to_string(data("plot_updates.tsv")).unwrap();
    let mut tables: BTreeMap<(&str, bool), Vec<Vec<&str>>> = BTreeMap::new();
    for line in recorded.lines() {
        let mut cells = line.split('\t');
        let name = cells.next().unwrap();
        let update_plots = cells.next() == Some("on");
        tables
            .entry((name, update_plots))
            .or_default()
            .push(cells.collect());
    }
    assert_eq!(tables.len(), 20);
    let mut differ = Vec::new();
    for ((name, update_plots), want) in &tables {
        let source = ExperimentSource {
            model: data("plot_updates.nlogox"),
            name: (*name).into(),
            file: None,
        };
        let options = RunOptions {
            workers: 1,
            update_plots: *update_plots,
            ..RunOptions::default()
        };
        let outcome = run_native(&language, &source, &options, &NoHooks)
            .unwrap_or_else(|e| panic!("{name}: {e}"));
        let mut got: Vec<Vec<String>> = Vec::new();
        for run in &outcome.runs {
            for m in &run.result.measurements {
                let mut row = vec![run.result.run_number.to_string(), m.step.to_string()];
                row.extend(m.values.iter().map(|c| c.text.clone()));
                got.push(row);
            }
        }
        if got != *want {
            let first = got.iter().zip(want).find(|(g, w)| g != w);
            differ.push(format!(
                "{name}, update_plots {update_plots}: {first:?} (Logos, NetLogo)"
            ));
        }
    }
    assert!(differ.is_empty(), "{}", differ.join("\n"));
}

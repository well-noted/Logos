//! `logos run` on the native engine: the engine comes from `--engine` or the
//! project's `[engine] kind`, the results folder is the one NetLogo's runs write, a model the
//! native engine can't run is run on NetLogo, with the reason said, and without NetLogo's
//! primitive table the engine uses Logos's own.

use std::path::{Path, PathBuf};
use std::process::{Command, Output};

const MODEL: &str = r#"<?xml version="1.0" encoding="utf-8"?>
<model version="NetLogo 7.0.4" snapToGrid="true">
  <code><![CDATA[to setup
  clear-all
  create-turtles 3 [ setxy random-xcor random-ycor ]
  reset-ticks
end
to go
  ask turtles [ fd 1 ]
  tick
end]]></code>
  <widgets>
    <view x="0" y="0" width="100" height="100" patchSize="5.0" minPxcor="-5" maxPxcor="5" minPycor="-5" maxPycor="5" wrappingAllowedX="true" wrappingAllowedY="true"></view>
  </widgets>
  <info></info>
  <experiments>
    <experiment name="count" repetitions="2" sequentialRunOrder="true" runMetricsEveryStep="true" timeLimit="3">
      <setup>setup</setup>
      <go>go</go>
      <metrics><metric>count turtles</metric></metrics>
    </experiment>
  </experiments>
</model>"#;

/// NetLogo 7.0.4's primitive table as the recorder saved it, if this tree has it (it is never
/// published); without it the runs use Logos's own.
fn table() -> Option<PathBuf> {
    let path = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../corpus/reference/conformance/primitives.json");
    path.is_file().then_some(path)
}

fn project(model: &str, kind: &str) -> tempfile::TempDir {
    let dir = tempfile::tempdir().unwrap();
    std::fs::write(dir.path().join("m.nlogox"), model).unwrap();
    std::fs::write(
        dir.path().join("logos.toml"),
        format!("[project]\nmodel = \"m.nlogox\"\n\n[engine]\nkind = \"{kind}\"\n"),
    )
    .unwrap();
    dir
}

fn logos(args: &[&str], dir: &Path, table: Option<&Path>) -> Output {
    let mut c = Command::new(env!("CARGO_BIN_EXE_logos"));
    c.arg("run").args(args).arg(dir);
    match table {
        Some(t) => c.env("LOGOS_PRIMITIVES", t),
        None => c.env_remove("LOGOS_PRIMITIVES"),
    };
    // Neither NetLogo nor the bridge is needed on the native engine, and a run that falls back
    // must say why before it looks for them.
    c.env("LOGOS_NETLOGO_HOME", dir.join("no-netlogo"));
    c.output().unwrap()
}

fn text(o: &Output) -> String {
    format!(
        "{}{}",
        String::from_utf8_lossy(&o.stdout),
        String::from_utf8_lossy(&o.stderr)
    )
}

fn results(dir: &Path) -> PathBuf {
    std::fs::read_dir(dir.join("results"))
        .unwrap()
        .next()
        .unwrap()
        .unwrap()
        .path()
}

#[test]
fn the_projects_engine_kind_runs_the_experiment_natively() {
    let dir = project(MODEL, "native");
    let o = logos(&["count"], dir.path(), table().as_deref());
    let out = text(&o);
    assert!(o.status.success(), "{out}");
    assert!(out.contains("Running on the native engine."), "{out}");
    let folder = results(dir.path());
    let csv = std::fs::read_to_string(folder.join("table.csv")).unwrap();
    assert!(
        csv.contains("\"[run number]\",\"[step]\",\"count turtles\""),
        "{csv}"
    );
    assert!(
        csv.starts_with("\"Experiment results (Logos native-"),
        "{csv}"
    );
    // Two runs, each measured after setup and after each of 3 steps.
    assert_eq!(
        csv.lines()
            .filter(|l| l.starts_with("\"1\",") || l.starts_with("\"2\","))
            .count(),
        8
    );
    assert!(folder.join("results.parquet").is_file());
    let meta = std::fs::read_to_string(folder.join("experiment.json")).unwrap();
    assert!(meta.contains("native-"), "{meta}");
    // The engine's label isn't a NetLogo version.
    assert!(
        meta.contains("\"engineVersion\"") && !meta.contains("\"netlogoVersion\""),
        "{meta}"
    );
}

#[test]
fn the_option_beats_the_project_and_an_interrupted_run_resumes() {
    // The project says NetLogo; `--engine native` runs it natively.
    let dir = project(MODEL, "netlogo");
    let out_dir = dir.path().join("out");
    let o = Command::new(env!("CARGO_BIN_EXE_logos"))
        .args(["run", "count", "--engine", "native", "--out"])
        .arg(&out_dir)
        .arg(dir.path())
        .envs(table().map(|t| ("LOGOS_PRIMITIVES", t)))
        .output()
        .unwrap();
    assert!(o.status.success(), "{}", text(&o));
    // Take run 2 away, as an interrupted run would be, and resume it on the engine the results
    // were made on, whatever the project says.
    for entry in std::fs::read_dir(out_dir.join("runs")).unwrap() {
        let path = entry.unwrap().path();
        if path.file_name().unwrap().to_string_lossy().contains('2') {
            std::fs::remove_file(path).unwrap();
        }
    }
    let o = Command::new(env!("CARGO_BIN_EXE_logos"))
        .args(["run", "--resume"])
        .arg(&out_dir)
        .envs(table().map(|t| ("LOGOS_PRIMITIVES", t)))
        .output()
        .unwrap();
    let out = text(&o);
    assert!(o.status.success(), "{out}");
    assert!(
        out.contains("Resuming count: 1 of 2 runs already done"),
        "{out}"
    );
}

#[test]
fn a_model_the_native_engine_cannot_run_goes_to_netlogo_with_the_reason() {
    let linked = MODEL.replace(
        "to go\n",
        "to add-client\n  __hubnet-create-client\nend\nto go\n",
    );
    let dir = project(&linked, "native");
    let o = logos(&["count"], dir.path(), table().as_deref());
    let out = text(&o);
    assert!(
        out.contains(
            "Running on NetLogo instead of the native engine: the native engine doesn't support"
        ),
        "{out}"
    );
    assert!(out.contains("__hubnet-create-client"), "{out}");
    // With the option the run is refused instead.
    let o = logos(
        &["count", "--engine", "native"],
        dir.path(),
        table().as_deref(),
    );
    let out = text(&o);
    assert!(!o.status.success());
    assert!(out.contains("native engine doesn't support"), "{out}");
    assert!(!out.contains("Running on NetLogo instead"), "{out}");
}

/// a model the native engine runs, until a run reaches something the engine lacks; the
/// run stops and says how to run the experiment on NetLogo.
#[test]
fn a_run_that_reaches_what_the_native_engine_lacks_says_how_to_rerun_on_netlogo() {
    // `run` compiles its text when it runs, so the model's label can't see the primitive.
    let late = MODEL.replace(
        "  tick\n",
        "  if ticks = 1 [ run \"__hubnet-create-client\" ]\n  tick\n",
    );
    let dir = project(&late, "native");
    let o = logos(&["count"], dir.path(), table().as_deref());
    let out = text(&o);
    assert!(!o.status.success(), "{out}");
    assert!(out.contains("Running on the native engine."), "{out}");
    assert!(out.contains("the native engine stopped at run "), "{out}");
    assert!(
        out.contains("__HUBNET-CREATE-CLIENT is not supported by the native engine yet"),
        "{out}"
    );
    assert!(
        out.contains("NetLogo runs this model. To run the experiment there: logos run ")
            && out.contains("\"count\" --engine netlogo"),
        "{out}"
    );
}

#[test]
fn without_netlogos_table_the_run_uses_logos_own() {
    let dir = project(MODEL, "native");
    // The temporary folder is outside the repository, so the saved table isn't found and the
    // built-in one is used: the run needs no NetLogo.
    let o = logos(&["count"], dir.path(), None);
    let out = text(&o);
    assert!(o.status.success(), "{out}");
    assert!(out.contains("Running on the native engine."), "{out}");
    let csv = std::fs::read_to_string(results(dir.path()).join("table.csv")).unwrap();
    assert!(
        csv.contains("\"[run number]\",\"[step]\",\"count turtles\""),
        "{csv}"
    );
}

#[test]
fn a_run_records_whether_it_had_netlogos_reporter_input_bug() {
    let model = MODEL
        .replace("to setup\n", "to-report seen\n  if true [ let n 100 ]\n  report sum map [ [n] -> n ] [1 2]\nend\nto setup\n")
        .replace("<metric>count turtles</metric>", "<metric>seen</metric>");
    for (flag, on, value) in [
        (None, true, "\"200\""),
        (Some("--no-netlogo-let-quirk"), false, "\"3\""),
    ] {
        let dir = project(&model, "native");
        let mut args = vec!["count"];
        args.extend(flag);
        let o = logos(&args, dir.path(), table().as_deref());
        let out = text(&o);
        assert!(o.status.success(), "{out}");
        let folder = results(dir.path());
        let csv = std::fs::read_to_string(folder.join("table.csv")).unwrap();
        assert!(csv.contains(value), "{csv}");
        let meta = std::fs::read_to_string(folder.join("experiment.json")).unwrap();
        let meta: serde_json::Value = serde_json::from_str(&meta).unwrap();
        assert_eq!(meta["provenance"]["netlogoLetQuirk"], on, "{meta}");
        for entry in std::fs::read_dir(folder.join("runs")).unwrap() {
            let run = std::fs::read_to_string(entry.unwrap().path()).unwrap();
            assert!(
                run.contains(&format!("\"netlogoLetQuirk\": {on}"))
                    || run.contains(&format!("\"netlogoLetQuirk\":{on}")),
                "{run}"
            );
        }
        assert_eq!(out.contains("reporter input bug is off"), !on, "{out}");
    }
}

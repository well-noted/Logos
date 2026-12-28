//! The native engine as the host's `Engine`: commands, runs and reporters in a
//! model's own world, and a model it can't open refused by name.

use std::path::{Path, PathBuf};
use std::sync::Arc;

use logos_capabilities::engine::{Access, ExperimentProgress, RunRequest};
use logos_capabilities::native_engine::{ExperimentRunner, NativeEngine};
use logos_capabilities::{CallError, Engine};
use logos_experiment::native::find_primitive_table;

const MODEL: &str = r#"<?xml version="1.0" encoding="utf-8"?>
<model version="NetLogo 7.0.4" snapToGrid="true">
  <code><![CDATA[globals [ total ]
to setup
  clear-all
  create-turtles 4 [ setxy random-xcor random-ycor ]
  reset-ticks
end
to go
  ask turtles [ fd 1 rt random 30 ]
  tick
  if ticks >= 20 [ stop ]
end
to say-hello
  print "hello"
end]]></code>
  <widgets>
    <view x="0" y="0" width="100" height="100" patchSize="5.0" minPxcor="-10" maxPxcor="10" minPycor="-10" maxPycor="10" wrappingAllowedX="true" wrappingAllowedY="true"></view>
  </widgets>
  <info></info>
</model>"#;

struct NoExperiments;

impl ExperimentRunner for NoExperiments {
    fn start(
        &self,
        _: &Path,
        _: &str,
        _: Option<usize>,
        _: bool,
        _: &str,
    ) -> Result<String, CallError> {
        Ok("e1".into())
    }
    fn progress(&self, _: &str) -> Result<ExperimentProgress, CallError> {
        Err(CallError::not_found("none"))
    }
    fn stop(&self, _: &str) -> Result<(), CallError> {
        Ok(())
    }
}

fn engine() -> NativeEngine {
    let table = find_primitive_table(Path::new(env!("CARGO_MANIFEST_DIR")));
    NativeEngine::new(table.language().unwrap(), Arc::new(NoExperiments))
}

fn model(dir: &tempfile::TempDir, text: &str) -> PathBuf {
    let path = dir.path().join("m.nlogox");
    std::fs::write(&path, text).unwrap();
    path
}

fn request(command: &str, ticks: Option<u64>, until: Option<&str>) -> RunRequest {
    serde_json::from_value(serde_json::json!({
        "command": command, "ticks": ticks, "until": until,
    }))
    .unwrap()
}

#[test]
fn commands_runs_and_reporters_share_the_models_world() {
    let dir = tempfile::tempdir().unwrap();
    let path = model(&dir, MODEL);
    let e = engine();

    let r = e.command(&path, "setup", "test").unwrap();
    assert_eq!(r.ticks, Some(0.0));
    let r = e.command(&path, "say-hello", "test").unwrap();
    assert_eq!(r.output.trim(), "hello");
    // Output is handed out once.
    assert_eq!(e.command(&path, "setup", "test").unwrap().output, "");

    let run = e.run(&path, &request("go", Some(5), None), "test").unwrap();
    assert_eq!(
        (run.iterations, run.reason.as_str(), run.ticks),
        (5, "ticks", Some(5.0))
    );

    let run = e
        .run(&path, &request("go", Some(100), Some("ticks >= 8")), "test")
        .unwrap();
    assert_eq!((run.iterations, run.reason.as_str()), (3, "condition"));

    // `go` stops itself at tick 20.
    let run = e
        .run(&path, &request("go", Some(100), None), "test")
        .unwrap();
    assert_eq!(run.reason, "stopped");
    assert_eq!(run.ticks, Some(20.0));

    let seen = e
        .observe(
            &path,
            &["count turtles".into(), "ticks".into(), "1 / 0".into()],
            Access::Run,
        )
        .unwrap();
    assert_eq!(seen[0].value.as_deref(), Some("4"));
    assert_eq!(seen[1].value.as_deref(), Some("20"));
    assert!(seen[2].error.is_some());
}

#[test]
fn reading_the_model_never_changes_the_run() {
    let dir = tempfile::tempdir().unwrap();
    let path = model(&dir, MODEL);
    let (a, b) = (engine(), engine());
    for e in [&a, &b] {
        e.command(&path, "random-seed 7", "t").unwrap();
        e.command(&path, "setup", "t").unwrap();
    }
    a.run(&path, &request("go", Some(10), None), "t").unwrap();
    for _ in 0..3 {
        b.observe(&path, &["random 1000".into()], Access::Run)
            .unwrap();
    }
    b.run(&path, &request("go", Some(10), None), "t").unwrap();
    let positions = |e: &NativeEngine| {
        e.observe(&path, &["[xcor] of turtles".into()], Access::Run)
            .unwrap()[0]
            .value
            .clone()
    };
    assert_eq!(positions(&a), positions(&b));
}

#[test]
fn a_model_with_a_missing_primitive_is_refused_by_name() {
    let dir = tempfile::tempdir().unwrap();
    let path = model(
        &dir,
        &MODEL.replace(
            "to go\n",
            "to add-client\n  __hubnet-create-client\nend\nto go\n",
        ),
    );
    let err = engine().command(&path, "setup", "t").unwrap_err();
    assert!(
        err.message.contains("native engine doesn't support"),
        "{}",
        err.message
    );
}

#[test]
fn there_is_no_view_and_apply_reopens_the_model() {
    let dir = tempfile::tempdir().unwrap();
    let path = model(&dir, MODEL);
    let e = engine();
    assert!(e.snapshot(&path, Access::Run).is_err());
    e.command(&path, "setup", "t").unwrap();
    let dry = e.apply(&path, true, "t").unwrap();
    assert!(!dry.applied && !dry.losses.is_empty());
    let done = e.apply(&path, false, "t").unwrap();
    assert!(done.applied);
    // The world started again: no ticks until setup.
    assert_eq!(e.command(&path, "setup", "t").unwrap().ticks, Some(0.0));
    std::fs::write(&path, MODEL.replace("to say-hello", "to say-hello bad")).unwrap();
    let bad = e.apply(&path, false, "t").unwrap();
    assert!(!bad.applied && !bad.errors.is_empty());
}

#[test]
fn experiments_go_to_the_hosts_runner() {
    let e = engine();
    assert_eq!(
        e.experiment_start(Path::new("m.nlogox"), "x", None, false, "t")
            .unwrap(),
        "e1"
    );
}

/// A read by a session that may not run the model opens it without `startup`, which runs once
/// before the first call that may.
#[test]
fn reading_only_leaves_startup_for_the_first_call_that_runs() {
    let dir = tempfile::tempdir().unwrap();
    let text = MODEL.replace(
        "to setup",
        "to startup set total total + 5 end\nto-report double report total * 2 end\nto setup",
    );
    let path = model(&dir, &text);
    let e = engine();
    let ask = |access: Access| -> Vec<Result<String, String>> {
        e.observe(&path, &["total".into(), "double".into()], access)
            .unwrap()
            .into_iter()
            .map(|o| o.value.ok_or_else(|| o.error.unwrap()))
            .collect()
    };
    let read = ask(Access::Read);
    assert_eq!(read[0], Ok("0".into()));
    assert!(
        read[1]
            .as_ref()
            .is_err_and(|e| e.starts_with("`double` is one of the model's procedures")),
        "{read:?}"
    );
    for _ in 0..2 {
        assert_eq!(ask(Access::Run), [Ok("5".into()), Ok("10".into())]);
    }
    assert_eq!(ask(Access::Read)[0], Ok("5".into()));
}

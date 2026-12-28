//! Helpers shared by the capability tests.
#![allow(dead_code)]

use std::collections::VecDeque;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};

use logos_capabilities::engine::{
    Access, ApplyResult, CommandResult, ExperimentProgress, Observed, RunRequest, RunResult,
};
use logos_capabilities::proposals::ProposalStore;
use logos_capabilities::{
    ActivityEntry, AiSettings, Approval, ApprovalRequest, CallError, ChartApproval, ChartEdited,
    Engine, Host, Layer,
};
use logos_project::check::Environment;
use serde_json::Value;

pub fn repo() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../..")
}

/// Secrets named `SET_*` are set; there is no Python or NetLogo.
pub struct Env;

impl Environment for Env {
    fn run_python(&self, _: &str, _: &[&str]) -> Option<String> {
        None
    }
    fn has_secret(&self, name: &str) -> bool {
        name.starts_with("SET_")
    }
    fn netlogo_home(&self, _: &str) -> Option<PathBuf> {
        None
    }
}

/// A copy of AA4 (the corpus files are fixtures and stay untouched).
pub fn aa4() -> tempfile::TempDir {
    let dir = tempfile::tempdir().unwrap();
    let src = repo().join("corpus/own/aa4-combined");
    std::fs::copy(
        src.join("AA4-Combined.nlogox"),
        dir.path().join("AA4-Combined.nlogox"),
    )
    .unwrap();
    std::fs::create_dir(dir.path().join("data")).unwrap();
    for f in std::fs::read_dir(src.join("data")).unwrap() {
        let f = f.unwrap().path();
        std::fs::copy(&f, dir.path().join("data").join(f.file_name().unwrap())).unwrap();
    }
    dir
}

pub fn call(layer: &Layer, session: u64, name: &str, params: Value) -> Value {
    layer
        .call(session, name, params)
        .unwrap_or_else(|e| panic!("{name}: {e:?}"))
}

/// What the fake engine was asked to do: (operation, model file name, detail, actor).
pub type Calls = Arc<Mutex<Vec<(String, String, String, String)>>>;

/// An engine that records what it is asked and answers with fixed values.
pub struct FakeEngine(pub Calls);

impl FakeEngine {
    fn log(&self, op: &str, model: &Path, detail: &str, actor: &str) {
        self.0.lock().unwrap().push((
            op.into(),
            model.file_name().unwrap().to_string_lossy().into(),
            detail.into(),
            actor.into(),
        ));
    }
}

impl Engine for FakeEngine {
    fn command(
        &self,
        model: &Path,
        command: &str,
        actor: &str,
    ) -> Result<CommandResult, CallError> {
        self.log("command", model, command, actor);
        Ok(CommandResult {
            output: format!("ran {command}\n"),
            ticks: Some(0.0),
        })
    }
    fn run(&self, model: &Path, r: &RunRequest, actor: &str) -> Result<RunResult, CallError> {
        self.log("run", model, &r.command, actor);
        Ok(RunResult {
            iterations: r.ticks.unwrap_or(1),
            reason: "ticks".into(),
            ticks: r.ticks.map(|t| t as f64),
            error: None,
            output: String::new(),
        })
    }
    fn observe(
        &self,
        model: &Path,
        reporters: &[String],
        access: Access,
    ) -> Result<Vec<Observed>, CallError> {
        self.log(
            "observe",
            model,
            &reporters.join(";"),
            &format!("{access:?}"),
        );
        Ok(reporters
            .iter()
            .map(|r| Observed {
                reporter: r.clone(),
                value: Some("42".into()),
                error: None,
            })
            .collect())
    }
    fn snapshot(&self, model: &Path, access: Access) -> Result<Vec<u8>, CallError> {
        self.log("snapshot", model, "", &format!("{access:?}"));
        Ok(b"\x89PNG".to_vec())
    }
    fn apply(&self, model: &Path, dry_run: bool, actor: &str) -> Result<ApplyResult, CallError> {
        self.log("apply", model, &dry_run.to_string(), actor);
        Ok(ApplyResult {
            applied: !dry_run,
            losses: vec!["global x".into()],
            errors: Vec::new(),
        })
    }
    fn experiment_start(
        &self,
        model: &Path,
        experiment: &str,
        workers: Option<usize>,
        resume: bool,
        actor: &str,
    ) -> Result<String, CallError> {
        self.log(
            "experiment_start",
            model,
            &format!("{experiment} {workers:?} {resume}"),
            actor,
        );
        Ok("e1".into())
    }
    fn experiment_progress(&self, id: &str) -> Result<ExperimentProgress, CallError> {
        Ok(ExperimentProgress {
            state: "running".into(),
            done: 1,
            failed: 0,
            total: 2,
            results: format!("results/{id}"),
        })
    }
    fn experiment_stop(&self, _: &str) -> Result<(), CallError> {
        Ok(())
    }
}

/// A host like the app's: the user's AI settings, an approver with queued answers (none
/// left means no one to ask), the Activity log, and a fake engine.
pub struct TestHost {
    pub ai: AiSettings,
    pub answers: Mutex<VecDeque<Approval>>,
    pub asked: Arc<Mutex<Vec<ApprovalRequest>>>,
    pub activity: Arc<Mutex<Vec<ActivityEntry>>>,
    pub engine: Option<FakeEngine>,
    /// Like the app, a canvas for proposed chart edits, when set.
    pub proposals: Option<Arc<ProposalStore>>,
    pub chart: Arc<Mutex<ChartApproval>>,
    /// The chart edits capabilities made, as the app's Undo history gets them.
    pub chart_edits: Arc<Mutex<Vec<ChartEdited>>>,
}

impl TestHost {
    pub fn new() -> TestHost {
        TestHost {
            ai: AiSettings::default(),
            answers: Mutex::new(VecDeque::new()),
            asked: Arc::default(),
            activity: Arc::default(),
            engine: None,
            proposals: None,
            chart: Arc::default(),
            chart_edits: Arc::default(),
        }
    }
}

impl Host for TestHost {
    fn text(&self, path: &Path) -> Option<String> {
        std::fs::read_to_string(path).ok()
    }
    fn language(&self, _: &[String]) -> Option<Arc<logos_syntax::Language>> {
        None
    }
    fn compile(&self, _: &Path, _: &str) -> Option<Vec<logos_protocol::ModelError>> {
        None
    }
    fn environment(&self, _: &Path) -> Box<dyn Environment + '_> {
        Box::new(Env)
    }
    fn ai(&self) -> AiSettings {
        self.ai.clone()
    }
    fn edit_model(
        &self,
        model: &Path,
        _actor: &str,
        edit: logos_capabilities::host::ModelEdit,
    ) -> Result<(String, String), CallError> {
        logos_capabilities::host::edit_file(model, edit)
    }
    fn approve(&self, request: &ApprovalRequest) -> Option<Approval> {
        self.asked.lock().unwrap().push(request.clone());
        self.answers.lock().unwrap().pop_front()
    }
    fn record(&self, entry: ActivityEntry) {
        self.activity.lock().unwrap().push(entry);
    }
    fn activity(&self) -> Vec<ActivityEntry> {
        self.activity.lock().unwrap().clone()
    }
    fn engine(&self) -> Option<&dyn Engine> {
        self.engine.as_ref().map(|e| e as &dyn Engine)
    }
    fn proposals(&self) -> Option<&ProposalStore> {
        self.proposals.as_deref()
    }
    fn chart_approval(&self) -> ChartApproval {
        self.chart.lock().unwrap().clone()
    }
    fn chart_edited(&self, _model: &Path, edit: &ChartEdited) {
        self.chart_edits.lock().unwrap().push(edit.clone());
    }
}

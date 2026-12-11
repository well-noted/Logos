//! Compare engines in the experiment editor: the experiment runs on the
//! native engine and on NetLogo at the same N seeds, and the statistical gate says, reporter by
//! reporter, whether the two give the same distributions (`logos_experiment::compare`). It
//! runs in the background like an experiment, with its progress and a Stop; the report is kept
//! for the editor to show.

use std::collections::BTreeMap;
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, LazyLock, Mutex};
use std::time::Instant;

use logos_bridge_client::{Bridge, BridgeConfig};
use logos_experiment::compare::{
    CompareError, CompareOptions, Engine, MIN_SEEDS, Progress, Report, compare_engines,
};
use logos_experiment::runner::ExperimentSource;
use serde::Serialize;

use crate::session::{AppError, AppResult};
use crate::state::{CoreState, blocking};

/// One comparison as the editor shows it.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ComparisonView {
    pub id: u64,
    pub experiment: String,
    /// `running`, `stopping`, then `finished`, `stopped` or `failed`.
    pub state: String,
    /// The engine running now, and how many of its runs are done.
    pub engine: Option<Engine>,
    pub done: usize,
    pub total: usize,
    pub elapsed: f64,
    pub report: Option<Report>,
    pub error: Option<String>,
}

struct Comparison {
    view: Mutex<ComparisonView>,
    cancel: AtomicBool,
    started: Instant,
}

/// The comparison's work: given the cancel flag and a progress callback, the report.
type Work =
    Box<dyn FnOnce(&AtomicBool, &(dyn Fn(Progress) + Sync)) -> Result<Report, CompareError> + Send>;

/// The comparisons started by the app.
#[derive(Default)]
pub struct Comparisons {
    next: AtomicU64,
    all: Mutex<BTreeMap<u64, Arc<Comparison>>>,
}

static COMPARISONS: LazyLock<Comparisons> = LazyLock::new(Comparisons::default);

impl Comparisons {
    pub fn get(&self, id: u64) -> AppResult<ComparisonView> {
        let all = self.all.lock().unwrap();
        let c = all
            .get(&id)
            .ok_or_else(|| AppError::new(format!("no comparison {id}")))?;
        let mut v = c.view.lock().unwrap().clone();
        if matches!(v.state.as_str(), "running" | "stopping") {
            v.elapsed = c.started.elapsed().as_secs_f64();
        }
        Ok(v)
    }

    pub fn stop(&self, id: u64) -> AppResult<()> {
        let all = self.all.lock().unwrap();
        let c = all
            .get(&id)
            .ok_or_else(|| AppError::new(format!("no comparison {id}")))?;
        c.cancel.store(true, Ordering::SeqCst);
        let mut v = c.view.lock().unwrap();
        if v.state == "running" {
            v.state = "stopping".into();
        }
        Ok(())
    }

    /// Runs `work` on a thread of its own; its progress and its end go in the view.
    fn spawn(&self, experiment: String, work: Work) -> AppResult<u64> {
        let id = self.next.fetch_add(1, Ordering::SeqCst) + 1;
        let c = Arc::new(Comparison {
            view: Mutex::new(ComparisonView {
                id,
                experiment,
                state: "running".into(),
                engine: None,
                done: 0,
                total: 0,
                elapsed: 0.0,
                report: None,
                error: None,
            }),
            cancel: AtomicBool::new(false),
            started: Instant::now(),
        });
        self.all.lock().unwrap().insert(id, c.clone());
        std::thread::Builder::new()
            .name(format!("logos-compare-{id}"))
            .spawn(move || {
                let progress = |p: Progress| {
                    let mut v = c.view.lock().unwrap();
                    (v.engine, v.done, v.total) = (Some(p.engine), p.done, p.total);
                };
                let result = work(&c.cancel, &progress);
                let mut v = c.view.lock().unwrap();
                v.elapsed = c.started.elapsed().as_secs_f64();
                match result {
                    Ok(report) => {
                        v.state = "finished".into();
                        v.report = Some(report);
                    }
                    Err(CompareError::Cancelled) => v.state = "stopped".into(),
                    Err(e) => {
                        v.state = "failed".into();
                        v.error = Some(e.to_string());
                    }
                }
            })
            .map_err(|e| AppError::new(e.to_string()))?;
        Ok(id)
    }
}

/// What a comparison needs: the model file (saved), the experiment, the seeds and NetLogo's
/// bridge configuration (`None` when NetLogo wasn't found).
pub struct Start {
    pub model: PathBuf,
    pub experiment: String,
    pub seeds: usize,
    pub workers: usize,
    pub config: Option<BridgeConfig>,
}

/// Checks that both engines can run the model, then starts the comparison.
pub fn start(comparisons: &Comparisons, req: Start) -> AppResult<u64> {
    if req.seeds < MIN_SEEDS {
        return Err(AppError::new(format!(
            "Compare engines needs at least {MIN_SEEDS} seeds."
        )));
    }
    let config = req.config.ok_or_else(|| {
        AppError::new(
            "Compare engines runs the experiment on NetLogo too, and NetLogo wasn't found. \
             Install NetLogo 7.0.4 or choose its folder in Settings.",
        )
    })?;
    let dir = req
        .model
        .parent()
        .ok_or_else(|| AppError::new("the model has no folder"))?;
    let language = logos_experiment::native::select(true, true, dir, &req.model, None)
        .map_err(|why| AppError::new(format!("The native engine can't run this model: {why}.")))?
        .native
        .ok_or_else(|| AppError::new("The native engine can't run this model."))?;
    let source = ExperimentSource {
        model: req.model,
        name: req.experiment.clone(),
        file: None,
    };
    let (seeds, workers) = (req.seeds, req.workers);
    comparisons.spawn(
        req.experiment,
        Box::new(move |cancel, progress| {
            let bridge = Bridge::spawn(&config).map_err(|e| {
                CompareError::Setup(format!("NetLogo's bridge failed to start: {e}"))
            })?;
            let options = CompareOptions {
                seeds,
                workers,
                cancel: Some(cancel),
            };
            let result = compare_engines(&bridge, &language, &source, &options, progress);
            let _ = bridge.shutdown();
            result
        }),
    )
}

#[tauri::command]
pub async fn compare_start(
    core: CoreState<'_>,
    id: u64,
    name: String,
    seeds: usize,
) -> AppResult<u64> {
    let core = core.inner().clone();
    blocking(move || {
        let s = core.sessions()?;
        let session = s.get(id)?;
        if session.is_dirty() {
            return Err(AppError::new(
                "Save the model first: Compare engines runs the model file as it is on disk.",
            ));
        }
        let req = Start {
            model: session.path.clone(),
            experiment: name,
            seeds,
            workers: crate::experiments::default_workers(),
            config: core.netlogo_config(),
        };
        start(&COMPARISONS, req)
    })
    .await
}

#[tauri::command]
pub fn compare_status(id: u64) -> AppResult<ComparisonView> {
    COMPARISONS.get(id)
}

#[tauri::command]
pub fn compare_stop(id: u64) -> AppResult<()> {
    COMPARISONS.stop(id)
}

#[cfg(test)]
mod tests {
    use std::time::Duration;

    use super::*;

    fn wait(c: &Comparisons, id: u64) -> ComparisonView {
        for _ in 0..500 {
            let v = c.get(id).unwrap();
            if !matches!(v.state.as_str(), "running" | "stopping") {
                return v;
            }
            std::thread::sleep(Duration::from_millis(10));
        }
        panic!("comparison {id} didn't end");
    }

    /// Progress shows in the view while the work runs, Stop reaches the work, and a stopped
    /// comparison ends as stopped with no report; a failure keeps its message.
    #[test]
    fn progress_stop_and_failure_show_in_the_view() {
        let c = Comparisons::default();
        let (go_on, wait_here) = std::sync::mpsc::channel::<()>();
        let id = c
            .spawn(
                "burn".into(),
                Box::new(move |cancel, progress| {
                    progress(Progress {
                        engine: Engine::Native,
                        done: 3,
                        total: 20,
                    });
                    wait_here.recv().unwrap();
                    assert!(cancel.load(Ordering::SeqCst), "Stop reaches the work");
                    Err(CompareError::Cancelled)
                }),
            )
            .unwrap();
        let mut v = c.get(id).unwrap();
        for _ in 0..500 {
            if v.done == 3 {
                break;
            }
            std::thread::sleep(Duration::from_millis(10));
            v = c.get(id).unwrap();
        }
        assert_eq!((v.engine, v.done, v.total), (Some(Engine::Native), 3, 20));
        c.stop(id).unwrap();
        assert_eq!(c.get(id).unwrap().state, "stopping");
        go_on.send(()).unwrap();
        let v = wait(&c, id);
        assert_eq!(v.state, "stopped");
        assert!(v.report.is_none() && v.error.is_none());

        let id = c
            .spawn(
                "burn".into(),
                Box::new(|_, _| Err(CompareError::Setup("no experiment named burn".into()))),
            )
            .unwrap();
        let v = wait(&c, id);
        assert_eq!(v.state, "failed");
        assert_eq!(v.error.as_deref(), Some("no experiment named burn"));
        assert!(c.get(99).is_err());
    }

    /// Without NetLogo, or with too few seeds, nothing starts and the message says why.
    #[test]
    fn a_comparison_needs_netlogo_and_enough_seeds() {
        let c = Comparisons::default();
        let req = |seeds| Start {
            model: PathBuf::from("m.nlogox"),
            experiment: "e".into(),
            seeds,
            workers: 1,
            config: None,
        };
        let e = start(&c, req(20)).err().unwrap();
        assert!(e.message.contains("NetLogo wasn't found"), "{}", e.message);
        let e = start(&c, req(3)).err().unwrap();
        assert!(e.message.contains("at least 5 seeds"), "{}", e.message);
        assert!(c.all.lock().unwrap().is_empty());
    }
}

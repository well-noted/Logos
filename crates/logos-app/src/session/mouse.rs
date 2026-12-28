//! The view's mouse and a run's journal, on the native engine.
//!
//! The front end sends the pointer over the 2D view ([`Sessions::mouse`]); the bridge gives it
//! to the model at once, so the mouse primitives see it even in code that is waiting on
//! `mouse-down?`. A run's journal (`logos_native_bridge::journal`) starts at each setup that
//! the front end marks ([`Sessions::journal_start`]). It keeps the commands, the iterations of
//! each run and what the mouse reads saw. [`Sessions::replay`] makes that run again from the
//! same start, in the open model's view, and checks that it ended exactly as the journal's did.
//! A recording of the view keeps the journal beside its file ([`run_file_path`]), so the run
//! can be replayed later.
//!
//! On NetLogo none of this is there yet: the mouse primitives report what NetLogo's headless
//! workspace reports (false, false, 0 and 0) and there is no journal.

use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::Ordering;
use std::time::Duration;

use logos_project::EngineKind;
use logos_protocol::RunOptions;
use serde_json::{Value as Json, json};
use sha2::{Digest, Sha256};

use super::{AppError, AppResult, ForeverRun, Session, Sessions};

const JOURNAL_TIMEOUT: Duration = Duration::from_secs(30);

/// The file a recording's journal goes in: beside the recording, `<file>.run.json`.
pub fn run_file_path(recording: &Path) -> PathBuf {
    let mut name = recording.as_os_str().to_owned();
    name.push(".run.json");
    PathBuf::from(name)
}

/// The SHA-256 of the code a journal was made with, which a replay from a file checks.
fn code_hash(code: &str) -> String {
    format!("{:x}", Sha256::digest(code.as_bytes()))
}

/// A journal's steps as a replay must make them again: what ran and how many iterations, not
/// why a run ended (a replay runs exactly that many) and not runs with none.
fn comparable_steps(journal: &Json) -> Vec<Json> {
    journal["steps"]
        .as_array()
        .into_iter()
        .flatten()
        .filter(|s| s.get("run").is_none() || s["iterations"].as_u64().unwrap_or(0) > 0)
        .map(|s| {
            let mut s = s.clone();
            if let Some(o) = s.as_object_mut() {
                o.remove("end");
            }
            s
        })
        .collect()
}

/// Whether a replay ended exactly as the journal did, and if not, what differs.
pub fn compare(recorded: &Json, replayed: &Json) -> Result<(), String> {
    if comparable_steps(recorded) != comparable_steps(replayed) {
        return Err("the replay didn't run the same commands and iterations".into());
    }
    if recorded["mouse"] != replayed["mouse"] || recorded["mouseReads"] != replayed["mouseReads"] {
        return Err("the model read the mouse differently in the replay".into());
    }
    if recorded["end"]["hash"] != replayed["end"]["hash"] {
        return Err("the world at the end of the replay differs from the run's".into());
    }
    Ok(())
}

impl Sessions {
    fn native(&self, id: u64) -> AppResult<Arc<Session>> {
        let s = self.get(id)?;
        if s.engine != EngineKind::Native {
            return Err(AppError::new(
                "Clicks in the view and replaying a run work on the native engine; this model runs on NetLogo.",
            ));
        }
        Ok(s)
    }

    /// The pointer over the model's 2D view: whether it is inside the view, whether the
    /// primary button is held, and where, in world coordinates. Nothing on NetLogo.
    pub fn mouse(&self, id: u64, inside: bool, down: bool, x: f64, y: f64) -> AppResult<()> {
        let s = self.get(id)?;
        if s.engine != EngineKind::Native {
            return Ok(());
        }
        s.bridge.call(
            "workspace.mouse",
            json!({ "workspace": s.workspace(), "inside": inside, "down": down, "x": x, "y": y }),
            Duration::from_secs(5),
        )?;
        Ok(())
    }

    /// Starts a new journal of the model's run (at setup). Nothing on NetLogo.
    pub fn journal_start(&self, id: u64) -> AppResult<()> {
        let s = self.get(id)?;
        if s.engine != EngineKind::Native || s.replaying.load(Ordering::SeqCst) {
            return Ok(());
        }
        s.bridge.call(
            "workspace.journal",
            json!({ "workspace": s.workspace(), "action": "start" }),
            JOURNAL_TIMEOUT,
        )?;
        Ok(())
    }

    /// The run's journal so far, with the model's file name and the hash of its code.
    pub fn journal(&self, id: u64) -> AppResult<Json> {
        let s = self.native(id)?;
        let mut j = s
            .bridge
            .call(
                "workspace.journal",
                json!({ "workspace": s.workspace(), "action": "take" }),
                JOURNAL_TIMEOUT,
            )
            .map_err(|_| {
                AppError::new("There is no run to replay yet: press setup, then run the model.")
            })?;
        j["model"] = json!(s.path.file_name().map(|n| n.to_string_lossy().into_owned()));
        j["codeSha256"] = json!(code_hash(&s.doc.lock().unwrap().applied_code));
        Ok(j)
    }

    /// Writes the run's journal beside a recording of it (`<file>.run.json`). Quietly does
    /// nothing when there is none (NetLogo, or no setup since the model opened).
    pub fn keep_journal_beside(&self, id: u64, recording: &Path) {
        if let Ok(j) = self.journal(id)
            && let Ok(text) = serde_json::to_string_pretty(&j)
        {
            let _ = std::fs::write(run_file_path(recording), text);
        }
    }

    /// Reads a journal from a file a recording left.
    pub fn read_journal(path: &Path) -> AppResult<Json> {
        let text = std::fs::read_to_string(path)
            .map_err(|e| AppError::new(format!("{}: {e}", path.display())))?;
        let j: Json = serde_json::from_str(&text).map_err(|e| {
            AppError::new(format!("{} is not a run's journal: {e}", path.display()))
        })?;
        if j["version"] != json!(1) || !j["steps"].is_array() {
            return Err(AppError::new(format!(
                "{} is not a run's journal Logos can replay.",
                path.display()
            )));
        }
        Ok(j)
    }

    /// Replays a run's journal in the model's view: the interface's globals as they were,
    /// then the same commands and iterations, with the mouse reads given what they saw. It
    /// runs in the background at the speed slider's pace; the end comes to the front end as
    /// `model-replay` with whether it ended exactly as the run did. `None` replays the run's
    /// own journal so far.
    pub fn replay(self: &Arc<Self>, id: u64, journal: Option<Json>) -> AppResult<()> {
        let s = self.native(id)?;
        if s.run.lock().unwrap().active.is_some() {
            return Err(AppError::new("The model is running; stop it first."));
        }
        let journal = match journal {
            Some(j) => {
                let code = code_hash(&s.doc.lock().unwrap().applied_code);
                if j["codeSha256"].as_str() != Some(code.as_str()) {
                    return Err(AppError::new(
                        "This run was made with different code: the replay would not be the same run.",
                    ));
                }
                j
            }
            None => self.journal(id)?,
        };
        if s.replaying.swap(true, Ordering::SeqCst) {
            return Err(AppError::new("A replay is already under way."));
        }
        (self.emit)("model-replay", json!({ "model": id, "running": true }));
        let me = self.clone();
        std::thread::Builder::new()
            .name(format!("logos-replay-{id}"))
            .spawn(move || {
                let outcome = me.replay_steps(&s, &journal);
                let _ = s.bridge.call(
                    "workspace.journal",
                    json!({ "workspace": s.workspace(), "action": "endReplay" }),
                    JOURNAL_TIMEOUT,
                );
                s.replaying.store(false, Ordering::SeqCst);
                let (exact, said) = match outcome {
                    Ok(()) => (
                        true,
                        "Replayed: the run was made again with the same clicks, and it ended exactly as it did.".to_owned(),
                    ),
                    Err(e) => (false, format!("The replay was not the same run: {}.", e.message)),
                };
                (me.emit)(
                    "model-replay",
                    json!({ "model": id, "running": false, "exact": exact, "said": said }),
                );
            })
            .map_err(|e| AppError::new(e.to_string()))?;
        Ok(())
    }

    fn replay_steps(&self, s: &Arc<Session>, journal: &Json) -> AppResult<()> {
        let ws = s.workspace();
        let journal_call = |params: Json| -> AppResult<Json> {
            let mut p = params;
            p["workspace"] = json!(ws);
            Ok(s.bridge.call("workspace.journal", p, JOURNAL_TIMEOUT)?)
        };
        // The interface's globals as they were when the run's journal started.
        for g in journal["globals"].as_array().into_iter().flatten() {
            let (Some(name), Some(value)) = (g[0].as_str(), g[1].as_str()) else {
                continue;
            };
            self.command(s.id, &format!("set {name} {value}"))?;
        }
        journal_call(json!({ "action": "start" }))?;
        journal_call(json!({ "action": "replay", "mouse": journal["mouse"] }))?;
        for step in journal["steps"].as_array().into_iter().flatten() {
            if let Some(source) = step["command"].as_str() {
                // A command that failed in the run fails again here, as it should; the world's
                // hash at the end says whether the replay was the same run.
                let _ = self.command(s.id, source);
                continue;
            }
            let Some(source) = step["run"].as_str() else {
                continue;
            };
            let iterations = step["iterations"].as_u64().unwrap_or(0);
            if iterations == 0 {
                continue;
            }
            let options = RunOptions {
                stop_when: step["stopWhen"].as_str().map(str::to_owned),
                ..Self::run_options(s)
            };
            s.run.lock().unwrap().active = Some(ForeverRun {
                button: None,
                run: 0,
            });
            (self.emit)(
                "model-run",
                json!({ "model": s.id, "running": true, "button": null }),
            );
            let started =
                s.bridge
                    .run_with(ws, source, Some(iterations), &self.streams(s), &options);
            let finished = started.map(|run| {
                if let Some(a) = s.run.lock().unwrap().active.as_mut() {
                    a.run = run;
                }
                self.finishes
                    .wait(ws.0, run, Duration::from_secs(365 * 24 * 3600))
            });
            s.run.lock().unwrap().active = None;
            self.refresh_monitors(s);
            (self.emit)(
                "model-run",
                json!({ "model": s.id, "running": false, "button": null }),
            );
            let f = finished?;
            match f {
                Some(f) if f.iterations == iterations => {}
                Some(f) if f.reason == "halted" => {
                    return Err(AppError::new("it was stopped before the end"));
                }
                _ => {}
            }
        }
        let replayed = journal_call(json!({ "action": "take" }))?;
        super::mouse::compare(journal, &replayed).map_err(AppError::new)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_replay_compares_what_ran_not_why_runs_ended() {
        let recorded = json!({
            "steps": [
                { "command": "setup" },
                { "run": "go", "iterations": 3, "end": "stopped" },
                { "run": "light-by-click", "iterations": 0, "end": "stopped" },
            ],
            "mouse": [[2, true, true, 1.5, 2.5]], "mouseReads": 9, "end": { "hash": "ab" },
        });
        let mut replayed = json!({
            "steps": [{ "command": "setup" }, { "run": "go", "iterations": 3, "end": "completed" }],
            "mouse": [[2, true, true, 1.5, 2.5]], "mouseReads": 9, "end": { "hash": "ab" },
        });
        assert_eq!(compare(&recorded, &replayed), Ok(()));
        replayed["mouseReads"] = json!(10);
        assert!(compare(&recorded, &replayed).is_err());
        replayed["mouseReads"] = json!(9);
        replayed["end"]["hash"] = json!("cd");
        assert!(compare(&recorded, &replayed).is_err());
    }

    #[test]
    fn the_journal_goes_beside_the_recording() {
        assert_eq!(
            run_file_path(Path::new("C:/runs/Fire-run.gif")),
            PathBuf::from("C:/runs/Fire-run.gif.run.json")
        );
    }
}

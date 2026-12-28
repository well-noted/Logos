//! A run's journal (`workspace.journal`): what the client did to the model since the journal
//! started, so that the run can be made again exactly.
//!
//! A run that only reads its seed and settings is made again from them. A run the user steers,
//! with mouse clicks, commands and buttons, is not: what it did depends on when each input came.
//! The journal keeps the inputs in the order the model took them and in the model's own terms:
//!
//! - the interface's globals when the journal started, as code (`set` commands put them back);
//! - each command, in the order it ran, including those run between two iterations of a run;
//! - each run of a button's commands as the number of iterations it made, split where a
//!   command came between two of them;
//! - the mouse, as the engine's journal of what its reads saw (`logos_engine_native::mouse`):
//!   which read saw each change, not when the change came.
//!
//! Running the same steps from the same start with the mouse journal replayed gives the same
//! reads in the same order, so the same run. What the journal can't make again it notes: code
//! halted part way through, the answers to `user-*` questions, code recompiled during the run.
//! At the end the client compares the world's hash with the one the journal gave.

use logos_engine_native::{MouseEntry, MouseState};
use serde_json::{Value as Json, json};

/// The run under way, while the journal is on: its commands and the iterations made since the
/// last step was written.
#[derive(Debug)]
struct OpenRun {
    source: String,
    stop_when: Option<String>,
    iterations: u64,
}

#[derive(Debug, Default)]
pub struct Journal {
    globals: Vec<(String, String)>,
    steps: Vec<Json>,
    notes: Vec<String>,
    open: Option<OpenRun>,
}

impl Journal {
    /// A journal that starts with the interface's globals at these values (as code).
    pub fn new(globals: Vec<(String, String)>) -> Journal {
        Journal {
            globals,
            ..Journal::default()
        }
    }

    /// A command ran (`workspace.command`), on its own or between two iterations of a run.
    pub fn command(&mut self, source: &str) {
        self.flush_run(None);
        self.steps.push(json!({ "command": source }));
    }

    /// A run started.
    pub fn run_started(&mut self, source: &str, stop_when: Option<&str>) {
        self.flush_run(None);
        self.open = Some(OpenRun {
            source: source.to_owned(),
            stop_when: stop_when.map(str::to_owned),
            iterations: 0,
        });
    }

    /// An iteration of the run ran to its end, or ended in an error (which a replay makes
    /// again by running it).
    pub fn iteration(&mut self) {
        if let Some(r) = &mut self.open {
            r.iterations += 1;
        }
    }

    /// The run ended, for this reason (`run.finished`'s). A stop between two iterations ends it
    /// cleanly; code halted part way through an iteration is [`Journal::halted`].
    pub fn run_ended(&mut self, reason: &str) {
        self.flush_run(Some(reason));
    }

    /// Code was halted part way through: a replay can't stop it at the same place.
    pub fn halted(&mut self) {
        self.note("the code was halted part way through");
    }

    pub fn note(&mut self, what: &str) {
        if !self.notes.iter().any(|n| n == what) {
            self.notes.push(what.to_owned());
        }
    }

    /// Writes the iterations of the open run made since its last step, if any. With `end`, the
    /// run is over; without, a command came between two of its iterations and it goes on.
    fn flush_run(&mut self, end: Option<&str>) {
        let Some(r) = &mut self.open else {
            return;
        };
        if r.iterations > 0 || end.is_some() {
            let mut step = json!({ "run": r.source, "iterations": r.iterations });
            if let Some(c) = &r.stop_when {
                step["stopWhen"] = json!(c);
            }
            if let Some(e) = end {
                step["end"] = json!(e);
            }
            self.steps.push(step);
            r.iterations = 0;
        }
        if end.is_some() {
            self.open = None;
        }
    }

    /// The journal as `workspace.journal` gives it, with the engine's mouse journal, the
    /// number of mouse reads and the world's state now.
    pub fn to_json(&self, mouse: &[MouseEntry], reads: u64, hash: u64, ticks: Json) -> Json {
        let mut steps = self.steps.clone();
        if let Some(r) = &self.open
            && r.iterations > 0
        {
            let mut step = json!({ "run": r.source, "iterations": r.iterations, "end": "running" });
            if let Some(c) = &r.stop_when {
                step["stopWhen"] = json!(c);
            }
            steps.push(step);
        }
        json!({
            "version": 1,
            "globals": self.globals.iter().map(|(n, v)| json!([n, v])).collect::<Vec<_>>(),
            "steps": steps,
            "mouse": mouse.iter().map(mouse_json).collect::<Vec<_>>(),
            "mouseReads": reads,
            "notes": self.notes,
            "end": { "hash": format!("{hash:016x}"), "ticks": ticks },
        })
    }
}

/// A mouse journal entry as the protocol writes it: `[read, down, inside, x, y]`.
pub fn mouse_json(e: &MouseEntry) -> Json {
    json!([e.read, e.state.down, e.state.inside, e.state.x, e.state.y])
}

/// The mouse journal a client sent back (`workspace.journal`'s `mouse`).
pub fn mouse_entries(v: &Json) -> Result<Vec<MouseEntry>, String> {
    let bad = || "a mouse entry is [read, down, inside, x, y]".to_owned();
    v.as_array()
        .into_iter()
        .flatten()
        .map(|e| {
            let read = e[0].as_u64().ok_or_else(bad)?;
            let down = e[1].as_bool().ok_or_else(bad)?;
            let inside = e[2].as_bool().ok_or_else(bad)?;
            let x = e[3].as_f64().ok_or_else(bad)?;
            let y = e[4].as_f64().ok_or_else(bad)?;
            Ok(MouseEntry {
                read,
                state: MouseState { down, inside, x, y },
            })
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_command_between_iterations_splits_the_run() {
        let mut j = Journal::new(vec![("speed".into(), "3".into())]);
        j.command("random-seed 5");
        j.command("setup");
        j.run_started("go", None);
        j.iteration();
        j.iteration();
        j.command("set speed 4");
        j.iteration();
        j.run_ended("stopped");
        j.run_started("light-by-click", None);
        j.halted();
        j.run_ended("halted");
        let out = j.to_json(&[], 0, 1, json!(3.0));
        assert_eq!(
            out["steps"],
            json!([
                { "command": "random-seed 5" },
                { "command": "setup" },
                { "run": "go", "iterations": 2 },
                { "command": "set speed 4" },
                { "run": "go", "iterations": 1, "end": "stopped" },
                { "run": "light-by-click", "iterations": 0, "end": "halted" },
            ])
        );
        assert_eq!(
            out["notes"],
            json!(["the code was halted part way through"])
        );
        assert_eq!(out["globals"], json!([["speed", "3"]]));
    }

    #[test]
    fn mouse_entries_go_out_and_come_back_the_same() {
        let e = MouseEntry {
            read: 12,
            state: MouseState {
                down: true,
                inside: true,
                x: -0.1,
                y: 16.49,
            },
        };
        let back = mouse_entries(&json!([mouse_json(&e)])).unwrap();
        assert_eq!(back, vec![e]);
        assert!(mouse_entries(&json!([[1, true]])).is_err());
    }
}

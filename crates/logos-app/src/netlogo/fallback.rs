//! Reopening a model on NetLogo when the native engine can't go on.
//!
//! Under the native setting every model the engine can run (Verified or Supported) opens on
//! it. When a run then stops with an error NetLogo would not give, because the model reached
//! something the native engine lacks, the app says so and offers to reopen the model on the
//! NetLogo engine through the bridge. Without NetLogo it says NetLogo is needed instead.

use serde::Serialize;

/// What the app offers after a native run stopped where NetLogo would not.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct NetLogoOffer {
    /// The native engine's error, as it said it.
    pub reason: String,
    /// Whether NetLogo was found, so the model can reopen there; if not, the app says NetLogo
    /// is needed instead of offering.
    pub netlogo: bool,
}

/// The offer for an error from a run on the native engine, if it is one NetLogo would not
/// give (`logos_experiment::native::is_native_gap`).
pub fn offer(message: &str, netlogo: bool) -> Option<NetLogoOffer> {
    logos_experiment::native::is_native_gap(message).then(|| NetLogoOffer {
        reason: message.trim().to_owned(),
        netlogo,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_what_the_native_engine_lacks_is_offered() {
        let o = offer("TIE is not supported by the native engine yet", true).unwrap();
        assert_eq!(o.reason, "TIE is not supported by the native engine yet");
        assert!(o.netlogo);
        assert!(
            offer(
                "EXPORT-VIEW needs a view, and the native engine draws one only in the Logos app",
                false
            )
            .is_some_and(|o| !o.netlogo)
        );
        // The model's own errors are NetLogo's too.
        assert!(offer("Division by zero.", true).is_none());
        assert!(offer("That turtle is dead.", true).is_none());
    }
}

/// The app's sessions under the native setting: which engine a
/// model opens on, and the offer when a native run stops where NetLogo would not. The native
/// engine stands in for a mock; the tests that need NetLogo are ignored.
#[cfg(test)]
mod session_tests {
    use std::path::{Path, PathBuf};
    use std::sync::{Arc, Mutex};
    use std::time::{Duration, Instant};

    use logos_native_bridge::label::{Label, label_for_file};
    use logos_nlogox::widgets::WidgetData;
    use logos_project::EngineKind;
    use serde_json::Value as Json;

    use crate::session::{ChooseEngine, Emit, ModelView, Sessions, StartNetLogo};

    type Events = Arc<Mutex<Vec<(String, Json)>>>;

    fn fire() -> PathBuf {
        PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .join("../../corpus/conformance-models/Sample Models/Earth Science/Fire.nlogox")
    }

    /// Fire, with `edit` applied to its text, in a folder of its own.
    fn fire_with(edit: impl Fn(String) -> String) -> (tempfile::TempDir, PathBuf) {
        let dir = tempfile::tempdir().unwrap();
        let file = dir.path().join("Fire.nlogox");
        std::fs::write(&file, edit(std::fs::read_to_string(fire()).unwrap())).unwrap();
        (dir, file)
    }

    /// Fire, whose `go` reaches a primitive the native engine lacks at its third step. `run`
    /// compiles its text when it runs, so the label can't see it: the model is Supported.
    fn late_gap() -> (tempfile::TempDir, PathBuf) {
        fire_with(|t| {
            t.replacen(
                "to go\n",
                "to go\n  if ticks = 2 [ run \"__hubnet-create-client\" ]\n",
                1,
            )
        })
    }

    /// Sessions under the native setting; `start_netlogo` starts NetLogo or says why not.
    fn native_setting(start_netlogo: StartNetLogo) -> (Arc<Sessions>, Events) {
        let native = Arc::new(logos_native_bridge::start().expect("the native bridge"));
        let events: Events = Arc::default();
        let seen = events.clone();
        let emit: Emit = Arc::new(move |name: &str, payload: Json| {
            seen.lock().unwrap().push((name.to_owned(), payload));
        });
        let choose: ChooseEngine = Arc::new(|_: &Path| EngineKind::Native);
        (
            Sessions::new(native, None, choose, start_netlogo, emit),
            events,
        )
    }

    fn no_netlogo() -> StartNetLogo {
        Arc::new(|| Err("NetLogo isn't installed".into()))
    }

    fn wait_for(events: &Events, want: impl Fn(&str, &Json) -> bool) -> Json {
        let deadline = Instant::now() + Duration::from_secs(120);
        loop {
            if let Some((_, p)) = events.lock().unwrap().iter().find(|(n, p)| want(n, p)) {
                return p.clone();
            }
            assert!(Instant::now() < deadline, "the event never came");
            std::thread::sleep(Duration::from_millis(10));
        }
    }

    fn offers(events: &Events) -> Vec<Json> {
        events
            .lock()
            .unwrap()
            .iter()
            .filter(|(n, _)| n == "model-netlogo-offer")
            .map(|(_, p)| p.clone())
            .collect()
    }

    fn button(view: &ModelView, forever: bool) -> usize {
        view.widgets
            .iter()
            .position(|w| matches!(&w.data, WidgetData::Button { forever: f, .. } if *f == forever))
            .expect("the button")
    }

    /// Setup, then one step of go.
    fn setup_and_step(sessions: &Arc<Sessions>, view: &ModelView) {
        sessions.command(view.id, "random-seed 4").unwrap();
        sessions
            .press_button(view.id, button(view, false))
            .unwrap_or_else(|e| panic!("setup: {}", e.message));
        sessions
            .step(view.id)
            .unwrap_or_else(|e| panic!("a step of go: {}", e.message));
    }

    #[test]
    fn verified_and_supported_models_open_and_run_on_the_native_engine() {
        let (sessions, events) = native_setting(no_netlogo());
        // Verified: the conformance suite's Fire, unchanged.
        assert_eq!(label_for_file(&fire()).unwrap().label, Label::Verified);
        let view = sessions.open(&fire()).expect("open");
        assert_eq!(view.engine, "native");
        assert!(view.compiled && view.errors.is_empty(), "{:?}", view.errors);
        setup_and_step(&sessions, &view);
        sessions.close(view.id).unwrap();
        // Supported: the same model after an edit, so its recordings no longer apply.
        let (_dir, edited) = fire_with(|t| t.replacen("to go\n", "; edited\nto go\n", 1));
        assert_eq!(label_for_file(&edited).unwrap().label, Label::Supported);
        let view = sessions.open(&edited).expect("open");
        assert_eq!(view.engine, "native");
        assert!(view.compiled && view.errors.is_empty(), "{:?}", view.errors);
        setup_and_step(&sessions, &view);
        assert!(offers(&events).is_empty());
    }

    #[test]
    fn a_native_run_that_stops_where_netlogo_would_not_offers_netlogo() {
        let (sessions, events) = native_setting(no_netlogo());
        let (_dir, file) = late_gap();
        assert_eq!(label_for_file(&file).unwrap().label, Label::Supported);
        let view = sessions.open(&file).expect("open");
        assert_eq!(view.engine, "native");
        assert!(view.errors.is_empty(), "{:?}", view.errors);
        // Go as a forever button stops at its third step with the engine's error, and the app
        // offers NetLogo: here NetLogo wasn't found, so the offer says it is needed.
        sessions.command(view.id, "random-seed 4").unwrap();
        sessions
            .press_button(view.id, button(&view, false))
            .unwrap();
        sessions.press_button(view.id, button(&view, true)).unwrap();
        let end = wait_for(&events, |n, p| n == "model-run" && p["running"] == false);
        assert_eq!(end["reason"], "error", "{end}");
        let offer = wait_for(&events, |n, _| n == "model-netlogo-offer");
        assert_eq!(offer["model"], view.id);
        assert_eq!(offer["offer"]["netlogo"], false, "{offer}");
        let reason = offer["offer"]["reason"].as_str().unwrap();
        assert!(
            reason.contains("__HUBNET-CREATE-CLIENT is not supported by the native engine"),
            "{reason}"
        );
        // The same from the Command Center; a model's own error is not offered.
        assert!(
            sessions
                .command(view.id, "run \"__hubnet-create-client\"")
                .is_err()
        );
        assert_eq!(offers(&events).len(), 2);
        assert!(sessions.command(view.id, "show 1 / 0").is_err());
        assert_eq!(offers(&events).len(), 2);
        // Reopening says why it can't, and leaves the model open on the native engine.
        let why = sessions.reopen_on_netlogo(view.id).unwrap_err().message;
        assert!(
            why.contains("needs NetLogo") && why.contains("NetLogo isn't installed"),
            "{why}"
        );
        assert_eq!(sessions.get(view.id).unwrap().engine, EngineKind::Native);
        assert!(!sessions.on_netlogo(&file));
        // With NetLogo found, the offer is to reopen there.
        sessions.set_netlogo_found(Arc::new(|| true));
        assert!(
            sessions
                .command(view.id, "run \"__hubnet-create-client\"")
                .is_err()
        );
        assert_eq!(offers(&events).last().unwrap()["offer"]["netlogo"], true);
    }

    /// NetLogo through the bridge, as the app starts it.
    fn netlogo() -> StartNetLogo {
        Arc::new(|| {
            let installs = crate::netlogo::engine::find_installs(None);
            let install =
                crate::netlogo::engine::choose(&installs).ok_or("NetLogo 7.0.4 wasn't found")?;
            let jar = logos_bridge_client::locate_bridge_jar().map_err(|e| e.to_string())?;
            let config =
                crate::netlogo::engine::run_config(&install.path, &install.version, jar, 0);
            logos_bridge_client::Bridge::spawn(&config)
                .map(Arc::new)
                .map_err(|e| e.to_string())
        })
    }

    /// Fire with a `startup` that adds a line to a file, and a primitive the native engine
    /// lacks when `gap` is true.
    fn with_startup(gap: bool) -> (tempfile::TempDir, PathBuf) {
        fire_with(|t| {
            let more = if gap {
                "to add-client\n  __hubnet-create-client\nend\n\n"
            } else {
                ""
            };
            t.replacen(
                "to go\n",
                &format!(
                    "to startup\n  file-open \"started.txt\"\n  file-print 1\n  \
                     file-close\nend\n\n{more}to go\n"
                ),
                1,
            )
        })
    }

    /// Opens the model and says how many times its `startup` has run.
    fn startups(sessions: &Sessions, dir: &Path, file: &Path, engine: &str) -> usize {
        let view = sessions.open(file).expect("open");
        assert_eq!(view.engine, engine);
        // Answered after `startup` has run.
        sessions.observe(view.id, &["ticks".into()]).unwrap();
        sessions.close(view.id).unwrap();
        std::fs::read_to_string(dir.join("started.txt")).map_or(0, |t| t.lines().count())
    }

    #[test]
    fn startup_runs_once_on_the_native_engine() {
        let (sessions, _) = native_setting(no_netlogo());
        for gap in [false, true] {
            let (dir, file) = with_startup(gap);
            assert_eq!(startups(&sessions, dir.path(), &file, "native"), 1, "{gap}");
        }
    }

    /// The native engine opens the model first to see whether it can run it.
    #[test]
    #[ignore = "needs NetLogo 7.0.4 and the bridge jar"]
    fn startup_runs_once_when_the_model_goes_to_netlogo() {
        let (sessions, _) = native_setting(netlogo());
        let (dir, file) = with_startup(true);
        assert_eq!(startups(&sessions, dir.path(), &file, "netlogo"), 1);
        sessions.shutdown();
    }

    #[test]
    #[ignore = "needs NetLogo 7.0.4 and the bridge jar"]
    fn netlogo_only_models_and_reopened_models_run_on_netlogo() {
        let (sessions, events) = native_setting(netlogo());
        // NetLogo only: the model opens on NetLogo, and the note names what the engine lacks.
        let (_dir, linked) = fire_with(|t| {
            t.replacen(
                "to go\n",
                "to add-client\n  __hubnet-create-client\nend\n\nto go\n",
                1,
            )
        });
        assert_eq!(label_for_file(&linked).unwrap().label, Label::NetLogoOnly);
        let view = sessions.open(&linked).expect("open");
        assert_eq!(view.engine, "netlogo");
        let note = &view.errors.last().expect("the note").message;
        assert!(
            note.contains("runs on NetLogo") && note.contains("__hubnet-create-client"),
            "{note}"
        );
        setup_and_step(&sessions, &view);
        sessions.close(view.id).unwrap();
        // Supported, until a run reaches the primitive: NetLogo is found, so the offer is to
        // reopen there, which keeps the unsaved edit.
        let (_dir, file) = late_gap();
        let view = sessions.open(&file).expect("open");
        assert_eq!(view.engine, "native");
        let code = format!("; an unsaved edit\n{}", view.code);
        sessions.set_code(view.id, &code).unwrap();
        assert!(
            sessions
                .command(view.id, "run \"__hubnet-create-client\"")
                .is_err()
        );
        let offer = wait_for(&events, |n, _| n == "model-netlogo-offer");
        assert_eq!(offer["offer"]["netlogo"], true, "{offer}");
        let reopened = sessions.reopen_on_netlogo(view.id).expect("reopen");
        assert_eq!(reopened.engine, "netlogo");
        assert_ne!(reopened.id, view.id);
        assert!(
            sessions.get(view.id).is_err(),
            "the native session is closed"
        );
        assert!(reopened.dirty && reopened.code.starts_with("; an unsaved edit"));
        assert!(sessions.on_netlogo(&file));
        setup_and_step(&sessions, &reopened);
        // It stays on NetLogo when it opens again.
        sessions.close(reopened.id).unwrap();
        let again = sessions.open(&file).expect("open again");
        assert_eq!(again.engine, "netlogo");
        sessions.close(again.id).unwrap();
        sessions.shutdown();
    }
}

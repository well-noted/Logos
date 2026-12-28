//! Edits, the approval policy, Activity entries and the engine capabilities, on copies of AA4.

use std::ops::Range;
use std::path::Path;

use logos_capabilities::policy::{Decision, decide};
use logos_capabilities::{
    Actor, Approval, Category, Channel, DiskHost, ErrorKind, Layer, Mode, Outcome, Permissions,
    Session,
};
use logos_nlogox::Nlogox;
use serde_json::{Value, json};

mod common;
use common::*;

const MODEL: &str = "AA4-Combined.nlogox";

fn read(dir: &Path) -> String {
    std::fs::read_to_string(dir.join(MODEL)).unwrap()
}

/// A layer whose sessions may edit without asking (as with "Ask before running or
/// spending"), with a session on the copy of AA4.
fn editing(dir: &Path) -> (Layer, u64) {
    let layer = Layer::new(Box::new(TestHost::new()));
    let s = layer.open_session(
        Actor::Client("test".into()),
        Channel::Api,
        Some(dir.to_path_buf()),
    );
    layer.set_permissions(
        s,
        Permissions {
            mode: Mode::AskBeforeRunningOrSpending,
            ..Permissions::default()
        },
    );
    call(&layer, s, "project.open", json!({ "path": MODEL }));
    (layer, s)
}

/// Checks that an edit's change lies inside `inside` of the original file, and that the
/// file is the original with exactly that change.
fn check_change(original: &str, edited: &str, change: &Value, inside: Range<usize>) {
    let offset = change["offset"].as_u64().unwrap() as usize;
    let removed = change["removed"].as_str().unwrap();
    let inserted = change["inserted"].as_str().unwrap();
    assert_eq!(change["unchanged"], false);
    assert!(
        inside.start <= offset && offset + removed.len() <= inside.end,
        "change at {offset}..{} is outside {inside:?}",
        offset + removed.len()
    );
    let rebuilt = format!(
        "{}{}{}",
        &original[..offset],
        inserted,
        &original[offset + removed.len()..]
    );
    assert_eq!(
        rebuilt, edited,
        "the file differs from the original only by the change"
    );
    Nlogox::parse(edited.to_owned()).expect("the edited file is still a model file");
}

#[test]
fn edits_change_only_their_element() {
    let dir = aa4();
    let (layer, s) = editing(dir.path());
    let original = read(dir.path());
    let m = Nlogox::parse(original.clone()).unwrap();
    let code_span = m.section("code").unwrap().span.clone();
    let info_span = m.section("info").unwrap().span.clone();
    let widgets_span = m.section("widgets").unwrap().span.clone();
    let slider = m
        .typed_widgets()
        .into_iter()
        .find(|w| w.element == "slider")
        .unwrap();
    let slider_span = m.widgets()[slider.index].span.clone();
    let n3 = m.experiment_index("N3-limit1").unwrap();
    let n3_span = m.experiment_elements()[n3].span.clone();

    let edits: Vec<(&str, Value, Range<usize>)> = vec![
        (
            "model.replace_in_code",
            json!({ "find": "to setup\n", "replace": "to setup\n  ;; set up the model\n" }),
            code_span.clone(),
        ),
        (
            "model.set_procedure",
            json!({ "name": "logos-test", "text": "to-report logos-test\n  report 1\nend" }),
            code_span.clone(),
        ),
        (
            "model.set_info",
            json!({ "info": "## WHAT IS IT?\n\nA test." }),
            info_span,
        ),
        (
            "model.add_widget",
            json!({ "kind": "monitor", "x": 10, "y": 500, "name": "count households" }),
            widgets_span,
        ),
        (
            "model.set_widget_attribute",
            json!({ "index": slider.index, "attribute": "max", "value": "1000" }),
            slider_span,
        ),
        (
            "experiment.set_attribute",
            json!({ "experiment": "N3-limit1", "attribute": "repetitions", "value": "3" }),
            n3_span.clone(),
        ),
        (
            "experiment.set_metrics",
            json!({ "experiment": "N3-limit1", "metrics": ["count households", "ticks"] }),
            n3_span,
        ),
    ];
    for (name, params, inside) in edits {
        // Each edit starts from the original file.
        std::fs::write(dir.path().join(MODEL), &original).unwrap();
        let change = call(&layer, s, name, params);
        check_change(&original, &read(dir.path()), &change, inside);
        assert!(!change["summary"].as_str().unwrap().is_empty(), "{name}");
    }
}

#[test]
fn edits_can_be_undone_to_the_original_bytes() {
    let dir = aa4();
    let (layer, s) = editing(dir.path());
    let original = read(dir.path());
    let code = call(&layer, s, "model.code", json!({}))["code"]
        .as_str()
        .unwrap()
        .to_owned();
    call(
        &layer,
        s,
        "model.set_code",
        json!({ "code": format!("{code}\nto extra\nend\n") }),
    );
    assert_ne!(read(dir.path()), original);
    call(&layer, s, "model.set_code", json!({ "code": code }));
    assert_eq!(read(dir.path()), original);

    // Deleting the widget that was added gives the original bytes back.
    let widgets = call(&layer, s, "model.widgets", json!({}));
    let n = widgets.as_array().unwrap().len();
    call(
        &layer,
        s,
        "model.add_widget",
        json!({ "kind": "switch", "x": 0, "y": 0, "name": "logos-test?" }),
    );
    call(&layer, s, "model.delete_widget", json!({ "index": n }));
    assert_eq!(read(dir.path()), original);

    // So does deleting a duplicated experiment.
    call(
        &layer,
        s,
        "experiment.duplicate",
        json!({ "experiment": "N3-limit1", "new_name": "copy" }),
    );
    let names: Vec<Value> = call(&layer, s, "model.experiments", json!({}))
        .as_array()
        .unwrap()
        .iter()
        .map(|e| e["name"].clone())
        .collect();
    assert!(names.contains(&json!("copy")));
    call(
        &layer,
        s,
        "experiment.delete",
        json!({ "experiment": "copy" }),
    );
    assert_eq!(read(dir.path()), original);
}

#[test]
fn procedures_and_replacements() {
    let dir = aa4();
    let (layer, s) = editing(dir.path());
    let c = call(
        &layer,
        s,
        "model.set_procedure",
        json!({ "name": "logos-test", "text": "to logos-test\nend" }),
    );
    assert_eq!(c["summary"], "Added procedure logos-test");
    let c = call(
        &layer,
        s,
        "model.set_procedure",
        json!({ "name": "LOGOS-TEST", "text": "to logos-test\n  show 1\nend" }),
    );
    assert_eq!(c["summary"], "Replaced procedure LOGOS-TEST");
    let code = call(&layer, s, "model.code", json!({}))["code"]
        .as_str()
        .unwrap()
        .to_owned();
    assert_eq!(code.matches("to logos-test").count(), 1);
    assert!(code.contains("  show 1\nend"));

    // A text with something else in it is refused, so a call can't remove more than it says.
    for text in [
        "to other\nend",
        "to logos-test\nend\nto more\nend",
        "globals [ x ]\nto logos-test\nend",
        "to logos-test",
    ] {
        let e = layer
            .call(
                s,
                "model.set_procedure",
                json!({ "name": "logos-test", "text": text }),
            )
            .unwrap_err();
        assert_eq!(e.kind, ErrorKind::InvalidParams, "{text}");
    }
    // `end` occurs many times, so it can't be the text to replace.
    let e = layer
        .call(
            s,
            "model.replace_in_code",
            json!({ "find": "end", "replace": "x" }),
        )
        .unwrap_err();
    assert_eq!(e.kind, ErrorKind::InvalidParams);
    assert!(e.message.contains("times"), "{}", e.message);
}

fn session(actor: Actor, channel: Channel, mode: Mode) -> Session {
    Session {
        id: 1,
        actor,
        channel,
        root: None,
        model: None,
        permissions: Permissions {
            mode,
            ..Permissions::default()
        },
        conversation: None,
        local_provider: false,
    }
}

#[test]
fn one_policy_for_every_client() {
    use Category::*;
    let sets: [&[Category]; 7] = [
        &[Read],
        &[Edit],
        &[Run],
        &[Experiment],
        &[Spend],
        &[Network],
        &[Edit, Run],
    ];
    let expected = |mode: Mode, cats: &[Category]| -> Decision {
        if cats == [Read] {
            return Decision::Allow;
        }
        match mode {
            Mode::ReadOnly => Decision::Refuse,
            Mode::AskBeforeEveryChange => Decision::Ask,
            Mode::AskBeforeRunningOrSpending if cats == [Edit] => Decision::Allow,
            Mode::AskBeforeRunningOrSpending => Decision::Ask,
        }
    };
    for mode in [
        Mode::AskBeforeEveryChange,
        Mode::AskBeforeRunningOrSpending,
        Mode::ReadOnly,
    ] {
        for cats in sets {
            let clients = [
                session(Actor::Assistant, Channel::App, mode),
                session(Actor::Client("script".into()), Channel::Api, mode),
                session(Actor::Client("claude-code".into()), Channel::Mcp, mode),
                session(Actor::Notebook, Channel::App, mode),
            ];
            for c in &clients {
                assert_eq!(
                    decide(c, cats),
                    expected(mode, cats),
                    "{mode:?} {cats:?} {:?}",
                    c.actor
                );
            }
            // The user's own actions in the app need no approval.
            assert_eq!(
                decide(&session(Actor::User, Channel::App, mode), cats),
                Decision::Allow
            );
        }
    }
    // Headless: a token's grants decide, since no one can approve.
    let mut s = session(Actor::Client("ci".into()), Channel::Api, Mode::ReadOnly);
    s.permissions.granted = Some(vec![Experiment]);
    assert_eq!(decide(&s, &[Experiment]), Decision::Allow);
    assert_eq!(decide(&s, &[Edit]), Decision::Refuse);

    // "Always allow this sort" covers the call's categories, never spending or network.
    let mut s = session(Actor::Assistant, Channel::App, Mode::AskBeforeEveryChange);
    s.permissions
        .grant(Approval::AllowSort { remember: false }, &[Edit, Spend]);
    assert_eq!(s.permissions.allowed, [Edit]);
    assert_eq!(decide(&s, &[Edit]), Decision::Allow);
    assert_eq!(decide(&s, &[Run]), Decision::Ask);
    assert_eq!(decide(&s, &[Edit, Spend]), Decision::Ask);
    // "Always allow for this session" covers everything but spending and network.
    s.permissions.grant(Approval::AllowSession, &[Run]);
    for cats in [&[Run][..], &[Experiment], &[Edit, Run]] {
        assert_eq!(decide(&s, cats), Decision::Allow, "{cats:?}");
    }
    assert_eq!(decide(&s, &[Spend]), Decision::Ask);
    assert_eq!(decide(&s, &[Run, Network]), Decision::Ask);
    // Read only stays read only whatever was allowed.
    s.permissions.mode = Mode::ReadOnly;
    assert_eq!(decide(&s, &[Edit]), Decision::Refuse);
}

#[test]
fn editing_freely_and_running_freely_are_separate() {
    use Category::*;
    let case = |mode: Mode, run_freely: bool, cats: &[Category]| {
        let mut s = session(Actor::Assistant, Channel::App, mode);
        s.permissions.run_freely = run_freely;
        decide(&s, cats)
    };
    let edit_mode = Mode::AskBeforeRunningOrSpending;
    let ask_mode = Mode::AskBeforeEveryChange;
    // Neither: everything asks.
    assert_eq!(case(ask_mode, false, &[Edit]), Decision::Ask);
    assert_eq!(case(ask_mode, false, &[Run]), Decision::Ask);
    // Edit freely only.
    assert_eq!(case(edit_mode, false, &[Edit]), Decision::Allow);
    assert_eq!(case(edit_mode, false, &[Run]), Decision::Ask);
    // Run freely only: runs and experiments go ahead, edits still ask.
    assert_eq!(case(ask_mode, true, &[Run]), Decision::Allow);
    assert_eq!(case(ask_mode, true, &[Experiment]), Decision::Allow);
    assert_eq!(case(ask_mode, true, &[Edit]), Decision::Ask);
    assert_eq!(case(ask_mode, true, &[Edit, Run]), Decision::Ask);
    // Both.
    assert_eq!(case(edit_mode, true, &[Edit, Run]), Decision::Allow);
    // Spending and network access always ask; read only still refuses.
    assert_eq!(case(edit_mode, true, &[Run, Spend]), Decision::Ask);
    assert_eq!(case(edit_mode, true, &[Network]), Decision::Ask);
    assert_eq!(case(Mode::ReadOnly, true, &[Run]), Decision::Refuse);
}

#[test]
fn approval_cards_show_the_change_and_rejections_change_nothing() {
    let dir = aa4();
    let host = TestHost::new();
    host.answers.lock().unwrap().extend([
        Approval::Reject,
        Approval::Approve,
        Approval::AllowSort { remember: false },
    ]);
    let asked = host.asked.clone();
    let activity = host.activity.clone();
    let layer = Layer::new(Box::new(host));
    let s = layer.open_session(Actor::Assistant, Channel::App, Some(dir.path().into()));
    call(&layer, s, "project.open", json!({ "path": MODEL }));
    let original = read(dir.path());
    let set_info = json!({ "info": "Changed." });

    // Rejected: the file is unchanged, the card showed the change, Activity says so.
    let e = layer
        .call(s, "model.set_info", set_info.clone())
        .unwrap_err();
    assert_eq!(e.kind, ErrorKind::Refused);
    assert_eq!(read(dir.path()), original);
    {
        let asked = asked.lock().unwrap();
        assert_eq!(asked[0].actor, "assistant");
        assert_eq!(asked[0].capability, "model.set_info");
        let change = asked[0].preview.change.as_ref().unwrap();
        assert_eq!(change.inserted, "Changed.");
    }
    // Approved once: done, and the next call asks again.
    call(&layer, s, "model.set_info", set_info.clone());
    assert_ne!(read(dir.path()), original);
    // This sort allowed for the session: done, and later edits of any kind don't ask.
    call(&layer, s, "model.set_info", json!({ "info": "Again." }));
    call(&layer, s, "model.set_info", json!({ "info": "And again." }));
    let code = call(&layer, s, "model.code", json!({}))["code"].clone();
    call(&layer, s, "model.set_code", json!({ "code": code }));
    assert_eq!(asked.lock().unwrap().len(), 3);
    // Another sort (a run) still asks, and with no answers left it is refused.
    let e = layer
        .call(s, "workspace.command", json!({ "command": "setup" }))
        .unwrap_err();
    assert_eq!(e.kind, ErrorKind::Refused);

    let outcomes: Vec<(String, String, Outcome)> = activity
        .lock()
        .unwrap()
        .iter()
        .map(|e| (e.actor.clone(), e.capability.clone(), e.outcome))
        .collect();
    let a = |c: &str, o| ("assistant".to_owned(), c.to_owned(), o);
    assert_eq!(
        outcomes,
        vec![
            a("model.set_info", Outcome::Rejected),
            a("model.set_info", Outcome::Done),
            a("model.set_info", Outcome::Done),
            a("model.set_info", Outcome::Done),
            a("model.set_code", Outcome::Done),
            a("workspace.command", Outcome::Refused),
        ],
        "reads (project.open) are not logged"
    );
}

#[test]
fn without_anyone_to_ask_writes_are_refused() {
    let dir = aa4();
    let layer = Layer::new(Box::new(DiskHost::new(Box::new(Env))));
    let s = layer.open_session(
        Actor::Client("script".into()),
        Channel::Api,
        Some(dir.path().into()),
    );
    call(&layer, s, "project.open", json!({ "path": MODEL }));
    let original = read(dir.path());
    let e = layer
        .call(s, "model.set_info", json!({ "info": "x" }))
        .unwrap_err();
    assert_eq!(e.kind, ErrorKind::Refused);
    assert_eq!(read(dir.path()), original);
    // A token granting edits lets it through.
    layer.set_permissions(
        s,
        Permissions {
            granted: Some(vec![Category::Edit]),
            ..Permissions::default()
        },
    );
    call(&layer, s, "model.set_info", json!({ "info": "x" }));
    let log = call(&layer, s, "activity.read", json!({}));
    let outcomes: Vec<&str> = log
        .as_array()
        .unwrap()
        .iter()
        .map(|e| e["outcome"].as_str().unwrap())
        .collect();
    assert_eq!(outcomes, ["refused", "done"]);
    assert_eq!(log[1]["actor"], "script");
}

#[test]
fn engine_capabilities_go_to_the_engine_with_the_actor() {
    let dir = aa4();
    let calls = Calls::default();
    let mut host = TestHost::new();
    host.engine = Some(FakeEngine(calls.clone()));
    host.answers
        .lock()
        .unwrap()
        .extend([Approval::Approve, Approval::Approve, Approval::Approve]);
    let asked = host.asked.clone();
    let layer = Layer::new(Box::new(host));
    let s = layer.open_session(
        Actor::Client("claude-code".into()),
        Channel::Mcp,
        Some(dir.path().into()),
    );
    call(&layer, s, "project.open", json!({ "path": MODEL }));

    let out = call(
        &layer,
        s,
        "workspace.command",
        json!({ "command": "setup" }),
    );
    assert_eq!(out["output"], "ran setup\n");
    let r = call(&layer, s, "workspace.run", json!({ "ticks": 10 }));
    assert_eq!(r["iterations"], 10);
    // Observing and snapshots read, so they don't ask.
    let v = call(
        &layer,
        s,
        "workspace.observe",
        json!({ "reporters": ["count households"] }),
    );
    assert_eq!(v[0]["value"], "42");
    let png = call(&layer, s, "workspace.snapshot", json!({}));
    assert_eq!(png["pngBase64"], "iVBORw==");
    // The Apply card says what the model would lose, from a dry run.
    call(&layer, s, "workspace.apply", json!({}));
    {
        let asked = asked.lock().unwrap();
        assert_eq!(asked.len(), 3);
        assert_eq!(asked[0].preview.summary, "Run in the model: setup");
        assert_eq!(asked[1].preview.summary, "Run go for 10 iterations");
        assert!(asked[2].preview.summary.contains("global x"));
    }
    let e = layer.call(s, "workspace.run", json!({})).unwrap_err();
    assert_eq!(e.kind, ErrorKind::InvalidParams, "a run must end");

    let calls = calls.lock().unwrap();
    let ops: Vec<(&str, &str)> = calls
        .iter()
        .map(|(op, _, detail, _)| (op.as_str(), detail.as_str()))
        .collect();
    assert_eq!(
        ops,
        [
            ("command", "setup"),
            ("run", "go"),
            ("observe", "count households"),
            ("snapshot", ""),
            ("apply", "true"),
            ("apply", "false"),
        ]
    );
    assert!(
        calls
            .iter()
            .filter(|c| c.0 == "command" || c.0 == "run")
            .all(|c| c.3 == "claude-code" && c.1 == MODEL)
    );
}

/// The engine is told who may only read: a session that can't be allowed to run the model. One
/// that may, after asking or without, isn't one.
#[test]
fn the_engine_is_told_who_may_only_read() {
    use Category::{Edit, Experiment, Read, Run};
    let granted = |c: &[Category]| Permissions {
        granted: Some(c.to_vec()),
        ..Permissions::default()
    };
    let mode = |mode: Mode| Permissions {
        mode,
        ..Permissions::default()
    };
    for (permissions, access) in [
        (granted(&[]), "Read"),
        (granted(&[Read]), "Read"),
        (granted(&[Edit, Experiment]), "Read"),
        (granted(&[Run]), "Run"),
        (mode(Mode::ReadOnly), "Read"),
        (mode(Mode::AskBeforeEveryChange), "Run"),
        (mode(Mode::AskBeforeRunningOrSpending), "Run"),
    ] {
        let dir = aa4();
        let calls = Calls::default();
        let mut host = TestHost::new();
        host.engine = Some(FakeEngine(calls.clone()));
        let layer = Layer::new(Box::new(host));
        let s = layer.open_session(
            Actor::Client("test".into()),
            Channel::Api,
            Some(dir.path().to_path_buf()),
        );
        call(&layer, s, "project.open", json!({ "path": MODEL }));
        layer.set_permissions(s, permissions.clone());
        call(
            &layer,
            s,
            "workspace.observe",
            json!({ "reporters": ["ticks"] }),
        );
        call(&layer, s, "workspace.snapshot", json!({}));
        let calls = calls.lock().unwrap();
        let told: Vec<&str> = calls.iter().map(|c| c.3.as_str()).collect();
        assert_eq!(told, [access, access], "{permissions:?}");
    }
}

#[test]
fn without_an_engine_runs_say_so() {
    let dir = aa4();
    let (layer, s) = editing(dir.path());
    let e = layer
        .call(s, "workspace.observe", json!({ "reporters": ["ticks"] }))
        .unwrap_err();
    assert_eq!(e.kind, ErrorKind::Engine);
}

#[test]
fn experiment_results_and_run_records() {
    let dir = aa4();
    let (layer, s) = editing(dir.path());
    assert_eq!(call(&layer, s, "experiment.results", json!({})), json!([]));
    let folder = dir.path().join("results/N3-limit1-20261013-120000");
    std::fs::create_dir_all(folder.join("runs")).unwrap();
    std::fs::write(
        folder.join("experiment.json"),
        serde_json::to_string(&json!({
            "experiment": "N3-limit1",
            "model": dir.path().join(MODEL),
            "project": dir.path(),
            "setupFile": null,
            "netlogoVersion": "7.0.4",
            "runCount": 60,
            "variables": [],
            "metrics": ["count households"],
            "updatePlots": false,
            "created": "2026-10-13T12:00:00-07:00",
        }))
        .unwrap(),
    )
    .unwrap();
    std::fs::write(folder.join("runs/000001.json"), r#"{"run": 1, "steps": 5}"#).unwrap();
    std::fs::write(folder.join("table.csv"), "").unwrap();

    let r = call(&layer, s, "experiment.results", json!({}));
    assert_eq!(
        r,
        json!([{
            "folder": "results/N3-limit1-20261013-120000", "experiment": "N3-limit1",
            "created": "2026-10-13T12:00:00-07:00", "runs": 60, "finished": 1,
            "parquet": null, "table": "results/N3-limit1-20261013-120000/table.csv",
        }])
    );
    let none = call(
        &layer,
        s,
        "experiment.results",
        json!({ "experiment": "other" }),
    );
    assert_eq!(none, json!([]));
    let run = call(
        &layer,
        s,
        "experiment.run",
        json!({ "folder": "results/N3-limit1-20261013-120000", "run": 1 }),
    );
    assert_eq!(run["steps"], 5);
    let e = layer
        .call(
            s,
            "experiment.run",
            json!({ "folder": "results/N3-limit1-20261013-120000", "run": 2 }),
        )
        .unwrap_err();
    assert_eq!(e.kind, ErrorKind::NotFound);
    let e = layer
        .call(s, "experiment.run", json!({ "folder": "data", "run": 1 }))
        .unwrap_err();
    assert_eq!(e.kind, ErrorKind::InvalidParams, "only results folders");
}

#[test]
fn no_capability_returns_a_secret_value() {
    // A known fake value under a declared name, as a run's environment would have it.
    let value = "sk-logos-test-0d1e2f3a4b5c";
    let dir = aa4();
    std::fs::write(
        dir.path().join("logos.toml"),
        format!(
            "[project]\nmodel = \"{MODEL}\"\n\n[secrets]\nrequired = [\"SET_LOGOS_TEST_KEY\"]\n"
        ),
    )
    .unwrap();
    // SAFETY: tests in this file don't read this variable concurrently.
    unsafe { std::env::set_var("SET_LOGOS_TEST_KEY", value) };
    let (layer, s) = editing(dir.path());
    let mut seen = String::new();
    for info in layer.table() {
        let params = match info.name.as_str() {
            "model.references" => json!({ "name": "setup" }),
            n if info.categories != [Category::Read] || n.starts_with("workspace.") => continue,
            n if n.starts_with("experiment.") => continue,
            "project.open" => json!({ "path": MODEL }),
            _ => json!({}),
        };
        if let Ok(v) = layer.call(s, &info.name, params) {
            seen.push_str(&v.to_string());
        }
    }
    call(&layer, s, "model.set_info", json!({ "info": "x" }));
    seen.push_str(&call(&layer, s, "activity.read", json!({})).to_string());
    assert!(seen.contains("SET_LOGOS_TEST_KEY"), "names are reported");
    assert!(!seen.contains(value), "the value never is");
}

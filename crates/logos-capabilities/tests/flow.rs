//! The flowchart capabilities: `flow.read` and `flow.add`, on a
//! copy of AA4, and the ODD template's process overview from the model's schedule; and
//! `flow.concept` and `flow.build` on a copy of the fishery example.

use std::collections::BTreeMap;

use logos_capabilities::behavior::{BehaviorSettings, BreedBehavior};
use logos_capabilities::notebook::{AnalysisItem, analysis_cells};
use logos_capabilities::{Actor, Channel, Layer, Mode, Permissions};
use serde_json::json;

mod common;
use common::*;

const MODEL: &str = "AA4-Combined.nlogox";

fn session(dir: &std::path::Path) -> (Layer, u64) {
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

#[test]
fn read_gives_the_diagram_the_schedule_and_the_decision_rules() {
    let dir = aa4();
    let mut b = BehaviorSettings::default();
    b.breeds
        .insert("households".into(), BreedBehavior::default());
    b.save(dir.path()).unwrap();
    let (layer, s) = session(dir.path());
    let out = call(&layer, s, "flow.read", json!({}));
    let blocks = out["diagram"]["blocks"].as_array().unwrap();
    let has = |id: &str| blocks.iter().any(|b| b["id"] == id);
    assert!(has("proc:GO") && has("agent:HOUSEHOLDS") && has("param:SOIL-HETEROGENEITY"));
    let decision = blocks
        .iter()
        .find(|b| b["id"] == "decision:HOUSEHOLDS")
        .unwrap();
    assert_eq!(decision["kind"], "decision");
    assert_eq!(decision["owner"], "agent:HOUSEHOLDS");
    let odd = out["oddSchedule"].as_str().unwrap();
    assert!(
        odd.contains(
            "Each run of `go` (a forever button repeats it), in order:\n1. `calculate-yield`\n"
        ),
        "{odd}"
    );
    assert!(
        odd.contains("`release-plot`, by each of the households, only when a condition holds"),
        "{odd}"
    );
}

#[test]
fn add_only_inserts_and_says_what_it_added() {
    let dir = aa4();
    let original = std::fs::read_to_string(dir.path().join(MODEL)).unwrap();
    let (layer, s) = session(dir.path());
    let change = call(
        &layer,
        s,
        "flow.add",
        json!({ "additions": [
            { "add": "procedure", "name": "pay-rent", "reporter": false, "owner": "agent:HOUSEHOLDS" },
            { "add": "call", "from": "proc:GO", "to": "proc:PAY-RENT", "after": 1 },
            { "add": "parameter", "name": "rent", "widget": "slider" }
        ] }),
    );
    assert_eq!(change["unchanged"], false);
    let edited = std::fs::read_to_string(dir.path().join(MODEL)).unwrap();
    let code = logos_nlogox::Nlogox::parse(edited.clone())
        .unwrap()
        .code()
        .unwrap();
    assert!(
        code.contains("to pay-rent  ; household procedure\nend"),
        "{code}"
    );
    assert!(code.contains("ask households [ pay-rent ]"), "{code}");
    assert!(edited.contains("variable=\"rent\""));
    // Every line of the original code is still there, in order.
    let before = logos_nlogox::Nlogox::parse(original)
        .unwrap()
        .code()
        .unwrap();
    let mut rest = code.as_str();
    for line in before.lines() {
        let at = rest
            .find(line)
            .unwrap_or_else(|| panic!("{line:?} missing"));
        rest = &rest[at + line.len()..];
    }
    // Refusals say why.
    let err = layer
        .call(
            s,
            "flow.add",
            json!({ "additions": [
            { "add": "procedure", "name": "go", "reporter": false }
        ] }),
        )
        .unwrap_err();
    assert!(err.message.contains("go is already defined"), "{err:?}");
}

#[test]
fn odd_template_takes_the_schedule() {
    let mut bindings = BTreeMap::new();
    bindings.insert(
        "schedule".into(),
        "Each run of `go`, in order:\n1. `move`\n".into(),
    );
    let item = AnalysisItem {
        kind: "odd_protocol_markdown".into(),
        bindings,
        ..AnalysisItem::default()
    };
    let cells = analysis_cells(&item, "python", &[], &[], None);
    let md = &cells.iter().find(|(k, _)| k == "markdown").unwrap().1;
    assert!(
        md.contains("3. **Overview — Process Overview and Scheduling** (from the model's code):\n   Each run of `go`, in order:\n   1. `move`\n4. **Design"),
        "{md}"
    );
    // Without it, the general text stays.
    let plain = AnalysisItem {
        kind: "odd_protocol_markdown".into(),
        ..AnalysisItem::default()
    };
    let cells = analysis_cells(&plain, "python", &[], &[], None);
    assert!(cells[0].1.contains("At each tick (`go`)"));
}

/// A copy of the fishery example: a blank model and its concept chart.
fn fishery() -> tempfile::TempDir {
    let dir = tempfile::tempdir().unwrap();
    let src = repo().join("app/dev/examples/fishery");
    for f in ["Fishery.nlogox", "Fishery.flow.json"] {
        std::fs::copy(src.join(f), dir.path().join(f)).unwrap();
    }
    dir
}

/// The assistant in one of its conversations, with a canvas for proposals like the app's.
fn assistant(dir: &std::path::Path, mode: Mode) -> (Layer, u64, std::sync::Arc<ProposalStoreRef>) {
    let mut host = TestHost::new();
    let store = std::sync::Arc::new(logos_capabilities::proposals::ProposalStore::new());
    host.proposals = Some(store.clone());
    let refs = std::sync::Arc::new(ProposalStoreRef {
        store,
        chart: host.chart.clone(),
        edits: host.chart_edits.clone(),
        asked: host.asked.clone(),
    });
    let layer = Layer::new(Box::new(host));
    let s = layer.open_session(Actor::Assistant, Channel::App, Some(dir.to_path_buf()));
    layer.set_permissions(
        s,
        Permissions {
            mode,
            ..Permissions::default()
        },
    );
    layer.set_conversation(s, Some(("chat-1".into(), "The fishery".into())));
    call(
        &layer,
        s,
        "project.open",
        json!({ "path": "Fishery.nlogox" }),
    );
    (layer, s, refs)
}

/// What a test reads from the host after handing it to the layer.
struct ProposalStoreRef {
    store: std::sync::Arc<logos_capabilities::proposals::ProposalStore>,
    chart: std::sync::Arc<std::sync::Mutex<logos_capabilities::ChartApproval>>,
    edits: std::sync::Arc<std::sync::Mutex<Vec<logos_capabilities::ChartEdited>>>,
    asked: std::sync::Arc<std::sync::Mutex<Vec<logos_capabilities::ApprovalRequest>>>,
}

fn add_state(id: &str, name: &str) -> serde_json::Value {
    json!({ "op": "add", "block": {
        "id": id, "kind": "state", "name": name, "owner": "agent:OBSERVER", "x": 0, "y": 0,
        "description": "Tonnes the fishers may land each year. Starts at 200."
    }})
}

#[test]
fn concept_edits_wait_on_the_canvas_or_are_made_as_the_setting_says() {
    use logos_capabilities::proposals::{ProposalOutcome, Proposer};
    use logos_capabilities::{ApprovalChoice, Approve, ErrorKind};
    use logos_project::flow::FlowFile;
    use logos_project::flow::proposal::ChangeKind;
    let dir = fishery();
    let chart = dir.path().join("Fishery.flow.json");
    let original = std::fs::read_to_string(&chart).unwrap();
    let model = dir.path().join("Fishery.nlogox");
    let (layer, s, host) = assistant(dir.path(), Mode::AskBeforeEveryChange);
    let quota = json!({ "edits": [
        add_state("concept:13", "Quota"),
        { "op": "connect", "from": "concept:13", "to": "concept:7", "sign": "-" },
        { "op": "changeEdge", "from": "concept:13", "to": "concept:7", "slider": true }
    ]});

    // Read only changes nothing.
    let mut p = layer.session(s).unwrap().permissions;
    p.mode = Mode::ReadOnly;
    layer.set_permissions(s, p.clone());
    let e = layer.call(s, "flow.concept", quota.clone()).unwrap_err();
    assert_eq!(e.kind, ErrorKind::Refused);
    p.mode = Mode::AskBeforeEveryChange;
    layer.set_permissions(s, p);

    // All or none: an edge to a block that isn't there refuses the whole batch.
    let e = layer
        .call(
            s,
            "flow.concept",
            json!({ "edits": [add_state("concept:13", "Quota"),
                { "op": "connect", "from": "concept:13", "to": "concept:99" }] }),
        )
        .unwrap_err();
    assert_eq!(e.kind, ErrorKind::InvalidParams);
    assert!(host.store.waiting(&model, "Fishery.flow.json").is_none());

    // Manual, the default: the file stays as it was, the edits wait, and no card is shown.
    let out = call(&layer, s, "flow.concept", quota.clone());
    assert_eq!(
        out["summary"],
        "Proposed 3 chart edits; they wait for the user on the Flowchart"
    );
    assert_eq!(std::fs::read_to_string(&chart).unwrap(), original);
    assert!(host.asked.lock().unwrap().is_empty());
    let (by, label, waiting) = host.store.waiting(&model, "Fishery.flow.json").unwrap();
    assert_eq!(label, "the assistant (\"The fishery\")");
    assert_eq!(by.conversation.as_deref(), Some("chat-1"));
    assert_eq!(waiting.len(), 3);
    assert_eq!(out["waiting"][1]["needs"], json!([waiting[0].id]));
    // The new state was placed beside the process it acts on, not at (0, 0).
    let placed = &out["waiting"][0]["edit"]["block"];
    assert_eq!(
        (placed["x"].as_f64(), placed["y"].as_f64()),
        (Some(-240.0), Some(376.0))
    );

    // Another chat's chart edits are refused while these wait.
    layer.set_conversation(s, Some(("chat-2".into(), "Another".into())));
    let e = layer.call(s, "flow.concept", quota.clone()).unwrap_err();
    assert_eq!(e.kind, ErrorKind::Refused);
    assert!(e.message.contains("\"The fishery\""), "{}", e.message);
    layer.set_conversation(s, Some(("chat-1".into(), "The fishery".into())));

    // The user approves the influence (which takes the state along) and dismisses the slider.
    let f = FlowFile::parse(&original).unwrap();
    let d = host
        .store
        .decide(
            &model,
            "Fishery.flow.json",
            &f,
            &[waiting[1].id],
            &[waiting[2].id],
        )
        .unwrap();
    assert_eq!(d.approved.len(), 2);
    assert!(d.file.planned.iter().any(|p| p.name == "Quota"));
    std::fs::write(&chart, d.file.to_json()).unwrap();
    assert!(host.store.waiting(&model, "Fishery.flow.json").is_none());

    // Auto: the edit is made at once, as one step for the Undo history.
    *host.chart.lock().unwrap() = logos_capabilities::ChartApproval {
        choice: ApprovalChoice::Auto,
        ..Default::default()
    };
    let before = std::fs::read_to_string(&chart).unwrap();
    let out = call(
        &layer,
        s,
        "flow.concept",
        json!({ "edits": [{ "op": "change", "id": "concept:5", "name": "Fish in the bay" }] }),
    );
    assert_eq!(
        out["applied"],
        json!(["\"Fish stock\": rename it \"Fish in the bay\""])
    );
    assert_eq!(out["waiting"], json!([]));
    // The call reports what the user decided on the earlier proposals.
    let outcomes: Vec<&str> = out["decided"]
        .as_array()
        .unwrap()
        .iter()
        .map(|d| d["outcome"].as_str().unwrap())
        .collect();
    assert_eq!(outcomes, ["approved", "approved", "dismissed"]);
    let after = FlowFile::parse(&std::fs::read_to_string(&chart).unwrap()).unwrap();
    assert!(after.planned.iter().any(|p| p.name == "Fish in the bay"));
    let edits = host.edits.lock().unwrap().clone();
    assert_eq!(edits.len(), 1);
    assert_eq!(edits[0].before, before);
    assert_eq!(edits[0].blocks, ["concept:5"]);
    assert!(
        host.store
            .take_decided(
                &model,
                &Proposer {
                    session: s,
                    conversation: Some("chat-1".into())
                }
            )
            .is_empty()
    );

    // By kind: adding is Auto and removing Manual, so one is made and one waits.
    *host.chart.lock().unwrap() = logos_capabilities::ChartApproval {
        choice: ApprovalChoice::ByKind,
        kinds: [(ChangeKind::Add, Approve::Auto)].into_iter().collect(),
    };
    let out = call(
        &layer,
        s,
        "flow.concept",
        json!({ "edits": [add_state("concept:14", "Fuel price"),
            { "op": "remove", "ids": ["concept:12"] }] }),
    );
    assert_eq!(
        out["summary"],
        "Made 1 chart edit; 1 wait for the user on the Flowchart"
    );
    let after = FlowFile::parse(&std::fs::read_to_string(&chart).unwrap()).unwrap();
    assert!(after.planned.iter().any(|p| p.id == "concept:14"));
    assert!(after.planned.iter().any(|p| p.id == "concept:12"));
    assert_eq!(
        host.store.waiting(&model, "Fishery.flow.json").unwrap().2[0].kind,
        ChangeKind::Remove
    );
    host.store
        .decide(
            &model,
            "Fishery.flow.json",
            &after,
            &[],
            &[out["waiting"][0]["id"].as_u64().unwrap()],
        )
        .unwrap();
    // An edit to a proposed block waits with it, even when its kind is Auto.
    *host.chart.lock().unwrap() = logos_capabilities::ChartApproval {
        choice: ApprovalChoice::ByKind,
        kinds: [(ChangeKind::Change, Approve::Auto)].into_iter().collect(),
    };
    let out = call(
        &layer,
        s,
        "flow.concept",
        json!({ "edits": [add_state("concept:15", "Boats"),
            { "op": "change", "id": "concept:15", "description": "How many boats go out." },
            { "op": "change", "id": "concept:14", "name": "Diesel price" }] }),
    );
    assert_eq!(
        out["decided"][0]["outcome"],
        json!(ProposalOutcome::Dismissed)
    );
    assert_eq!(
        out["applied"],
        json!(["\"Fuel price\": rename it \"Diesel price\""])
    );
    let waiting = out["waiting"].as_array().unwrap();
    assert_eq!(waiting.len(), 2);
    assert_eq!(waiting[1]["kind"], "change");
    assert_eq!(waiting[1]["needs"], json!([waiting[0]["id"]]));
}

#[test]
fn build_inserts_code_and_keeps_bindings_and_the_drawers_widgets() {
    use logos_project::flow::FlowFile;
    let dir = fishery();
    let model = dir.path().join("Fishery.nlogox");
    // "Ask before runs" edits freely, but Manual approval of Build code asks first.
    let (layer, s, host) = assistant(dir.path(), Mode::AskBeforeRunningOrSpending);
    let code_before = "globals [ quota ]\n\nto setup\n  clear-all\n  set quota 5\n  reset-ticks\nend\n\nto go\n  tick\nend\n";
    call(&layer, s, "model.set_code", json!({ "code": code_before }));
    let before = std::fs::read_to_string(&model).unwrap();
    let e = layer.call(s, "flow.build", json!({})).unwrap_err();
    assert!(e.message.contains("no one to ask"), "{}", e.message);
    let asked = host.asked.lock().unwrap().clone();
    assert_eq!(asked.len(), 1);
    assert_eq!(asked[0].capability, "flow.build");
    assert!(
        asked[0]
            .preview
            .change
            .as_ref()
            .is_some_and(|c| !c.unchanged)
    );
    assert_eq!(std::fs::read_to_string(&model).unwrap(), before);

    // Under Auto the mode decides, and "Ask before runs" makes the edit.
    host.chart.lock().unwrap().choice = logos_capabilities::ApprovalChoice::Auto;
    let out = call(&layer, s, "flow.build", json!({}));
    assert_eq!(host.asked.lock().unwrap().len(), 1);
    // The two the chart leaves open, and each new step in the existing go.
    assert!(out["todos"].as_u64().unwrap() > 2);
    assert!(
        out["toPlace"]
            .as_array()
            .unwrap()
            .iter()
            .any(|n| n == "initial-number-fishers")
    );
    // Only insertions: the code before is still there, every character in order (new names
    // go into the globals line, new lines before reset-ticks and tick).
    let after = std::fs::read_to_string(&model).unwrap();
    let code = logos_nlogox::Nlogox::parse(after.clone())
        .unwrap()
        .code()
        .unwrap();
    let mut rest = code.chars();
    assert!(
        code_before.chars().all(|c| rest.any(|a| a == c)),
        "only insertions into\n{code}"
    );
    assert!(code.contains("breed [ fishers fisher ]"), "{code}");
    // No widgets placed: they wait in the drawer, kept in the diagram file with the bindings.
    assert_eq!(after.matches("<slider").count(), 0);
    let f =
        FlowFile::parse(&std::fs::read_to_string(dir.path().join("Fishery.flow.json")).unwrap())
            .unwrap();
    assert!(f.planned.iter().filter(|p| p.code.is_some()).count() >= 10);
    assert!(f.widgets.iter().any(|w| w.name == "initial-number-fishers"));
    // Building again has nothing to add.
    let e = layer.call(s, "flow.build", json!({})).unwrap_err();
    assert_eq!(
        e.message,
        "Everything in the concept chart already has code."
    );
}

#[test]
fn concept_edits_and_build_act_on_the_chart_named() {
    use logos_capabilities::ErrorKind;
    use logos_project::flow::{FlowFile, charts};
    let dir = fishery();
    let model = dir.path().join("Fishery.nlogox");
    let first = dir.path().join("Fishery.flow.json");
    let original = std::fs::read_to_string(&first).unwrap();
    let main = charts::find(&model, None).unwrap();
    let annual = charts::create(&model, "annual", Some(&main)).unwrap();
    let (layer, s, host) = assistant(dir.path(), Mode::AskBeforeRunningOrSpending);
    host.chart.lock().unwrap().choice = logos_capabilities::ApprovalChoice::Auto;

    // flow.read lists the charts and reads the one named.
    let out = call(&layer, s, "flow.read", json!({ "chart": "annual" }));
    assert_eq!(out["chart"]["name"], "annual");
    assert_eq!(out["chart"]["main"], false);
    let names: Vec<&str> = out["charts"]
        .as_array()
        .unwrap()
        .iter()
        .map(|c| c["name"].as_str().unwrap())
        .collect();
    assert_eq!(names, ["Chart 1", "annual"]);
    let e = layer
        .call(s, "flow.read", json!({ "chart": "weekly" }))
        .unwrap_err();
    assert_eq!(e.kind, ErrorKind::InvalidParams);
    assert!(e.message.contains("\"annual\""), "{}", e.message);

    // An edit to the annual chart changes its file only, and says which chart it was.
    let out = call(
        &layer,
        s,
        "flow.concept",
        json!({ "chart": "annual", "edits": [
            { "op": "chart", "settings": { "timeUnit": "year" } },
            { "op": "change", "id": "concept:5", "name": "Fish each year" }
        ] }),
    );
    assert_eq!(out["applied"].as_array().unwrap().len(), 2);
    assert_eq!(std::fs::read_to_string(&first).unwrap(), original);
    let f = FlowFile::parse(&std::fs::read_to_string(annual.path(&model)).unwrap()).unwrap();
    assert_eq!(f.chart.unwrap().time_unit, "year");
    assert!(f.planned.iter().any(|p| p.name == "Fish each year"));
    assert_eq!(host.edits.lock().unwrap()[0].chart, "annual");

    // Proposals wait for their own chart.
    host.chart.lock().unwrap().choice = logos_capabilities::ApprovalChoice::Manual;
    call(
        &layer,
        s,
        "flow.concept",
        json!({ "chart": "annual", "edits": [add_state("concept:20", "Rainfall")] }),
    );
    assert!(host.store.waiting(&model, &annual.file).is_some());
    assert!(host.store.waiting(&model, "Fishery.flow.json").is_none());
    host.store.close_chart(&model, &annual.file);

    // A chart can be made with the edits; edits that don't fit take it away again.
    let out = call(
        &layer,
        s,
        "flow.concept",
        json!({ "chart": "yearly", "create": true, "copyOf": "annual", "edits": [] }),
    );
    assert_eq!(out["chart"]["file"], "Fishery.yearly.flow.json");
    let yearly = dir.path().join("Fishery.yearly.flow.json");
    assert!(
        FlowFile::parse(&std::fs::read_to_string(&yearly).unwrap())
            .unwrap()
            .planned
            .iter()
            .any(|p| p.name == "Fish each year")
    );
    let e = layer
        .call(
            s,
            "flow.concept",
            json!({ "chart": "weekly", "create": true,
                "edits": [{ "op": "connect", "from": "concept:1", "to": "concept:99" }] }),
        )
        .unwrap_err();
    assert_eq!(e.kind, ErrorKind::InvalidParams);
    assert!(!dir.path().join("Fishery.weekly.flow.json").exists());

    // Build code builds from the main chart only.
    host.chart.lock().unwrap().choice = logos_capabilities::ApprovalChoice::Auto;
    let e = layer
        .call(s, "flow.build", json!({ "chart": "annual" }))
        .unwrap_err();
    assert_eq!(e.kind, ErrorKind::InvalidParams);
    assert!(
        e.message.contains("main chart, \"Chart 1\""),
        "{}",
        e.message
    );
    charts::make_main(&model, &annual).unwrap();
    call(&layer, s, "flow.build", json!({ "chart": "annual" }));
    let f = FlowFile::parse(&std::fs::read_to_string(annual.path(&model)).unwrap()).unwrap();
    assert!(f.main && !f.widgets.is_empty());
    assert_eq!(std::fs::read_to_string(&first).unwrap(), original);
}

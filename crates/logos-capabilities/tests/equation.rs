//! Landscape equations in a model's code (`equation.*`): the catalog, the preview and the apply on
//! a fixture model, undo, the refusals (a different file of the same name, name clashes, include
//! order), and the inserted code run on the native engine against the numbers recorded from
//! NetLogo 7.0.4 (`corpus/landscape/equations/equations-nls-netlogo.txt`, bit for bit).
//!
//! The one NetLogo test is ignored by default because it needs NetLogo 7.0.4 and the bridge jar
//! (`LOGOS_BRIDGE_JAR`): it runs every inserted procedure, the wind step too, in NetLogo and in
//! the native engine and compares every number as a double.
//!
//! ```text
//! cargo test -p logos-capabilities --test equation -- --ignored --test-threads=1
//! ```

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use logos_bridge_client::Bridge;
use logos_capabilities::equation::{EQUATIONS_NLS, TERRAIN_NLS, WIND_EROSION_NLS};
use logos_capabilities::{Actor, Channel, Layer, Mode, Permissions};
use logos_protocol::NlValue;
use serde_json::{Value, json};

mod common;
use common::*;

const MODEL: &str = "m.nlogox";

fn model_text(code: &str) -> String {
    format!(
        "<?xml version=\"1.0\" encoding=\"utf-8\"?>\n<model version=\"NetLogo 7.0.4\" snapToGrid=\"true\">\n  <code><![CDATA[{code}]]></code>\n  <widgets>\n    <view x=\"210\" wrappingAllowedX=\"false\" y=\"10\" frameRate=\"30.0\" minPycor=\"0\" height=\"280\" showTickCounter=\"true\" patchSize=\"30.0\" fontSize=\"10\" wrappingAllowedY=\"false\" width=\"370\" tickCounterLabel=\"ticks\" maxPycor=\"8\" updateMode=\"1\" maxPxcor=\"11\" minPxcor=\"0\"></view>\n  </widgets>\n  <info></info>\n  <turtleShapes></turtleShapes>\n  <linkShapes></linkShapes>\n</model>\n"
    )
}

/// The world of `tools/landscape/equations_nls_check.py`, plus a wind product.
const FIXTURE: &str = r#"patches-own [ gcol grow elevation cost-per-meter wind-product ]

to setup
  clear-all
  ask patches [
    set gcol pxcor - min-pxcor
    set grow max-pycor - pycor
    set elevation 200 + 25 * sin (gcol * 47 + grow * 13) + 0.37 * gcol * grow + 6 * cos (grow * 71)
    set cost-per-meter 1 + 0.5 * ((gcol * 7 + grow * 3) mod 5) + 0.1234 * sin (gcol * 29)
    set wind-product 0.00002 * (1 + (gcol * 3 + grow * 5) mod 7)
  ]
  ask patches with [ gcol = 3 and grow = 2 ] [ set elevation -9999 ]
  ask patches with [ gcol = 8 and grow = 5 ] [ set cost-per-meter -9999 ]
  reset-ticks
end

to go
  tick
end
"#;

fn project(code: &str) -> tempfile::TempDir {
    let dir = tempfile::tempdir().unwrap();
    std::fs::write(dir.path().join(MODEL), model_text(code)).unwrap();
    dir
}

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

fn try_call(layer: &Layer, s: u64, name: &str, params: Value) -> Result<Value, String> {
    layer.call(s, name, params).map_err(|e| format!("{e:?}"))
}

fn read_model(dir: &Path) -> String {
    std::fs::read_to_string(dir.join(MODEL)).unwrap()
}

fn code_of(dir: &Path) -> String {
    logos_nlogox::Nlogox::parse(read_model(dir))
        .unwrap()
        .code()
        .unwrap()
}

fn same_file(dir: &Path, name: &str, library: &str) -> bool {
    std::fs::read_to_string(dir.join(name))
        .map(|t| t.replace("\r\n", "\n") == library.replace("\r\n", "\n"))
        .unwrap_or(false)
}

#[test]
fn the_catalog_lists_eight_and_gives_the_reason_for_the_rest() {
    let dir = project(FIXTURE);
    let (layer, s) = editing(dir.path());
    let catalog = call(&layer, s, "equation.list", json!({}));
    let all = catalog["equations"].as_array().unwrap();
    let ids = |available: bool| -> Vec<&str> {
        all.iter()
            .filter(|e| e["available"] == available && e["kind"] == "patch-layer")
            .map(|e| e["id"].as_str().unwrap())
            .collect()
    };
    assert_eq!(
        ids(true),
        [
            "slope",
            "hillshade",
            "flow-accumulation",
            "cost-distance",
            "wetness-index",
            "hillslope-diffusion",
            "walking-time",
            "wind-erosion"
        ]
    );
    assert_eq!(
        ids(false),
        [
            "stream-power",
            "usped",
            "viewshed",
            "flow-accumulation-other"
        ]
    );
    for e in all.iter().filter(|e| e["kind"] == "patch-layer") {
        assert_eq!(e["subject"], "Earth science", "{e}");
        assert!(e["topic"].is_string() && e["evidence"].is_string(), "{e}");
        if e["available"] == true {
            assert_eq!(e["status"], "from-showcase", "{e}");
            assert!(e["result"]["name"].is_string(), "{e}");
            assert!(!e["inputs"].as_array().unwrap().is_empty(), "{e}");
            assert!(e["procedure"].as_str().unwrap().starts_with("update-"));
        } else {
            assert!(e["unavailableReason"].as_str().unwrap().len() > 20, "{e}");
        }
    }
    let err = try_call(
        &layer,
        s,
        "equation.apply",
        json!({ "equation": "viewshed" }),
    )
    .unwrap_err();
    assert!(err.contains("cannot be put in code yet"), "{err}");
    let err = try_call(&layer, s, "equation.apply", json!({ "equation": "nope" })).unwrap_err();
    assert!(err.contains("No equation named"), "{err}");
}

#[test]
fn applies_slope_with_a_preview_and_one_undoable_edit() {
    let dir = project(FIXTURE);
    let (layer, s) = editing(dir.path());
    let before = read_model(dir.path());

    let preview = call(
        &layer,
        s,
        "equation.preview",
        json!({ "equation": "hillshade" }),
    );
    // A preview changes nothing: not the model, not the folder.
    assert_eq!(read_model(dir.path()), before);
    assert!(!dir.path().join("terrain.nls").exists());
    assert_eq!(preview["procedure"], "update-hillshade");
    assert_eq!(preview["addedVariables"], json!(["relief"]));
    assert_eq!(preview["files"][0]["action"], "copy");
    assert!(
        preview["procedureText"]
            .as_str()
            .unwrap()
            .contains("to update-hillshade [ cell-size azimuth altitude ]")
    );
    assert!(preview["change"].is_object());

    let out = call(
        &layer,
        s,
        "equation.apply",
        json!({ "equation": "hillshade" }),
    );
    assert_eq!(out["files"][0]["name"], "terrain.nls");
    assert_eq!(out["files"][0]["wrote"], true);
    assert!(same_file(dir.path(), "terrain.nls", TERRAIN_NLS));
    let code = code_of(dir.path());
    assert!(code.starts_with("__includes [ \"terrain.nls\" ]"), "{code}");
    assert!(
        code.contains("patches-own [ gcol grow elevation cost-per-meter wind-product relief ]")
    );
    assert!(code.contains("to update-hillshade [ cell-size azimuth altitude ]"));
    assert!(code.contains(
        "ls-put [ [ p v ] -> ask p [ set relief v ] ] ls-hillshade z true azimuth altitude"
    ));
    // The plain NetLogo only: never a landscape: primitive.
    assert!(!code.contains("landscape:"), "{code}");
    assert_eq!(out["state"]["equations"][1]["applied"], true);

    // Undo is the host's edit stack: the text before comes back whole, and the copied library
    // file stays (as ecology.nls does).
    let after = read_model(dir.path());
    assert_ne!(after, before);
    std::fs::write(dir.path().join(MODEL), &before).unwrap();
    assert!(!code_of(dir.path()).contains("terrain.nls"));
    assert!(dir.path().join("terrain.nls").is_file());

    // Applying again finds the library already copied and the same.
    let (layer, s) = editing(dir.path());
    let again = call(
        &layer,
        s,
        "equation.apply",
        json!({ "equation": "hillshade" }),
    );
    assert_eq!(again["files"][0]["wrote"], false);
    assert_eq!(read_model(dir.path()), after);
}

#[test]
fn includes_terrain_first_and_each_library_once() {
    let dir = project(FIXTURE);
    let (layer, s) = editing(dir.path());
    call(
        &layer,
        s,
        "equation.apply",
        json!({ "equation": "wetness-index", "inputs": { "flow-accumulation": "elevation", "slope": "elevation" } }),
    );
    let code = code_of(dir.path());
    assert!(
        code.starts_with("__includes [ \"terrain.nls\" \"equations.nls\" ]"),
        "{code}"
    );
    assert!(same_file(dir.path(), "terrain.nls", TERRAIN_NLS));
    assert!(same_file(dir.path(), "equations.nls", EQUATIONS_NLS));
    call(
        &layer,
        s,
        "equation.apply",
        json!({ "equation": "slope", "result": "steepness" }),
    );
    let code = code_of(dir.path());
    assert_eq!(code.matches("terrain.nls").count(), 1, "{code}");
    assert!(code.contains("to update-slope [ cell-size ]"));
    assert!(code.contains("set steepness v"));
    assert!(code.contains("patches-own [ gcol grow elevation cost-per-meter wind-product wetness-index steepness ]"), "{code}");
}

#[test]
fn equations_before_terrain_is_refused() {
    let code = format!("__includes [ \"equations.nls\" \"terrain.nls\" ]\n{FIXTURE}");
    let dir = project(&code);
    let (layer, s) = editing(dir.path());
    let err = try_call(
        &layer,
        s,
        "equation.apply",
        json!({ "equation": "walking-time", "inputs": {} }),
    )
    .unwrap_err();
    assert!(err.contains("terrain.nls must be included first"), "{err}");
}

#[test]
fn a_different_file_of_the_same_name_stops_the_apply() {
    let dir = project(FIXTURE);
    std::fs::write(dir.path().join("terrain.nls"), "; my own terrain\n").unwrap();
    let before = read_model(dir.path());
    let (layer, s) = editing(dir.path());
    for method in ["equation.preview", "equation.apply"] {
        let err = try_call(&layer, s, method, json!({ "equation": "slope" })).unwrap_err();
        assert!(err.contains("different file named terrain.nls"), "{err}");
    }
    assert_eq!(read_model(dir.path()), before);
    assert_eq!(
        std::fs::read_to_string(dir.path().join("terrain.nls")).unwrap(),
        "; my own terrain\n"
    );
}

#[test]
fn name_clashes_and_missing_inputs_are_refused_before_anything_is_written() {
    let dir = project(&format!(
        "globals [ slope update-hillshade-x ]\n{FIXTURE}\nto ls-setup\nend\n\nto update-slope\nend\n"
    ));
    let before = read_model(dir.path());
    let (layer, s) = editing(dir.path());
    let refused =
        |params: Value| -> String { try_call(&layer, s, "equation.apply", params).unwrap_err() };
    // The result's name is a global, not a patch variable.
    let e = refused(json!({ "equation": "slope" }));
    assert!(e.contains("not a patch variable"), "{e}");
    // The procedure's name is taken (the equation is already in the code).
    let e = refused(json!({ "equation": "slope", "result": "steepness" }));
    assert!(e.contains("update-slope"), "{e}");
    // The library defines ls-setup, which the model defines too.
    let e = refused(json!({ "equation": "hillshade" }));
    assert!(e.contains("ls-setup") && e.contains("terrain.nls"), "{e}");
    // An input the model lacks.
    let e = refused(json!({ "equation": "hillshade", "inputs": { "elevation": "height" } }));
    assert!(e.contains("no patch variable of that name"), "{e}");
    // An input that is also the result.
    let e = refused(json!({ "equation": "hillshade", "result": "elevation" }));
    assert!(e.contains("write over"), "{e}");
    // A bad name.
    let e = refused(json!({ "equation": "hillshade", "procedure": "2 bad" }));
    assert!(e.contains("not a NetLogo procedure name"), "{e}");
    assert_eq!(read_model(dir.path()), before);
    assert!(!dir.path().join("terrain.nls").exists());
}

#[test]
fn locals_that_clash_with_the_models_names_are_renamed_in_the_procedure() {
    // `accumulation` is a local of update-wetness-index only: the procedure is renamed to fit.
    let dir = project(&format!(
        "globals [ accumulation ]
{FIXTURE}"
    ));
    let (layer, s) = editing(dir.path());
    let out = call(
        &layer,
        s,
        "equation.preview",
        json!({ "equation": "wetness-index", "inputs": { "flow-accumulation": "elevation", "slope": "elevation" } }),
    );
    let text = out["procedureText"].as_str().unwrap();
    assert!(text.contains("let accumulation-arg ls-get"), "{text}");
    assert!(
        out["notes"][0].as_str().unwrap().contains("accumulation"),
        "{out}"
    );
    // `kappa` is a name inside terrain.nls and equations.nls, which are copied unchanged: the
    // model has to give way.
    let dir = project(&format!(
        "globals [ kappa ]
{FIXTURE}"
    ));
    let (layer, s) = editing(dir.path());
    let e = try_call(
        &layer,
        s,
        "equation.preview",
        json!({ "equation": "hillslope-diffusion" }),
    )
    .unwrap_err();
    assert!(e.contains("kappa") && e.contains("copied unchanged"), "{e}");
}

#[test]
fn setup_calls_need_their_arguments_and_go_before_reset_ticks() {
    let dir = project(FIXTURE);
    let (layer, s) = editing(dir.path());
    let e = try_call(
        &layer,
        s,
        "equation.apply",
        json!({ "equation": "hillslope-diffusion", "callInSetup": true, "arguments": { "cell-size": "30" } }),
    )
    .unwrap_err();
    assert!(e.contains("needs a value for kappa"), "{e}");
    call(
        &layer,
        s,
        "equation.apply",
        json!({
            "equation": "hillshade",
            "callInSetup": true,
            "arguments": { "cell-size": "30" }
        }),
    );
    let code = code_of(dir.path());
    assert!(
        code.contains("  update-hillshade 30 315 45\n  reset-ticks\nend"),
        "{code}"
    );
    let state = call(&layer, s, "equation.read", json!({}));
    assert_eq!(state["equations"][1]["called"], true);
    assert_eq!(state["hasSetup"], true);
    // No setup, no call.
    let dir = project("patches-own [ elevation ]\nto go\n  tick\nend\n");
    let (layer, s) = editing(dir.path());
    let e = try_call(
        &layer,
        s,
        "equation.apply",
        json!({ "equation": "slope", "callInSetup": true, "arguments": { "cell-size": "30" } }),
    )
    .unwrap_err();
    assert!(e.contains("no setup procedure"), "{e}");
}

// ------------------------------------------------------------------ the inserted code, run

/// Every procedure applied with its default names, one after the other.
fn applied_model() -> tempfile::TempDir {
    let dir = project(FIXTURE);
    let (layer, s) = editing(dir.path());
    for id in [
        "slope",
        "hillshade",
        "flow-accumulation",
        "cost-distance",
        "wetness-index",
        "hillslope-diffusion",
        "walking-time",
        "wind-erosion",
    ] {
        call(&layer, s, "equation.apply", json!({ "equation": id }));
    }
    dir
}

/// The numbers of one grid, in patch order, from a workspace.
fn grid(bridge: &Bridge, ws: logos_protocol::WorkspaceId, variable: &str) -> Vec<f64> {
    let reporter = format!("ls-get [ p -> [ {variable} ] of p ]");
    let r = bridge.observe(ws, &[reporter.as_str()]).unwrap();
    match r.values.into_iter().next().unwrap() {
        Ok(NlValue::List(items)) => items
            .into_iter()
            .map(|v| match v {
                NlValue::Number(n) => n,
                other => panic!("{variable}: {other:?}"),
            })
            .collect(),
        other => panic!("{variable}: {other:?}"),
    }
}

/// What each inserted procedure gives on the fixture world, by the names the check records.
fn run_all(bridge: &Bridge, model: &Path) -> BTreeMap<String, Vec<f64>> {
    let opened = bridge.open(model).unwrap();
    assert!(opened.compiled, "{:?}", opened.errors);
    let ws = opened.workspace;
    let mut out = BTreeMap::new();
    bridge.command(ws, "setup").unwrap();
    let mut step = |name: &str, command: &str, variable: &str| {
        bridge.command(ws, command).unwrap();
        out.insert(name.to_owned(), grid(bridge, ws, variable));
    };
    step("update-slope", "update-slope 30", "slope");
    step(
        "update-hillshade-315-45",
        "update-hillshade 30 315 45",
        "relief",
    );
    step(
        "update-hillshade-100.5-23.7",
        "update-hillshade 30 100.5 23.7",
        "relief",
    );
    step(
        "update-flow-accumulation",
        "update-flow-accumulation 30",
        "flow-accumulation",
    );
    step(
        "update-cost-distance-two-sources",
        "update-cost-distance 30 (patch-set (patch 1 7) (patch 10 1))",
        "travel-cost",
    );
    step(
        "update-cost-distance-one-source",
        "update-cost-distance 30 (patch-set patch 6 4)",
        "travel-cost",
    );
    step(
        "update-wetness-index",
        "update-wetness-index 30",
        "wetness-index",
    );
    step(
        "update-hillslope-diffusion-200-1",
        "update-hillslope-diffusion 30 200 1",
        "elevation-change",
    );
    step(
        "update-hillslope-diffusion-50-2.5",
        "update-hillslope-diffusion 30 50 2.5",
        "elevation-change",
    );
    step(
        "update-walking-time-two-sources",
        "update-walking-time 30 (patch-set (patch 1 7) (patch 10 1))",
        "walking-seconds",
    );
    step(
        "update-walking-time-one-source",
        "update-walking-time 30 (patch-set patch 6 4)",
        "walking-seconds",
    );
    // The wind: two headings with half the wind each, the loss added up.
    bridge
        .command(ws, "ask patches [ set soil-loss 0 ]")
        .unwrap();
    step(
        "update-wind-erosion-270-90",
        "update-wind-erosion 30 270 0.5 update-wind-erosion 30 90 0.5",
        "soil-loss",
    );
    let _ = bridge.dispose(ws);
    out
}

fn recorded() -> BTreeMap<String, Vec<f64>> {
    let path = repo().join("corpus/landscape/equations/equations-nls-netlogo.txt");
    std::fs::read_to_string(&path)
        .unwrap()
        .lines()
        .filter_map(|line| {
            let (name, rest) = line.split_once('=')?;
            let values: Option<Vec<f64>> = rest.split(',').map(|f| f.trim().parse().ok()).collect();
            Some((name.to_owned(), values?))
        })
        .collect()
}

fn same_bits(a: &[f64], b: &[f64], what: &str) {
    assert_eq!(a.len(), b.len(), "{what}: lengths");
    for (i, (x, y)) in a.iter().zip(b).enumerate() {
        assert!(
            x.to_bits() == y.to_bits() || (x == y),
            "{what}, patch {i}: {x} and {y}"
        );
    }
}

#[test]
fn the_inserted_code_runs_on_the_native_engine_with_netlogos_recorded_numbers() {
    let dir = applied_model();
    // Everything the wind step sums over is finite and the wind did something.
    let native = logos_native_bridge::start().unwrap();
    let ours = run_all(&native, &dir.path().join(MODEL));
    let theirs = recorded();
    for (name, values) in &ours {
        if let Some(netlogo) = theirs.get(name) {
            same_bits(values, netlogo, name);
        } else {
            assert_eq!(name, "update-wind-erosion-270-90", "no record of {name}");
        }
    }
    assert_eq!(ours.len(), 12);
    let wind = &ours["update-wind-erosion-270-90"];
    assert!(wind.iter().all(|v| v.is_finite()));
    assert!(wind.iter().any(|v| *v != 0.0), "the wind did nothing");
    // The soil that leaves some patches lands on others or leaves the world: the sum is what
    // left the world, never more than the wind lifted (a patch's loss is its lift minus its
    // deposits), so no patch loses more than the sweep's capacity.
    assert!(wind.iter().all(|v| v.abs() < 1000.0));
}

#[test]
fn the_library_files_beside_the_model_are_the_librarys_own() {
    let dir = applied_model();
    assert!(same_file(dir.path(), "terrain.nls", TERRAIN_NLS));
    assert!(same_file(dir.path(), "equations.nls", EQUATIONS_NLS));
    assert!(same_file(dir.path(), "wind-erosion.nls", WIND_EROSION_NLS));
    let code = code_of(dir.path());
    assert!(
        code.starts_with("__includes [ \"terrain.nls\" \"equations.nls\" \"wind-erosion.nls\" ]"),
        "{code}"
    );
    assert!(!code.contains("landscape:"));
    let state = {
        let (layer, s) = editing(dir.path());
        call(&layer, s, "equation.read", json!({}))
    };
    for e in state["equations"].as_array().unwrap() {
        if e["kind"] == "patch-layer" {
            assert_eq!(e["applied"], true, "{e}");
            assert_eq!(e["resultDeclared"], true, "{e}");
        } else {
            // The library reporters were not applied here.
            assert_eq!(e["applied"], false, "{e}");
        }
    }
}

#[test]
#[ignore = "needs NetLogo 7.0.4 and the bridge jar; runs with the NetLogo tests"]
fn netlogo_and_logos_give_the_same_bits_for_every_inserted_procedure() {
    use logos_bridge_client::{BridgeConfig, find_bridge_jar, find_netlogo_home};
    let dir = applied_model();
    let model: PathBuf = dir.path().join(MODEL);
    let native = logos_native_bridge::start().unwrap();
    let home = find_netlogo_home("7.0.4").expect("NetLogo 7.0.4");
    let jar = find_bridge_jar().expect("the bridge jar (LOGOS_BRIDGE_JAR)");
    let netlogo = Bridge::spawn(&BridgeConfig::new(home, "7.0.4", jar)).expect("NetLogo's bridge");
    let ours = run_all(&native, &model);
    let theirs = run_all(&netlogo, &model);
    let _ = netlogo.shutdown();
    assert_eq!(ours.len(), 12);
    for (name, values) in &ours {
        same_bits(values, &theirs[name], name);
    }
}

// ============================================================================
// Reporter equations (equations/catalog.jsonl)
// ============================================================================

const REPORTER_MODEL: &str = "globals [ population ]\n\nto setup\n  clear-all\n  set population 10\n  reset-ticks\nend\n\nto go\n  tick\nend\n";

fn library_file(name: &str) -> &'static str {
    logos_capabilities::equation::REPORTER_LIBRARY
        .iter()
        .find(|(n, _)| *n == name)
        .map(|(_, t)| *t)
        .unwrap()
}

#[test]
fn the_catalog_has_the_reporters_with_subject_status_and_code() {
    let dir = project(REPORTER_MODEL);
    let (layer, s) = editing(dir.path());
    let catalog = call(&layer, s, "equation.list", json!({}));
    let all = catalog["equations"].as_array().unwrap();
    let find = |id: &str| all.iter().find(|e| e["id"] == id).unwrap().clone();
    let logistic = find("logistic-growth");
    assert_eq!(logistic["kind"], "reporter");
    assert_eq!(logistic["status"], "draft");
    assert_eq!(logistic["subject"], "Ecology");
    assert_eq!(logistic["subjects"], json!(["Ecology"]));
    assert_eq!(logistic["reporter"], "logistic-growth-step");
    assert_eq!(logistic["libraryFile"], "eq-ecology.nls");
    assert_eq!(logistic["files"], json!(["eq-ecology.nls"]));
    assert_eq!(logistic["procedure"], "");
    assert!(logistic["result"].is_null() && logistic["inputs"] == json!([]));
    assert_eq!(
        logistic["callTemplate"],
        "logistic-growth-step n-now growth-r capacity-k dt-step"
    );
    assert_eq!(logistic["returns"]["valueType"], "number");
    assert_eq!(logistic["usesRandom"], false);
    let code = logistic["code"].as_str().unwrap();
    assert!(code.starts_with("; Logistic growth"), "{code}");
    assert!(code.contains("to-report logistic-growth-step [ n-now growth-r capacity-k dt-step ]"));
    assert!(code.trim_end().ends_with("end"));
    assert!(logistic["source"].as_str().unwrap().contains("Verhulst"));
    let fermi = find("fermi-imitation");
    assert_eq!(fermi["status"], "from-showcase");
    assert!(fermi["source"].is_null());
    assert_eq!(fermi["arguments"][2]["default"], "1");
    // Every entry carries the catalog's fields, and its status is one of the three words.
    for e in all {
        for field in ["kind", "subject", "subjects", "topic", "status", "evidence"] {
            assert!(!e[field].is_null(), "{field} of {e}");
        }
        let status = e["status"].as_str().unwrap();
        assert!(
            ["checked", "draft", "from-showcase"].contains(&status),
            "status {status} of {}",
            e["id"]
        );
        // Policy for the library equations: none is marked checked until a person has compared it
        // with its source. Marking one checked after that comparison means changing this line too.
        if e["kind"] == "reporter" || e["kind"] == "page-only" {
            assert_ne!(
                status, "checked",
                "{} is checked without a person's check",
                e["id"]
            );
        }
    }
}

#[test]
fn applies_a_reporter_by_copying_its_file_and_adding_the_include_once() {
    let dir = project(REPORTER_MODEL);
    let (layer, s) = editing(dir.path());
    let before = code_of(dir.path());
    let preview = call(
        &layer,
        s,
        "equation.preview",
        json!({ "equation": "logistic-growth", "arguments": { "n-now": "population", "growth-r": "0.5", "capacity-k": "count patches" } }),
    );
    assert_eq!(preview["kind"], "reporter");
    assert_eq!(
        preview["callTemplate"],
        "logistic-growth-step population 0.5 (count patches) 1"
    );
    assert!(preview["setupCall"].is_null());
    assert_eq!(preview["addedVariables"], json!([]));
    assert_eq!(preview["files"][0]["action"], "copy");
    assert!(
        !dir.path().join("eq-ecology.nls").exists(),
        "the preview wrote a file"
    );
    assert_eq!(code_of(dir.path()), before);

    let out = call(
        &layer,
        s,
        "equation.apply",
        json!({ "equation": "logistic-growth", "arguments": { "n-now": "population", "growth-r": "0.5", "capacity-k": "100" } }),
    );
    assert_eq!(out["kind"], "reporter");
    assert_eq!(out["procedure"], "logistic-growth-step");
    assert_eq!(out["files"][0]["wrote"], true);
    assert!(same_file(
        dir.path(),
        "eq-ecology.nls",
        library_file("eq-ecology.nls")
    ));
    let after = code_of(dir.path());
    assert!(after.contains("\"eq-ecology.nls\""), "{after}");
    // Nothing but the include changes: no procedure is added to the model's own code.
    assert!(!after.contains("to-report logistic-growth-step"));
    assert!(after.contains("to setup") && after.contains("to go"));
    let mine = out["state"]["equations"]
        .as_array()
        .unwrap()
        .iter()
        .find(|e| e["id"] == "logistic-growth")
        .unwrap()
        .clone();
    assert_eq!(mine["applied"], true);
    assert_eq!(mine["kind"], "reporter");
    assert_eq!(mine["called"], false);

    // Twice: nothing changes, and it says so.
    let again = call(
        &layer,
        s,
        "equation.apply",
        json!({ "equation": "logistic-growth", "arguments": { "n-now": "population", "growth-r": "0.5", "capacity-k": "100" } }),
    );
    assert_eq!(code_of(dir.path()), after);
    assert!(
        again["summary"]
            .as_str()
            .unwrap()
            .contains("already in the code"),
        "{again}"
    );
    assert_eq!(again["files"][0]["wrote"], false);
    assert_eq!(after.matches("eq-ecology.nls").count(), 1);

    // A second library file goes in the same include list.
    call(
        &layer,
        s,
        "equation.apply",
        json!({ "equation": "fermi-imitation", "arguments": { "own-payoff": "1", "peer-payoff": "2" } }),
    );
    let both = code_of(dir.path());
    assert_eq!(both.matches("eq-ecology.nls").count(), 1);
    assert_eq!(both.matches("eq-memetics.nls").count(), 1);
    assert!(same_file(
        dir.path(),
        "eq-memetics.nls",
        library_file("eq-memetics.nls")
    ));
}

#[test]
fn a_reporter_goes_into_a_model_that_includes_behavior_nls() {
    // behavior.nls as the behavior library generates it beside a model, its shared helpers
    // (fermi-probability, shannon-entropy, conformist-weight, ...) included: their names are not
    // ours.
    let behavior = logos_capabilities::behavior::generate_nls(
        &logos_capabilities::behavior::BehaviorSettings::default(),
    );
    assert!(
        behavior.contains("to-report fermi-probability"),
        "{behavior}"
    );
    let dir = project(&format!(
        "__includes [ \"behavior.nls\" ]\n{REPORTER_MODEL}"
    ));
    std::fs::write(dir.path().join("behavior.nls"), &behavior).unwrap();
    let (layer, s) = editing(dir.path());
    for id in ["fermi-imitation", "logistic-growth"] {
        call(&layer, s, "equation.apply", reporter_params(id));
    }
    let code = code_of(dir.path());
    for f in ["behavior.nls", "eq-memetics.nls", "eq-ecology.nls"] {
        assert_eq!(code.matches(f).count(), 1, "{f}: {code}");
    }
    assert_eq!(
        std::fs::read_to_string(dir.path().join("behavior.nls")).unwrap(),
        behavior,
        "behavior.nls was changed"
    );
}

#[test]
fn a_name_defined_in_behavior_nls_or_the_model_stops_a_reporter() {
    // behavior.nls (beside the model, included) defines the library's reporter name.
    let dir = project(&format!(
        "__includes [ \"behavior.nls\" ]\n{REPORTER_MODEL}"
    ));
    std::fs::write(
        dir.path().join("behavior.nls"),
        "to-report logistic-growth-step [ a ]\n  report a\nend\n",
    )
    .unwrap();
    let (layer, s) = editing(dir.path());
    let before = read_model(dir.path());
    let err = try_call(
        &layer,
        s,
        "equation.apply",
        json!({ "equation": "logistic-growth" }),
    )
    .unwrap_err();
    assert!(err.contains("`logistic-growth-step`"), "{err}");
    assert!(err.contains("(in behavior.nls)"), "{err}");
    assert!(!dir.path().join("eq-ecology.nls").exists());
    assert_eq!(read_model(dir.path()), before);

    // The model's own code defines it.
    let dir = project(&format!(
        "{REPORTER_MODEL}\nto-report fermi-imitation-probability [ a b c ]\n  report 0\nend\n"
    ));
    let (layer, s) = editing(dir.path());
    let err = try_call(
        &layer,
        s,
        "equation.apply",
        json!({ "equation": "fermi-imitation" }),
    )
    .unwrap_err();
    assert!(err.contains("`fermi-imitation-probability`"), "{err}");
    assert!(!err.contains("(in "), "{err}");

    // A model global named like one of the file's locals: NetLogo would refuse the file.
    let dir = project(&REPORTER_MODEL.replace(
        "globals [ population ]",
        "globals [ population payoff-gap ]",
    ));
    let (layer, s) = editing(dir.path());
    let err = try_call(
        &layer,
        s,
        "equation.apply",
        json!({ "equation": "fermi-imitation" }),
    )
    .unwrap_err();
    assert!(err.contains("payoff-gap"), "{err}");
    assert!(!dir.path().join("eq-memetics.nls").exists());
}

/// Apply parameters for a library reporter with every argument that has no default given.
fn reporter_params(id: &str) -> Value {
    match id {
        "logistic-growth" => {
            json!({ "equation": id, "arguments": { "n-now": "population", "growth-r": "0.5", "capacity-k": "100" } })
        }
        "fermi-imitation" => {
            json!({ "equation": id, "arguments": { "own-payoff": "1", "peer-payoff": "2" } })
        }
        _ => panic!("no parameters for {id}"),
    }
}

fn status_of(state: &Value, id: &str) -> Value {
    state["equations"]
        .as_array()
        .unwrap()
        .iter()
        .find(|e| e["id"] == id)
        .unwrap()
        .clone()
}

#[test]
fn a_file_of_the_librarys_name_included_from_elsewhere_is_not_taken_for_the_library() {
    // The model includes its own eq-ecology.nls from another folder: not the library's file.
    let root = tempfile::tempdir().unwrap();
    let dir = root.path().join("model");
    std::fs::create_dir_all(root.path().join("mine")).unwrap();
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(
        root.path().join("mine/eq-ecology.nls"),
        "to-report something-else\n  report 1\nend\n",
    )
    .unwrap();
    std::fs::write(
        dir.join(MODEL),
        model_text(&format!(
            "__includes [ \"../mine/eq-ecology.nls\" ]\n{REPORTER_MODEL}"
        )),
    )
    .unwrap();
    let (layer, s) = editing(&dir);
    let state = call(&layer, s, "equation.read", json!({}));
    assert_eq!(status_of(&state, "logistic-growth")["applied"], false);
    let before = read_model(&dir);
    let err = try_call(
        &layer,
        s,
        "equation.apply",
        reporter_params("logistic-growth"),
    )
    .unwrap_err();
    assert!(
        err.contains("../mine/eq-ecology.nls") && err.contains("not the library's"),
        "{err}"
    );
    assert_eq!(read_model(&dir), before);
    assert!(!dir.join("eq-ecology.nls").exists());

    // The same include naming the library's own copy is the library: applied, nothing to do,
    // and nothing is written beside the model.
    std::fs::write(
        root.path().join("mine/eq-ecology.nls"),
        library_file("eq-ecology.nls"),
    )
    .unwrap();
    let state = call(&layer, s, "equation.read", json!({}));
    assert_eq!(status_of(&state, "logistic-growth")["applied"], true);
    let out = call(
        &layer,
        s,
        "equation.apply",
        reporter_params("logistic-growth"),
    );
    assert!(
        out["summary"]
            .as_str()
            .unwrap()
            .contains("already in the code"),
        "{out}"
    );
    assert_eq!(out["files"], json!([]));
    assert!(
        !dir.join("eq-ecology.nls").exists(),
        "a file was written with no edit"
    );
    assert_eq!(read_model(&dir), before);

    // An include naming no file is refused, and nothing is written.
    std::fs::remove_file(root.path().join("mine/eq-ecology.nls")).unwrap();
    let err = try_call(
        &layer,
        s,
        "equation.apply",
        reporter_params("logistic-growth"),
    )
    .unwrap_err();
    assert!(err.contains("there is no such file"), "{err}");
    assert!(!dir.join("eq-ecology.nls").exists());
}

#[test]
fn a_reporter_needs_every_argument_without_a_starting_value() {
    let dir = project(REPORTER_MODEL);
    let (layer, s) = editing(dir.path());
    let before = read_model(dir.path());
    for name in ["equation.preview", "equation.apply"] {
        let err = try_call(
            &layer,
            s,
            name,
            json!({ "equation": "logistic-growth", "arguments": { "n-now": "population", "capacity-k": " " } }),
        )
        .unwrap_err();
        assert!(
            err.contains("growth-r") && err.contains("capacity-k") && !err.contains("n-now"),
            "{err}"
        );
        assert!(err.contains("no starting value"), "{err}");
    }
    assert_eq!(read_model(dir.path()), before);
    assert!(!dir.path().join("eq-ecology.nls").exists());
    // Names in any case; an argument with a default may be left out, and the call shows it.
    let p = call(
        &layer,
        s,
        "equation.preview",
        json!({ "equation": "fermi-imitation", "arguments": { "OWN-PAYOFF": "[1 2 3]", "peer-payoff": "(count turtles)" } }),
    );
    assert_eq!(
        p["callTemplate"],
        "fermi-imitation-probability [1 2 3] (count turtles) 1"
    );
}

#[test]
fn reporter_params_that_do_not_apply_are_refused() {
    let dir = project(REPORTER_MODEL);
    let (layer, s) = editing(dir.path());
    let refused = |params: Value, want: &str| {
        let err = try_call(&layer, s, "equation.apply", params).unwrap_err();
        assert!(err.contains(want), "{err}");
    };
    refused(
        json!({ "equation": "logistic-growth", "callInSetup": true }),
        "cannot be called on its own from setup",
    );
    refused(
        json!({ "equation": "logistic-growth", "result": "n2" }),
        "is a reporter",
    );
    refused(
        json!({ "equation": "logistic-growth", "inputs": { "elevation": "x" } }),
        "is a reporter",
    );
    refused(
        json!({ "equation": "logistic-growth", "arguments": { "beta": "1" } }),
        "has no argument `beta`",
    );
    // A different eq-ecology.nls beside the model.
    std::fs::write(dir.path().join("eq-ecology.nls"), "; someone else's\n").unwrap();
    refused(
        json!({ "equation": "logistic-growth" }),
        "A different file named eq-ecology.nls",
    );
    assert!(!dir.path().join("eq-memetics.nls").exists());
}

//! The names the agent behavior library adds: they say what they are rather than
//! `logos-`, a breed declares only the variables of the paradigms it uses, a name the model
//! already has is given the breed's name or refused with a message, and a model that still
//! has the `logos-` names is renamed completely, with its experiments,
//! `<model>.experiments.toml` and notebooks.
//!
//! The NetLogo 7.0.4 tests are ignored by default; they need NetLogo 7.0.4 and the bridge jar
//! (`LOGOS_BRIDGE_JAR`, or `bridge/build/libs/logos-bridge-0.0.0.jar` in the repository):
//!
//! ```text
//! cargo test -p logos-capabilities --test library_names -- --ignored --test-threads=1
//! ```

use std::path::{Path, PathBuf};

use logos_capabilities::behavior::*;
use logos_capabilities::names;
use logos_capabilities::{Actor, Channel, Layer, Mode, Permissions};
use logos_experiment::native::{find_primitive_table, run_native};
use logos_experiment::runner::{ExperimentSource, RunHooks, RunOptions};
use logos_nlogox::Nlogox;
use serde_json::json;

mod common;
use common::*;

struct Quiet;
impl RunHooks for Quiet {}

/// A model with homesteads, written the way the Dust Bowl models use the library: its own
/// code reads the choice and calls the three procedures, and it has a Logos directive and a
/// mention of `logos.toml`, which mean Logos itself and stay.
fn model(code: &str) -> String {
    format!(
        r#"<?xml version="1.0" encoding="utf-8"?>
<model version="NetLogo 7.0.4" snapToGrid="true">
  <code><![CDATA[{code}]]></code>
  <widgets>
    <view x="0" wrappingAllowedX="true" y="0" frameRate="30.0" minPycor="-8" height="174" showTickCounter="true" patchSize="10.0" fontSize="10" wrappingAllowedY="true" width="174" tickCounterLabel="ticks" maxPycor="8" updateMode="1" maxPxcor="8" minPxcor="-8"></view>
  </widgets>
  <info></info>
  <experiments>
    <experiment name="e" repetitions="1" sequentialRunOrder="true" runMetricsEveryStep="false" timeLimit="3">
      <setup>setup</setup>
      <go>go</go>
      <metrics><metric>count homesteads</metric></metrics>
    </experiment>
  </experiments>
</model>"#
    )
}

const HOMESTEADS: &str =
    "; Decisions come from the agent behavior library (logos-behavior.nls, made from
; logos-behavior.toml); the data are listed in logos.toml.
; @logos:overlay dust vector wind-x wind-y
breed [ homesteads homestead ]
homesteads-own [
  debt
  last-choice
]
to setup
  clear-all
  create-homesteads 12 [ setxy random-xcor random-ycor set debt random-float 1 ]
  logos-init-homesteads-behavior
  reset-ticks
end
to go
  ask homesteads [
    logos-decide-homesteads
    set last-choice logos-action
    logos-observe-homesteads-outcome 1 - debt
  ]
  tick
end
to-report expand-utility
  report 1 - debt
end
";

fn homesteads(paradigm: ParadigmKind) -> BehaviorSettings {
    let mut s = BehaviorSettings::starter("homesteads", paradigm, TopologyKind::MeanField);
    let cfg = s.breeds.get_mut("homesteads").unwrap();
    cfg.options = vec![
        ActionOption::new("expand", "expand-utility"),
        ActionOption::new("hold", "0.5"),
    ];
    cfg.payoff_reporter = "1 - debt".into();
    s
}

fn language() -> std::sync::Arc<logos_syntax::Language> {
    find_primitive_table(Path::new(env!("CARGO_MANIFEST_DIR")))
        .language()
        .expect("the primitive table")
}

/// Runs the experiment `name` of the model at `path` on the native engine and returns the
/// first run's errors.
fn run(path: &Path, name: &str) -> Vec<String> {
    let source = ExperimentSource {
        model: path.to_path_buf(),
        name: name.into(),
        file: None,
    };
    let outcome = run_native(&language(), &source, &RunOptions::default(), &Quiet)
        .unwrap_or_else(|e| panic!("{name}: {e}"));
    outcome
        .runs
        .iter()
        .flat_map(|r| r.result.errors.iter().map(|e| format!("{e:?}")))
        .collect()
}

#[test]
fn a_mixed_population_declares_the_variables_of_its_mix_only() {
    let mut s = homesteads(ParadigmKind::Satisficing);
    let cfg = s.breeds.get_mut("homesteads").unwrap();
    cfg.heterogeneous_shares.insert("satisficing".into(), 0.6);
    cfg.heterogeneous_shares
        .insert("cultural-imitation".into(), 0.4);
    assert_eq!(
        s.breed_own_names("homesteads"),
        [
            "action",
            "satisficing-aspiration",
            "satisficed?",
            "last-payoff",
            "imitated?",
            "my-paradigm"
        ]
    );
    // A tournament's chooser switches every agent at once: no agent keeps its own paradigm.
    let mut t = homesteads(ParadigmKind::Satisficing);
    t.breeds.get_mut("homesteads").unwrap().enabled_paradigms =
        vec![ParadigmKind::Satisficing, ParadigmKind::QLearning];
    let own = t.breed_own_names("homesteads");
    assert!(!own.contains(&"my-paradigm".to_string()), "{own:?}");
    assert!(own.contains(&"q-values".to_string()), "{own:?}");
    assert!(
        !generate_nls(&t).contains("my-paradigm"),
        "{}",
        generate_nls(&t)
    );

    // Leaving Q-learning out takes its variables and sliders out of the model.
    let mut n = Nlogox::parse(model(HOMESTEADS.replace("logos-", "").as_str())).unwrap();
    apply_to_nlogox(&mut n, &t, true).unwrap();
    let one = homesteads(ParadigmKind::Satisficing);
    apply_to_nlogox_from(&mut n, Some(&t), &one, true).unwrap();
    let code = n.code().unwrap();
    let structure = logos_syntax::structure_of([code.as_str()]);
    let owns = &structure.breeds[0].owns;
    for gone in ["Q-VALUES", "Q-ACTION-INDEX", "HOMESTEADS-PARADIGM"] {
        assert!(!owns.iter().any(|o| o == gone), "{owns:?}");
    }
    for kept in ["DEBT", "ACTION", "SATISFICING-ASPIRATION"] {
        assert!(owns.iter().any(|o| o == kept), "{kept}: {owns:?}");
    }
    let widgets: Vec<String> = n
        .typed_widgets()
        .iter()
        .filter_map(|w| w.data.variable().map(str::to_owned))
        .collect();
    assert!(!widgets.iter().any(|w| w == "q-epsilon"), "{widgets:?}");
    assert!(
        !widgets.iter().any(|w| w == "homesteads-paradigm"),
        "{widgets:?}"
    );
    assert!(
        widgets.iter().any(|w| w == "satisficing-init-aspiration"),
        "{widgets:?}"
    );
}

fn editing(dir: &Path, file: &str) -> (Layer, u64) {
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
    call(&layer, s, "project.open", json!({ "path": file }));
    (layer, s)
}

#[test]
fn a_name_the_model_already_uses_gets_the_breed_name_or_a_clear_message() {
    // The model has its own `action` and `replicate`.
    let dir = tempfile::tempdir().unwrap();
    let code = HOMESTEADS
        .replace("logos-", "")
        .replace("  last-choice\n", "  last-choice\n  action\n")
        .replace(
            "set last-choice action",
            "set last-choice homesteads-action",
        )
        .replace(
            "breed [ homesteads homestead ]",
            "globals [ replicate ]\nbreed [ homesteads homestead ]",
        );
    let path = dir.path().join("Clash.nlogox");
    std::fs::write(&path, model(&code)).unwrap();
    let (layer, s) = editing(dir.path(), "Clash.nlogox");
    let apply = json!({
        "breed": "homesteads",
        "config": {
            "paradigm": "random-utility",
            "topology": "mean-field",
            "options": [ { "name": "expand", "utility": "expand-utility" }, { "name": "hold", "utility": "0.5" } ],
            "payoff_reporter": "1 - debt"
        }
    });
    call(&layer, s, "behavior.apply", apply.clone());
    let nls = std::fs::read_to_string(dir.path().join(NLS_FILE)).unwrap();
    assert!(nls.contains("set homesteads-action "), "{nls}");
    assert!(nls.contains("globals [ homesteads-replicate ]"), "{nls}");
    let toml = std::fs::read_to_string(dir.path().join(SETTINGS_FILE)).unwrap();
    assert!(toml.contains("action = \"homesteads-action\""), "{toml}");
    // The model's own `action` stays its own, and the model runs.
    let text = std::fs::read_to_string(&path).unwrap();
    let code = Nlogox::parse(&text).unwrap().code().unwrap();
    assert!(code.contains("  action\n"), "{code}");
    assert_eq!(run(&path, "e"), Vec::<String>::new());
    // Applied again, the names stay as they were given.
    call(&layer, s, "behavior.apply", apply.clone());
    assert_eq!(
        std::fs::read_to_string(dir.path().join(NLS_FILE)).unwrap(),
        nls
    );

    // With `homesteads-action` taken as well, applying says which name to rename.
    let dir = tempfile::tempdir().unwrap();
    let code = HOMESTEADS.replace("logos-", "").replace(
        "  last-choice\n",
        "  last-choice\n  action\n  homesteads-action\n",
    );
    std::fs::write(dir.path().join("Clash.nlogox"), model(&code)).unwrap();
    let (layer, s) = editing(dir.path(), "Clash.nlogox");
    let err = layer
        .call(s, "behavior.apply", apply)
        .expect_err("both names are taken");
    assert!(
        format!("{err:?}").contains("already uses the name `action`"),
        "{err:?}"
    );
    assert!(!dir.path().join(NLS_FILE).exists());
}

/// A model made before the rename in a folder with another model that includes the same old files,
/// a tournament, `<model>.experiments.toml`, a notebook of its results and one of the other
/// model's.
fn legacy_folder() -> (tempfile::TempDir, PathBuf) {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("Homesteads.nlogox");
    logos_project::Project::new(dir.path(), "Homesteads.nlogox")
        .unwrap()
        .save()
        .unwrap();
    let mut settings = homesteads(ParadigmKind::Satisficing);
    settings.legacy = true;
    let mut n = Nlogox::parse(model(HOMESTEADS)).unwrap();
    apply_to_nlogox(&mut n, &settings, true).unwrap();
    write_files(dir.path(), &settings, true).unwrap();
    let params = BehaviorTournamentParams {
        breed: "homesteads".into(),
        paradigms: vec![ParadigmKind::Satisficing, ParadigmKind::QLearning],
        experiment_name: Some("Homesteads paradigm tournament".into()),
        repetitions: 2,
        time_limit: 3,
        ..BehaviorTournamentParams::default()
    };
    configure_tournament(&path, &mut n, &params).unwrap();
    std::fs::write(&path, n.text()).unwrap();
    std::fs::write(dir.path().join("Other.nlogox"), n.text()).unwrap();
    for (folder, model_file) in [
        ("results/run1", "Homesteads.nlogox"),
        ("results/run2", "Other.nlogox"),
    ] {
        let d = dir.path().join(folder);
        std::fs::create_dir_all(&d).unwrap();
        let meta = json!({ "experiment": "Homesteads paradigm tournament", "model": dir.path().join(model_file) });
        std::fs::write(d.join("experiment.json"), meta.to_string()).unwrap();
    }
    for (name, folder) in [
        ("Tournament.ipynb", "results/run1"),
        ("Other.ipynb", "results/run2"),
    ] {
        let load = format!(
            "import csv, json\nfrom pathlib import Path\n\nresults_dir = Path(\"{folder}\")\nrows = []\ntry:\n    import pandas as pd\n    df = pd.DataFrame(rows)\nexcept ImportError:\n    df = None\n"
        );
        let nb = json!({
            "cells": [
                { "cell_type": "code", "execution_count": null, "id": "logos-1", "metadata": {}, "outputs": [], "source": load.split_inclusive('\n').collect::<Vec<_>>() },
                { "cell_type": "code", "execution_count": 1, "id": "logos-2", "metadata": {},
                  "outputs": [ { "name": "stdout", "output_type": "stream", "text": ["logos-homesteads-paradigm\n"] } ],
                  "source": ["col, param = \"count homesteads\", \"logos-homesteads-paradigm\"\n", "final = df.groupby(param)[\"logos-homesteads-share-expand\"].mean()"] }
            ],
            "metadata": {}, "nbformat": 4, "nbformat_minor": 5
        });
        std::fs::write(
            dir.path().join(name),
            serde_json::to_string_pretty(&nb).unwrap(),
        )
        .unwrap();
    }
    (dir, path)
}

#[test]
fn a_model_made_before_is_renamed_completely_and_the_rename_undone() {
    let (dir, path) = legacy_folder();
    let d = dir.path();
    let before = |f: &str| std::fs::read_to_string(d.join(f)).unwrap();
    let (old_nls, old_toml, other_nb, project) = (
        before(LEGACY_NLS_FILE),
        before(LEGACY_SETTINGS_FILE),
        before("Other.ipynb"),
        before("logos.toml"),
    );
    let text = std::fs::read_to_string(&path).unwrap();
    assert!(
        text.contains("logos-homesteads-paradigm"),
        "the old names to rename"
    );
    assert_eq!(
        run(&path, "Homesteads paradigm tournament"),
        Vec::<String>::new()
    );

    let plan = plan_rename(&path, &text).unwrap();
    assert!(plan.left.is_empty(), "{:?}", plan.left);
    assert_eq!(plan.names["logos-action"], "action");
    assert_eq!(plan.names["logos-epsilon"], "q-epsilon");
    assert_eq!(
        plan.names["logos-homesteads-paradigm"],
        "homesteads-paradigm"
    );
    assert_eq!(plan.names["logos-replicate"], "replicate");
    assert_eq!(plan.skipped.len(), 1, "{:?}", plan.skipped);
    assert!(
        plan.skipped[0].starts_with("Other.ipynb"),
        "{:?}",
        plan.skipped
    );
    write_rename(d, &plan).unwrap();
    std::fs::write(&path, &plan.model_after).unwrap();

    // No `logos-` is left in the model: not in the code, the widgets or the experiments. The
    // directive and the mention of logos.toml, which mean Logos, are still there.
    let after = std::fs::read_to_string(&path).unwrap();
    assert_eq!(names::legacy_names(&after), Vec::<String>::new(), "{after}");
    assert!(after.contains("@logos:overlay") && after.contains("logos.toml"));
    let n = Nlogox::parse(&after).unwrap();
    let code = n.code().unwrap();
    assert!(code.contains("__includes [ \"behavior.nls\" ]"), "{code}");
    assert!(code.contains("set last-choice action"), "{code}");
    assert!(code.contains("decide-homesteads\n"), "{code}");
    let widgets: Vec<String> = n
        .typed_widgets()
        .iter()
        .filter_map(|w| w.data.variable().map(str::to_owned))
        .collect();
    assert!(widgets.iter().any(|w| w == "q-epsilon"), "{widgets:?}");
    assert!(
        after.contains("display=\"q-epsilon\""),
        "the slider's label too"
    );
    assert!(after.contains("random-seed (1000 + replicate)"), "{after}");
    assert!(
        after.contains("<metric>homesteads-share-expand</metric>"),
        "{after}"
    );
    assert!(
        after.contains("variable=\"homesteads-paradigm\""),
        "{after}"
    );
    // A tournament without a mix keeps no paradigm per agent.
    assert!(!code.contains("my-paradigm"), "{code}");

    // The files beside it.
    let nls = before(NLS_FILE);
    assert!(!nls.to_ascii_lowercase().contains("logos-"), "{nls}");
    assert!(before(SETTINGS_FILE).contains("[breeds.homesteads]"));
    let exps = before("Homesteads.experiments.toml");
    assert!(!exps.contains("logos-"), "{exps}");
    assert!(exps.contains("\"homesteads-paradigm\""), "{exps}");
    let nb: serde_json::Value = serde_json::from_str(&before("Tournament.ipynb")).unwrap();
    let source = |i: usize| -> String {
        nb["cells"][i]["source"]
            .as_array()
            .unwrap()
            .iter()
            .filter_map(|l| l.as_str())
            .collect()
    };
    assert!(source(0).contains("_renamed = "), "{}", source(0));
    assert!(
        source(1).contains("\"homesteads-paradigm\""),
        "{}",
        source(1)
    );
    assert!(!source(1).contains("logos-"), "{}", source(1));
    // Its outputs are unchanged.
    assert_eq!(
        nb["cells"][1]["outputs"][0]["text"][0],
        "logos-homesteads-paradigm\n"
    );
    let map: serde_json::Value = serde_json::from_str(&before("Homesteads.renamed.json")).unwrap();
    assert_eq!(
        map["renamed"]["logos-homesteads-share-expand"],
        "homesteads-share-expand"
    );
    // The other model's files are as they were.
    assert_eq!(before(LEGACY_NLS_FILE), old_nls);
    assert_eq!(before(LEGACY_SETTINGS_FILE), old_toml);
    assert_eq!(before("Other.ipynb"), other_nb);
    // The project lists the new files beside the old ones.
    let listed = before("logos.toml");
    assert!(
        listed.contains("\"behavior.nls\"") && listed.contains("\"logos-behavior.nls\""),
        "{listed}"
    );

    // The renamed model runs its tournament on the native engine.
    assert_eq!(
        run(&path, "Homesteads paradigm tournament"),
        Vec::<String>::new()
    );
    // And has nothing more to rename.
    assert!(plan_rename(&path, &after).is_err());

    // Undone, the files are as they were and the new ones are gone.
    undo_rename(d, &plan).unwrap();
    std::fs::write(&path, &plan.model_before).unwrap();
    assert!(!d.join(NLS_FILE).exists() && !d.join("Homesteads.renamed.json").exists());
    assert_eq!(before("logos.toml"), project);
    assert!(before("Homesteads.experiments.toml").contains("logos-homesteads-paradigm"));
    assert!(before("Tournament.ipynb").contains("logos-homesteads-paradigm"));
    assert_eq!(
        run(&path, "Homesteads paradigm tournament"),
        Vec::<String>::new()
    );
}

// ============================================================================
// NetLogo 7.0.4
// ============================================================================

fn bridge() -> logos_bridge_client::Bridge {
    use logos_bridge_client::{BridgeConfig, find_netlogo_home};
    const NETLOGO_VERSION: &str = "7.0.4";
    let home = find_netlogo_home(NETLOGO_VERSION).expect("NetLogo 7.0.4; set LOGOS_NETLOGO_HOME");
    let jar = std::env::var_os("LOGOS_BRIDGE_JAR")
        .map(PathBuf::from)
        .unwrap_or_else(|| repo().join("bridge/build/libs/logos-bridge-0.0.0.jar"));
    logos_bridge_client::Bridge::spawn(&BridgeConfig::new(home, NETLOGO_VERSION, jar))
        .expect("bridge")
}

/// Opens the model in NetLogo 7.0.4, which compiles it, and runs setup and three steps.
fn netlogo_runs(b: &logos_bridge_client::Bridge, path: &Path) {
    let opened = b.open(path).unwrap();
    assert!(
        opened.compiled && opened.errors.is_empty(),
        "NetLogo 7.0.4 did not compile {}: {:?}",
        path.display(),
        opened.errors
    );
    b.command(opened.workspace, "setup repeat 3 [ go ]")
        .unwrap_or_else(|e| panic!("{}: {e:?}", path.display()));
}

/// The generated code with the new names compiles in NetLogo 7.0.4 and runs, for each
/// paradigm (with a second decision), each topology, a tournament and a mixed population.
#[test]
#[ignore = "needs NetLogo 7.0.4 and the bridge jar"]
fn netlogo_compiles_and_runs_the_new_names() {
    let b = bridge();
    let mut cases: Vec<BehaviorSettings> = Vec::new();
    for &p in ParadigmKind::all() {
        let mut s = homesteads(p);
        s.breeds
            .get_mut("homesteads")
            .unwrap()
            .decisions
            .push(Decision {
                name: "AAA contract".into(),
                options: vec![
                    ActionOption::new("sign", "1.0"),
                    ActionOption::new("decline", "0.5"),
                ],
                payoff_reporter: None,
            });
        cases.push(s);
    }
    for &t in TopologyKind::all() {
        let mut s = homesteads(ParadigmKind::CulturalImitation);
        s.breeds.get_mut("homesteads").unwrap().topology = t;
        cases.push(s);
    }
    let mut tournament = homesteads(ParadigmKind::Satisficing);
    tournament
        .breeds
        .get_mut("homesteads")
        .unwrap()
        .enabled_paradigms = ParadigmKind::all().to_vec();
    cases.push(tournament);
    let mut mixed = homesteads(ParadigmKind::Consumat);
    let cfg = mixed.breeds.get_mut("homesteads").unwrap();
    for p in ["consumat", "q-learning", "bounded-confidence"] {
        cfg.heterogeneous_shares.insert(p.into(), 0.3);
    }
    cfg.paradigm_switch_rate = Some(0.1);
    cases.push(mixed);
    for (i, settings) in cases.iter().enumerate() {
        let dir = tempfile::tempdir().unwrap();
        let mut n = Nlogox::parse(model(&HOMESTEADS.replace("logos-", ""))).unwrap();
        apply_to_nlogox(&mut n, settings, true).unwrap();
        write_files(dir.path(), settings, true).unwrap();
        assert!(!n.text().contains("logos-behavior"), "case {i}");
        let path = dir.path().join(format!("Case-{i}.nlogox"));
        std::fs::write(&path, n.text()).unwrap();
        netlogo_runs(&b, &path);
    }
}

/// A model made before the rename compiles in NetLogo 7.0.4 before and after its rename.
#[test]
#[ignore = "needs NetLogo 7.0.4 and the bridge jar"]
fn netlogo_compiles_a_model_before_and_after_its_rename() {
    let b = bridge();
    let (dir, path) = legacy_folder();
    netlogo_runs(&b, &path);
    let plan = plan_rename(&path, &std::fs::read_to_string(&path).unwrap()).unwrap();
    write_rename(dir.path(), &plan).unwrap();
    let renamed = dir.path().join("Renamed.nlogox");
    std::fs::write(&renamed, &plan.model_after).unwrap();
    netlogo_runs(&b, &renamed);
}

// ============================================================================
// The ecology library's names
// ============================================================================

/// A model made before the rename with both libraries, as the Dust Bowl erosion example is: its
/// homesteads decide by the behavior library and its patches erode by the ecology library, with
/// the ecology tournament's experiment and analyses, and an input that calls one of the ecology
/// library's helpers by its old name. `with_behavior` false: the ecology library alone.
fn legacy_ecology_folder(with_behavior: bool) -> (tempfile::TempDir, PathBuf) {
    use logos_capabilities::ecology as eco;
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("Erosion.nlogox");
    let code = HOMESTEADS
        .replace(
            "breed [ homesteads homestead ]",
            "patches-own [ topsoil ]\nbreed [ homesteads homestead ]",
        )
        .replace("to go\n", "to go\n  ask patches [ logos-wind-erosion ]\n");
    let code = if with_behavior {
        code
    } else {
        // The behavior library's calls, and the comment that names its files, go with it.
        code.lines()
            .filter(|l| !l.contains("logos-") || l.contains("logos-wind-erosion"))
            .map(|l| format!("{l}\n"))
            .collect()
    };
    let mut n = Nlogox::parse(model(&code)).unwrap();
    if with_behavior {
        let mut b = homesteads(ParadigmKind::QLearning);
        b.legacy = true;
        apply_to_nlogox(&mut n, &b, true).unwrap();
        write_files(dir.path(), &b, true).unwrap();
    }
    let mut e = eco::EcologySettings::starter("wind-erosion", eco::ProcessModel::Chepil1962);
    e.legacy = true;
    let cfg = e.processes.get_mut("wind-erosion").unwrap();
    cfg.models = vec![eco::ProcessModel::Chepil1962, eco::ProcessModel::Owen1964];
    cfg.inputs.insert(
        "pe-index".into(),
        "logos-erosion-thornthwaite-pe (n-values 12 [ 30 ]) (n-values 12 [ 15 ])".into(),
    );
    cfg.parameters.insert("logos-wind-bins".into(), 1.0);
    cfg.output = Some(eco::OutputMapping {
        variable: "topsoil".into(),
        scale: "1 / 390".into(),
        min: Some(0.0),
        max: None,
    });
    eco::apply_to_nlogox(&mut n, &e, true).unwrap();
    eco::write_files(dir.path(), &e).unwrap();
    std::fs::write(&path, n.text()).unwrap();
    let params = eco::EcologyTournamentParams {
        process: "wind-erosion".into(),
        models: vec![eco::ProcessModel::Chepil1962, eco::ProcessModel::Owen1964],
        experiment_name: Some("wind-erosion-model-tournament".into()),
        repetitions: 2,
        time_limit: 3,
        ..eco::EcologyTournamentParams::default()
    };
    eco::configure_tournament(&path, &mut n, &params).unwrap();
    std::fs::write(&path, n.text()).unwrap();
    (dir, path)
}

#[test]
fn a_model_with_both_libraries_made_before_is_renamed_completely() {
    use logos_capabilities::ecology as eco;
    for with_behavior in [true, false] {
        let (dir, path) = legacy_ecology_folder(with_behavior);
        let d = dir.path();
        let read = |f: &str| std::fs::read_to_string(d.join(f)).unwrap();
        let text = read("Erosion.nlogox");
        assert!(
            text.contains("logos-wind-erosion-model"),
            "the old names to rename"
        );
        let (old_nls, exps_before) = (read(eco::LEGACY_NLS_FILE), read("Erosion.experiments.toml"));
        assert_eq!(
            run(&path, "wind-erosion-model-tournament"),
            Vec::<String>::new()
        );

        let plan = plan_rename(&path, &text).unwrap();
        assert!(plan.left.is_empty(), "{:?}", plan.left);
        assert_eq!(plan.names["logos-wind-erosion"], "wind-erosion-step");
        assert_eq!(plan.names["logos-wind-erosion-model"], "wind-erosion-model");
        assert_eq!(plan.names["logos-ecology-replicate"], "ecology-replicate");
        assert_eq!(
            plan.names["logos-erosion-thornthwaite-pe"],
            "erosion-thornthwaite-pe"
        );
        assert_eq!(plan.names["logos-ecology.nls"], "ecology.nls");
        assert_eq!(plan.names.contains_key("logos-action"), with_behavior);
        write_rename(d, &plan).unwrap();
        std::fs::write(&path, &plan.model_after).unwrap();

        let after = read("Erosion.nlogox");
        assert_eq!(names::legacy_names(&after), Vec::<String>::new(), "{after}");
        let code = Nlogox::parse(&after).unwrap().code().unwrap();
        assert!(code.contains("ask patches [ wind-erosion-step ]"), "{code}");
        assert!(code.contains("\"ecology.nls\""), "{code}");
        assert_eq!(code.contains("\"behavior.nls\""), with_behavior, "{code}");
        assert!(
            after.contains("random-seed (1000 + ecology-replicate)"),
            "{after}"
        );
        assert!(after.contains("variable=\"wind-bins\""), "{after}");
        // The settings: the input's helper and the parameter by their new names.
        let settings = read(eco::SETTINGS_FILE);
        assert!(
            settings.contains("pe-index = \"erosion-thornthwaite-pe (n-values"),
            "{settings}"
        );
        assert!(settings.contains("wind-bins = 1"), "{settings}");
        assert!(!settings.contains("logos-"), "{settings}");
        let nls = read(eco::NLS_FILE);
        assert!(!nls.to_ascii_lowercase().contains("logos-"), "{nls}");
        assert!(nls.contains("to wind-erosion-step"), "{nls}");
        let exps = read("Erosion.experiments.toml");
        assert!(
            !exps.contains("logos-") && exps.contains("\"wind-erosion-model\""),
            "{exps}"
        );
        let map: serde_json::Value = serde_json::from_str(&read("Erosion.renamed.json")).unwrap();
        assert_eq!(
            map["renamed"]["logos-wind-erosion-cumulative-loss"],
            "wind-erosion-cumulative-loss"
        );
        // The old file stays for other models.
        assert_eq!(read(eco::LEGACY_NLS_FILE), old_nls);
        assert_eq!(
            run(&path, "wind-erosion-model-tournament"),
            Vec::<String>::new()
        );
        assert!(
            plan_rename(&path, &after).is_err(),
            "nothing more to rename"
        );

        undo_rename(d, &plan).unwrap();
        std::fs::write(&path, &plan.model_before).unwrap();
        assert!(!d.join(eco::NLS_FILE).exists() && !d.join(eco::SETTINGS_FILE).exists());
        assert_eq!(read("Erosion.experiments.toml"), exps_before);
    }
}

/// The renamed ecology model compiles and runs in NetLogo 7.0.4, before and after.
#[test]
#[ignore = "needs NetLogo 7.0.4 and the bridge jar"]
fn netlogo_compiles_an_ecology_model_before_and_after_its_rename() {
    let b = bridge();
    let (dir, path) = legacy_ecology_folder(true);
    netlogo_runs(&b, &path);
    let plan = plan_rename(&path, &std::fs::read_to_string(&path).unwrap()).unwrap();
    write_rename(dir.path(), &plan).unwrap();
    let renamed = dir.path().join("Renamed.nlogox");
    std::fs::write(&renamed, &plan.model_after).unwrap();
    netlogo_runs(&b, &renamed);
}

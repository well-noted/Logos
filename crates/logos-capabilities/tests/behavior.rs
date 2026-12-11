//! Integration tests (`behavior.*` capabilities).

use std::path::Path;

use logos_capabilities::{Actor, Channel, Layer, Mode, Permissions};
use logos_nlogox::Nlogox;
use serde_json::json;

mod common;
use common::*;

const MODEL: &str = "AA4-Combined.nlogox";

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

#[test]
fn b1_list_read_and_apply_behavioral_paradigms() {
    let dir = aa4();
    let (layer, s) = editing(dir.path());

    let catalog = call(&layer, s, "behavior.list_paradigms", json!({}));
    assert_eq!(catalog["paradigms"].as_array().unwrap().len(), 8);
    assert_eq!(catalog["topologies"].as_array().unwrap().len(), 5);

    let before = call(&layer, s, "behavior.read", json!({}));
    assert_eq!(before["present"], false);
    assert_eq!(before["included"], false);

    let applied = call(
        &layer,
        s,
        "behavior.apply",
        json!({
            "breed": "households",
            "config": {
                "paradigm": "consumat",
                "topology": "small-world",
                "options": [
                    { "name": "stay", "utility": "1.0" },
                    { "name": "migrate", "utility": "0.5" }
                ],
                "payoff_reporter": "last-payoff"
            },
            "add_widgets": true
        }),
    );

    assert!(dir.path().join("behavior.toml").is_file());
    assert!(dir.path().join("behavior.nls").is_file());
    assert_eq!(applied["change"]["unchanged"], false);
    assert_eq!(applied["state"]["present"], true);
    assert_eq!(applied["state"]["included"], true);

    let nls_text = std::fs::read_to_string(dir.path().join("behavior.nls")).unwrap();
    let parsed_nls = logos_syntax::parse(&nls_text);
    assert!(parsed_nls.errors.is_empty(), "{:?}", parsed_nls.errors);
    // NetLogo 7.0.4 rejects a local that is named like a primitive (`dx`), and a `let` or
    // `ifelse` command inside an anonymous reporter.
    assert!(!nls_text.contains("let dx "));
    assert!(!nls_text.contains("opt ->\n"));
    assert!(nls_text.contains("to init-households-behavior"));
    assert!(nls_text.contains("to decide-households"));
    assert!(nls_text.contains("to observe-households-outcome [ payoff ]"));

    let model_text = std::fs::read_to_string(dir.path().join(MODEL)).unwrap();
    let model = Nlogox::parse(&model_text).unwrap();
    let code = model.code().unwrap();
    assert!(code.contains("\"behavior.nls\""));
    assert!(code.contains("consumat-mode"));

    let widgets = model.typed_widgets();
    for slider_name in [
        "consumat-satisfaction-min",
        "consumat-uncertainty-max",
        "small-world-k",
        "small-world-rewiring",
    ] {
        assert!(
            widgets
                .iter()
                .any(|w| w.data.variable() == Some(slider_name)),
            "missing slider {slider_name}"
        );
    }
}

#[test]
fn b2_multi_paradigm_tournament_and_heterogeneous_mix() {
    let dir = aa4();
    let (layer, s) = editing(dir.path());

    let tournament = call(
        &layer,
        s,
        "behavior.tournament",
        json!({
            "breed": "households",
            "paradigms": ["satisficing", "prospect-theory", "cultural-imitation"],
            "include_heterogeneous_mix": true,
            "heterogeneous_shares": {
                "satisficing": 0.5,
                "prospect-theory": 0.3,
                "cultural-imitation": 0.2
            },
            "experiment_name": "household-paradigm-tournament",
            "repetitions": 5,
            "time_limit": 50
        }),
    );

    assert_eq!(tournament["experiment"], "household-paradigm-tournament");
    assert_eq!(tournament["variable"], "households-paradigm");
    assert_eq!(
        tournament["sweptParadigms"],
        json!([
            "satisficing",
            "prospect-theory",
            "cultural-imitation",
            "heterogeneous-mix"
        ])
    );
    assert_eq!(
        tournament["analyses"][0]["kind"],
        "paradigm_tournament_comparison"
    );

    let model_text = std::fs::read_to_string(dir.path().join(MODEL)).unwrap();
    let model = Nlogox::parse(&model_text).unwrap();
    // NetLogo 7.0.4 rejects a `<timeLimit>` element; the limit is an attribute.
    assert!(!model_text.contains("<timeLimit"));
    assert!(model_text.contains(" timeLimit=\"50\""));
    assert!(
        model
            .experiment_index("household-paradigm-tournament")
            .is_some()
    );

    let widgets = model.typed_widgets();
    assert!(
        widgets
            .iter()
            .any(|w| w.data.variable() == Some("households-paradigm")),
        "expected chooser widget for households-paradigm"
    );
    // The mix's weights are Interface sliders from 0 to 1, defaulting to the shares, under a
    // note, and the generated code samples from them.
    for (p, w) in [
        ("satisficing", "0.5"),
        ("prospect-theory", "0.3"),
        ("cultural-imitation", "0.2"),
    ] {
        let var = format!("variable=\"households-weight-{p}\"");
        let element = model_text
            .split("<slider")
            .find(|e| e.contains(&var))
            .unwrap_or_else(|| panic!("no slider for {p}"));
        let element = &element[..element.find("</slider>").unwrap()];
        assert!(element.contains(&format!("default=\"{w}\"")), "{element}");
        assert!(
            element.contains("min=\"0\"") && element.contains("max=\"1\""),
            "{element}"
        );
    }
    assert!(model_text.contains("the heterogeneous mix's weights"));
    let nls = std::fs::read_to_string(dir.path().join("behavior.nls")).unwrap();
    assert!(
        nls.contains("let p-weights (list households-weight-cultural-imitation households-weight-prospect-theory households-weight-satisficing)"),
        "{nls}"
    );

    // Matched seeds: one run per paradigm and replicate, seeded from the replicate number.
    let exps = logos_experiment::behaviorspace::parse_experiments(&model_text).unwrap();
    let e = exps
        .iter()
        .find(|e| e.name == "household-paradigm-tournament")
        .unwrap();
    assert_eq!(e.repetitions, 1);
    assert_eq!(e.time_limit, 50);
    assert!(
        e.setup.starts_with("random-seed (1000 + replicate)"),
        "{}",
        e.setup
    );
    let reps = e.variables.iter().find(|v| v.name == "replicate").unwrap();
    assert_eq!(reps.values, ["1", "2", "3", "4", "5"]);
    assert_eq!(e.runs().len(), 4 * 5);

    // The analyses go where the experiment editor and notebooks read them.
    let companion = dir.path().join("AA4-Combined.experiments.toml");
    let doc: toml::Value = toml::from_str(&std::fs::read_to_string(companion).unwrap()).unwrap();
    let items = doc["experiments"]["household-paradigm-tournament"]["analysis"]["items"]
        .as_array()
        .unwrap();
    assert_eq!(
        items[0]["kind"].as_str(),
        Some("paradigm_tournament_comparison")
    );
    assert_eq!(
        items[0]["bindings"]["paradigm_param"].as_str(),
        Some("households-paradigm")
    );
    // Suggestions that need another swept parameter are left out of a tournament.
    let kinds: Vec<&str> = items.iter().filter_map(|i| i["kind"].as_str()).collect();
    assert!(kinds.contains(&"line_over_ticks"), "{kinds:?}");
    assert!(!kinds.contains(&"bifurcation_hysteresis"), "{kinds:?}");
    // A paradigm's own metrics are drawn from that paradigm's runs; the option shares, which
    // every paradigm reports, get one line per paradigm.
    let over_time = |m: &str| {
        items
            .iter()
            .find(|i| {
                i["kind"].as_str() == Some("line_over_ticks")
                    && i["metrics"]
                        .as_array()
                        .is_some_and(|a| a.iter().any(|x| x.as_str() == Some(m)))
            })
            .unwrap_or_else(|| panic!("no analysis of {m}"))
    };
    let aspiration = over_time("households-mean-aspiration");
    assert_eq!(
        aspiration["bindings"]["where_param"].as_str(),
        Some("households-paradigm")
    );
    assert_eq!(
        aspiration["bindings"]["where_value"].as_str(),
        Some("satisficing")
    );
    let shares = items
        .iter()
        .find(|i| i["kind"].as_str() == Some("shannon_entropy_divergence"))
        .unwrap();
    assert_eq!(
        shares["bindings"]["group_param"].as_str(),
        Some("households-paradigm")
    );
    assert!(shares["bindings"].get("where_param").is_none());
    // And how many replicates are enough.
    let cv = items
        .iter()
        .find(|i| i["kind"].as_str() == Some("replicates_needed_cv"))
        .unwrap();
    assert_eq!(
        cv["bindings"]["replicate_param"].as_str(),
        Some("replicate")
    );
}

/// The comparison plots the primary metric, so the experiment records it even when it is a
/// model reporter rather than a behavior reporter, and running the tournament again keeps the
/// metrics the experiment already had.
#[test]
fn tournament_records_its_primary_metric_and_keeps_added_metrics() {
    let dir = aa4();
    let (layer, s) = editing(dir.path());
    let params = json!({
        "breed": "households",
        "paradigms": ["satisficing", "cultural-imitation"],
        "experiment_name": "metrics-tournament",
        "primary_metric": "count turtles"
    });
    let metrics_of = |dir: &Path| {
        let text = std::fs::read_to_string(dir.join(MODEL)).unwrap();
        logos_experiment::behaviorspace::parse_experiments(&text)
            .unwrap()
            .into_iter()
            .find(|e| e.name == "metrics-tournament")
            .unwrap()
            .metrics
    };

    let first = call(&layer, s, "behavior.tournament", params.clone());
    let metrics = metrics_of(dir.path());
    assert_eq!(metrics[0], "count turtles", "{metrics:?}");
    assert_eq!(first["metrics"], json!(metrics));
    assert_eq!(
        first["analyses"][0]["bindings"]["target_metric"],
        "count turtles"
    );

    let mut added = metrics.clone();
    added.push("count patches".into());
    call(
        &layer,
        s,
        "experiment.set_metrics",
        json!({ "experiment": "metrics-tournament", "metrics": added }),
    );
    call(&layer, s, "behavior.tournament", params);
    assert_eq!(metrics_of(dir.path()), added);
}

/// Every name of the library's (`ours`) the generated `.nls` uses, outside strings and comments.
fn library_names(nls: &str, ours: &[String]) -> Vec<String> {
    let mut out = Vec::new();
    for line in nls.lines() {
        let mut code = String::new();
        let mut in_string = false;
        for c in line.chars() {
            if c == '"' {
                in_string = !in_string;
                code.push(' ');
            } else if c == ';' && !in_string {
                break;
            } else {
                code.push(if in_string { ' ' } else { c });
            }
        }
        for t in code.split(|c: char| c.is_whitespace() || "[]()".contains(c)) {
            if ours.iter().any(|o| o.eq_ignore_ascii_case(t)) && !out.iter().any(|o| o == t) {
                out.push(t.to_owned());
            }
        }
    }
    out
}

/// Without NetLogo: for each paradigm and topology on its own, and for a mixed population,
/// every name of the library's in the generated code is declared, as a procedure in the file, a
/// breed variable, a parameter slider, a paradigm chooser or a global of the file. NetLogo
/// refuses a file that uses a name no one declares ("Nothing named ... has been defined").
#[test]
fn b1_generated_code_declares_every_name_it_uses() {
    use logos_capabilities::behavior::*;
    let mut cases: Vec<BehaviorSettings> = Vec::new();
    for &p in ParadigmKind::all() {
        for &t in TopologyKind::all() {
            cases.push(BehaviorSettings::starter("households", p, t));
        }
    }
    let mut mixed = BehaviorSettings::starter(
        "households",
        ParadigmKind::Consumat,
        TopologyKind::SmallWorld,
    );
    let cfg = mixed.breeds.get_mut("households").unwrap();
    cfg.enabled_paradigms = vec![ParadigmKind::QLearning, ParadigmKind::BoundedConfidence];
    cfg.heterogeneous_shares.insert("consumat".into(), 0.5);
    cfg.heterogeneous_shares.insert("q-learning".into(), 0.5);
    cfg.paradigm_switch_rate = Some(0.1);
    // A second decision, for a mixed population and under each paradigm on its own.
    let contract = || Decision {
        name: "AAA contract".into(),
        options: vec![
            ActionOption::new("sign", "1.0"),
            ActionOption::new("decline", "0.5"),
        ],
        payoff_reporter: None,
    };
    cfg.decisions.push(contract());
    cases.push(mixed);
    for &p in ParadigmKind::all() {
        let mut two = BehaviorSettings::starter("households", p, TopologyKind::MooreRadius);
        two.breeds
            .get_mut("households")
            .unwrap()
            .decisions
            .push(contract());
        cases.push(two);
    }

    for settings in cases {
        let nls = generate_nls(&settings);
        let mut declared: Vec<String> = Vec::new();
        for line in nls.lines() {
            let mut words = line.split_whitespace();
            match words.next() {
                Some("to" | "to-report") => declared.extend(words.next().map(str::to_owned)),
                Some("globals") => declared.extend(
                    line.split(|c: char| c.is_whitespace() || "[]".contains(c))
                        .skip(1)
                        .filter(|w| !w.is_empty())
                        .map(str::to_owned),
                ),
                _ => {}
            }
        }
        declared.extend(settings.required_sliders().into_iter().map(|s| s.name));
        for (breed, cfg) in &settings.breeds {
            declared.extend(settings.breed_own_names(breed));
            if cfg.is_multi_paradigm() {
                declared.push(settings.chooser(breed));
            }
        }
        let ours: Vec<String> = settings
            .name_map()
            .pairs()
            .iter()
            .map(|(_, n)| n.clone())
            .collect();
        let missing: Vec<String> = library_names(&nls, &ours)
            .into_iter()
            .filter(|n| !declared.contains(n))
            .collect();
        let breed = &settings.breeds["households"];
        assert!(
            missing.is_empty(),
            "{} with {}: undeclared {missing:?}",
            breed.paradigm.as_str(),
            breed.topology.as_str()
        );
    }
}

/// A breed with two decisions, under each paradigm, runs on the native engine: the AAA
/// contract decided once at the start, the first decision every tick, each with its own memory
/// and shares.
#[test]
fn a_two_decision_breed_runs_under_each_paradigm() {
    use logos_capabilities::behavior::*;
    use logos_experiment::native::{find_primitive_table, run_native};
    use logos_experiment::runner::{ExperimentSource, RunHooks, RunOptions};
    struct Quiet;
    impl RunHooks for Quiet {}
    let language = find_primitive_table(Path::new(env!("CARGO_MANIFEST_DIR")))
        .language()
        .expect("the primitive table");
    let model = r#"<?xml version="1.0" encoding="utf-8"?>
<model version="NetLogo 7.0.4" snapToGrid="true">
  <code><![CDATA[breed [ households household ]
to setup
  clear-all
  create-households 12 [ setxy random-xcor random-ycor ]
  init-households-behavior
  ask households [ decide-households-aaa-contract observe-households-aaa-contract-outcome random-float 1 ]
  reset-ticks
end
to go
  ask households [ decide-households observe-households-outcome random-float 1 ]
  tick
end]]></code>
  <widgets>
    <view x="0" y="0" width="100" height="100" patchSize="5.0" minPxcor="-8" maxPxcor="8" minPycor="-8" maxPycor="8" wrappingAllowedX="true" wrappingAllowedY="true"></view>
  </widgets>
  <info></info>
  <experiments>
    <experiment name="e" repetitions="1" sequentialRunOrder="true" runMetricsEveryStep="false" timeLimit="3">
      <setup>setup</setup>
      <go>go</go>
      <metrics><metric>households-aaa-contract-share-sign + households-aaa-contract-share-decline</metric><metric>households-share-cooperate + households-share-defect</metric></metrics>
    </experiment>
  </experiments>
</model>"#;
    for &p in ParadigmKind::all() {
        let dir = tempfile::tempdir().unwrap();
        let mut settings = BehaviorSettings::starter("households", p, TopologyKind::MooreRadius);
        settings
            .breeds
            .get_mut("households")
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
        let mut n = Nlogox::parse(model).unwrap();
        apply_to_nlogox(&mut n, &settings, true).unwrap();
        write_files(dir.path(), &settings, true).unwrap();
        let path = dir.path().join("m.nlogox");
        std::fs::write(&path, n.text()).unwrap();
        let source = ExperimentSource {
            model: path,
            name: "e".into(),
            file: None,
        };
        let outcome = run_native(&language, &source, &RunOptions::default(), &Quiet)
            .unwrap_or_else(|e| panic!("{p:?}: {e}"));
        let run = &outcome.runs[0].result;
        assert!(run.errors.is_empty(), "{p:?}: {:?}", run.errors);
        let texts: Vec<&str> = run.measurements[0]
            .values
            .iter()
            .map(|c| c.text.as_str())
            .collect();
        // Every household chose one option of each decision.
        assert_eq!(texts, ["1", "1"], "{p:?}");
    }
}

/// Every topology's generated code compiles and runs on the native engine (the network topologies'
/// peers are `link-neighbors`).
#[test]
fn each_topology_runs_on_the_native_engine() {
    use logos_capabilities::behavior::*;
    use logos_experiment::native::{find_primitive_table, run_native};
    use logos_experiment::runner::{ExperimentSource, RunHooks, RunOptions};
    struct Quiet;
    impl RunHooks for Quiet {}
    let language = find_primitive_table(Path::new(env!("CARGO_MANIFEST_DIR")))
        .language()
        .expect("the primitive table");
    let model = r#"<?xml version="1.0" encoding="utf-8"?>
<model version="NetLogo 7.0.4" snapToGrid="true">
  <code><![CDATA[breed [ households household ]
to setup
  clear-all
  create-households 20 [ setxy random-xcor random-ycor ]
  init-households-behavior
  reset-ticks
end
to go
  ask households [ decide-households observe-households-outcome random-float 1 ]
  tick
end]]></code>
  <widgets>
    <view x="0" y="0" width="100" height="100" patchSize="5.0" minPxcor="-8" maxPxcor="8" minPycor="-8" maxPycor="8" wrappingAllowedX="true" wrappingAllowedY="true"></view>
  </widgets>
  <info></info>
  <experiments>
    <experiment name="e" repetitions="1" sequentialRunOrder="true" runMetricsEveryStep="false" timeLimit="3">
      <setup>setup</setup>
      <go>go</go>
      <metrics><metric>households-share-cooperate + households-share-defect</metric></metrics>
    </experiment>
  </experiments>
</model>"#;
    for &t in TopologyKind::all() {
        let dir = tempfile::tempdir().unwrap();
        let settings = BehaviorSettings::starter("households", ParadigmKind::BoundedConfidence, t);
        let mut n = Nlogox::parse(model).unwrap();
        apply_to_nlogox(&mut n, &settings, true).unwrap();
        write_files(dir.path(), &settings, true).unwrap();
        let path = dir.path().join("m.nlogox");
        std::fs::write(&path, n.text()).unwrap();
        let source = ExperimentSource {
            model: path,
            name: "e".into(),
            file: None,
        };
        let outcome = run_native(&language, &source, &RunOptions::default(), &Quiet)
            .unwrap_or_else(|e| panic!("{t:?}: {e}"));
        let run = &outcome.runs[0].result;
        assert!(run.errors.is_empty(), "{t:?}: {:?}", run.errors);
        assert_eq!(run.measurements[0].values[0].text, "1", "{t:?}");
    }
}

/// Ties are broken at random: with every option equally good (Q-values before any learning,
/// equal utilities), the first choice spreads over the options instead of all taking the
/// first, under each paradigm that takes the best option.
#[test]
fn ties_between_equally_good_options_are_broken_at_random() {
    use logos_capabilities::behavior::*;
    use logos_experiment::native::{find_primitive_table, run_native};
    use logos_experiment::runner::{ExperimentSource, RunHooks, RunOptions};
    struct Quiet;
    impl RunHooks for Quiet {}
    let language = find_primitive_table(Path::new(env!("CARGO_MANIFEST_DIR")))
        .language()
        .expect("the primitive table");
    // One decision at setup by 200 agents; Q-learning explores never, so only the tie decides.
    let model = r#"<?xml version="1.0" encoding="utf-8"?>
<model version="NetLogo 7.0.4" snapToGrid="true">
  <code><![CDATA[breed [ households household ]
to setup
  clear-all
  create-households 200 [ setxy random-xcor random-ycor ]
  init-households-behavior
  ask households [ set last-payoff -1 decide-households ]
  reset-ticks
end
to go
  tick
end]]></code>
  <widgets>
    <view x="0" y="0" width="100" height="100" patchSize="5.0" minPxcor="-8" maxPxcor="8" minPycor="-8" maxPycor="8" wrappingAllowedX="true" wrappingAllowedY="true"></view>
  </widgets>
  <info></info>
  <experiments>
    <experiment name="e" repetitions="1" sequentialRunOrder="true" runMetricsEveryStep="false" timeLimit="1">
      <setup>setup</setup>
      <go>go</go>
      <metrics><metric>households-share-expand</metric></metrics>
    </experiment>
  </experiments>
</model>"#;
    for p in [
        ParadigmKind::QLearning,
        ParadigmKind::Satisficing,
        ParadigmKind::ProspectTheory,
        ParadigmKind::PlannedBehavior,
    ] {
        let dir = tempfile::tempdir().unwrap();
        let mut settings = BehaviorSettings::starter("households", p, TopologyKind::MeanField);
        let cfg = settings.breeds.get_mut("households").unwrap();
        // Equal utilities, and equal norms for planned behavior (whose norms are otherwise the
        // peers' shares).
        let option = |name: &str| ActionOption {
            norm: Some("0.5".into()),
            ..ActionOption::new(name, "1.0")
        };
        cfg.options = vec![option("expand"), option("hold")];
        // Q-learning never explores; satisficing searches (its last payoff, -1, is below its
        // aspiration) and finds both options good enough.
        cfg.parameters.insert("q-epsilon".into(), 0.0);
        cfg.parameters
            .insert("satisficing-init-aspiration".into(), 0.5);
        let mut n = Nlogox::parse(model).unwrap();
        apply_to_nlogox(&mut n, &settings, true).unwrap();
        write_files(dir.path(), &settings, true).unwrap();
        let path = dir.path().join("m.nlogox");
        std::fs::write(&path, n.text()).unwrap();
        let source = ExperimentSource {
            model: path,
            name: "e".into(),
            file: None,
        };
        let outcome = run_native(&language, &source, &RunOptions::default(), &Quiet)
            .unwrap_or_else(|e| panic!("{p:?}: {e}"));
        let run = &outcome.runs[0].result;
        assert!(run.errors.is_empty(), "{p:?}: {:?}", run.errors);
        let share: f64 = run.measurements[0].values[0].text.parse().unwrap();
        assert!(
            (0.3..=0.7).contains(&share),
            "{p:?}: {share} of the agents took the first of two equal options"
        );
    }
}

/// Brackets inside comments and strings are not the end of a declaration: the variables go
/// inside `households-own [ ... ]` and the include inside `__includes [ ... ]`, not into the
/// comment `; [CROWDING] ...` (as in the Artificial Anasazi model).
#[test]
fn declarations_skip_brackets_in_comments_and_strings() {
    use logos_capabilities::behavior::*;
    let code = "__includes [ \"logos-llm.nls\" ] ; see [docs]\n\
                breed [ households household ]\n\
                households-own [\n  wealth\n  holds-plot?  ; [CROWDING] true only while it occupies a farm\n]\n\
                globals [ label ] ; [x]\n\
                to setup\n  show \"[not a bracket\"\nend\n";
    let settings = BehaviorSettings::starter(
        "households",
        ParadigmKind::BoundedConfidence,
        TopologyKind::MeanField,
    );
    let out = include_in_code(code, &settings);
    let s = logos_syntax::structure_of([out.as_str()]);
    let households = s
        .breeds
        .iter()
        .find(|b| b.name.eq_ignore_ascii_case("households"))
        .unwrap();
    for v in ["opinion", "action", "last-payoff", "wealth", "holds-plot?"] {
        assert!(
            households.owns.iter().any(|o| o.eq_ignore_ascii_case(v)),
            "{v} missing in:\n{out}"
        );
    }
    assert!(
        out.starts_with("__includes [ \"logos-llm.nls\" \"behavior.nls\" ] ; see [docs]\n"),
        "{out}"
    );
    assert!(
        out.contains("; [CROWDING] true only while it occupies a farm\n"),
        "{out}"
    );
    // Applying again changes nothing.
    assert_eq!(include_in_code(&out, &settings), out);
}

/// Names the generated code's locals, inputs and task arguments use, in `nls`.
fn local_names(nls: &str) -> Vec<String> {
    let structure = logos_syntax::structure_of([nls]);
    let ctx = logos_syntax::Context {
        language: &logos_syntax::builtin::language(),
        structure: &structure,
        interface_globals: &[],
    };
    let mut out: Vec<String> = logos_syntax::parse_with(nls, &ctx)
        .locals
        .into_iter()
        .map(|l| l.name.to_ascii_lowercase())
        .collect();
    out.sort();
    out.dedup();
    out
}

/// A model of households, with `extra` globals, that sets up and runs the behavior library's
/// code, and an experiment measuring `metric`.
fn households_model(extra: &[String], metric: &str) -> String {
    let globals = if extra.is_empty() {
        String::new()
    } else {
        format!("globals [ {} ]\n", extra.join(" "))
    };
    format!(
        r#"<?xml version="1.0" encoding="utf-8"?>
<model version="NetLogo 7.0.4" snapToGrid="true">
  <code><![CDATA[{globals}breed [ households household ]
to setup
  clear-all
  random-seed 7
  create-households 12 [ setxy random-xcor random-ycor ]
  init-households-behavior
  reset-ticks
end
to go
  ask households [ decide-households observe-households-outcome random-float 1 ]
  tick
end]]></code>
  <widgets>
    <view x="0" wrappingAllowedX="true" y="0" frameRate="30.0" minPycor="-8" height="100" showTickCounter="true" patchSize="5.0" fontSize="10" wrappingAllowedY="true" width="100" tickCounterLabel="ticks" maxPycor="8" updateMode="1" maxPxcor="8" minPxcor="-8"></view>
  </widgets>
  <info></info>
  <experiments>
    <experiment name="e" repetitions="1" sequentialRunOrder="true" runMetricsEveryStep="false" timeLimit="8">
      <setup>setup</setup>
      <go>go</go>
      <metrics><metric>{metric}</metric></metrics>
    </experiment>
  </experiments>
</model>"#
    )
}

/// `behavior.apply` doesn't write code NetLogo refuses: a model whose globals are named like
/// the generated code's locals (`beta`, `lambda`, `n` in the Irrigation model) gets those locals
/// renamed (`beta-arg`, then `-arg2`), compiles on the native engine, and behaves as the same
/// model without the clash does.
#[test]
fn locals_named_like_the_models_globals_are_renamed() {
    use logos_capabilities::behavior::*;
    use logos_experiment::native::{find_primitive_table, run_native};
    use logos_experiment::runner::{ExperimentSource, RunHooks, RunOptions};
    struct Quiet;
    impl RunHooks for Quiet {}
    let language = find_primitive_table(Path::new(env!("CARGO_MANIFEST_DIR")))
        .language()
        .expect("the primitive table");
    let mut renamed_somewhere = false;
    for &p in ParadigmKind::all() {
        let settings = BehaviorSettings::starter("households", p, TopologyKind::MooreRadius);
        let metric = format!("sum (list {})", settings.observer_reporters().join(" "));
        let clean = tempfile::tempdir().unwrap();
        let plain = generate_nls(&settings);
        let locals = local_names(&plain);
        // Every local the code has, plus the Irrigation model's three, as globals.
        let mut globals = locals.clone();
        for g in ["beta", "lambda", "n"] {
            if !globals.iter().any(|x| x == g) {
                globals.push(g.into());
            }
        }
        let mut outcomes = Vec::new();
        for (dir, extra) in [(&clean, vec![]), (&tempfile::tempdir().unwrap(), globals)] {
            let mut model = Nlogox::parse(households_model(&extra, &metric)).unwrap();
            apply_to_nlogox(&mut model, &settings, true).unwrap();
            let path = dir.path().join("m.nlogox");
            std::fs::write(&path, model.text()).unwrap();
            write_files(dir.path(), &settings, true).unwrap();
            let nls = std::fs::read_to_string(dir.path().join(settings.nls_file())).unwrap();
            if !extra.is_empty() {
                // The generated file now has none of the locals under the globals' names.
                for g in &extra {
                    assert!(
                        !local_names(&nls).contains(g),
                        "{p:?}: still a local called {g}"
                    );
                }
                renamed_somewhere |= !locals.is_empty() && nls != plain;
            }
            let source = ExperimentSource {
                model: path,
                name: "e".into(),
                file: None,
            };
            let outcome = run_native(&language, &source, &RunOptions::default(), &Quiet)
                .unwrap_or_else(|e| panic!("{p:?} (globals {extra:?}): {e}"));
            let run = &outcome.runs[0].result;
            assert!(run.errors.is_empty(), "{p:?}: {:?}", run.errors);
            outcomes.push(
                run.measurements[0]
                    .values
                    .iter()
                    .map(|c| c.text.clone())
                    .collect::<Vec<_>>(),
            );
        }
        assert_eq!(
            outcomes[0], outcomes[1],
            "{p:?}: the renamed code behaves differently"
        );
    }
    assert!(renamed_somewhere, "no paradigm had a local to rename");
}

#[test]
fn renames_are_deterministic_and_leave_free_names_alone() {
    use logos_capabilities::names::avoid_local_clashes;
    let nls = "to a [ beta ]\n  let lambda 1\n  foreach [1] [ n -> print n + beta + lambda ]\nend\nto b\n  let beta 2 let lambda-arg 3\n  print beta + lambda-arg\nend\n";
    let code = "globals [ beta lambda n ]\n";
    let (out, renames) = avoid_local_clashes(nls, code, &[], &[]);
    assert_eq!(
        out,
        "to a [ beta-arg ]\n  let lambda-arg2 1\n  foreach [1] [ n-arg -> print n-arg + beta-arg + lambda-arg2 ]\nend\nto b\n  let beta-arg 2 let lambda-arg 3\n  print beta-arg + lambda-arg\nend\n"
    );
    assert_eq!(renames.len(), 4);
    assert_eq!(avoid_local_clashes(nls, code, &[], &[]).0, out);
    // Names no one uses stay.
    assert_eq!(avoid_local_clashes(nls, "globals [ x ]\n", &[], &[]).0, nls);
    // An Interface variable counts.
    let (out, _) = avoid_local_clashes(
        "to a\n  let wid 1\n  print wid\nend\n",
        "",
        &[],
        &["wid".into()],
    );
    assert_eq!(out, "to a\n  let wid-arg 1\n  print wid-arg\nend\n");
}

/// The same models, opened in NetLogo 7.0.4: it compiles the renamed code.
#[test]
#[ignore = "needs NetLogo 7.0.4 and the bridge jar"]
fn netlogo_compiles_the_renamed_locals() {
    use logos_bridge_client::{Bridge, BridgeConfig, find_bridge_jar, find_netlogo_home};
    use logos_capabilities::behavior::*;
    let home = find_netlogo_home("7.0.4").expect("NetLogo 7.0.4");
    let jar = find_bridge_jar().expect("the bridge jar (LOGOS_BRIDGE_JAR)");
    let bridge = Bridge::spawn(&BridgeConfig::new(home, "7.0.4", jar)).expect("bridge");
    for &p in ParadigmKind::all() {
        let settings = BehaviorSettings::starter("households", p, TopologyKind::MooreRadius);
        let mut globals = local_names(&generate_nls(&settings));
        globals.extend(["beta", "lambda", "n"].map(String::from));
        globals.sort();
        globals.dedup();
        let dir = tempfile::tempdir().unwrap();
        let mut model = Nlogox::parse(households_model(&globals, "ticks")).unwrap();
        apply_to_nlogox(&mut model, &settings, true).unwrap();
        let path = dir.path().join("m.nlogox");
        std::fs::write(&path, model.text()).unwrap();
        write_files(dir.path(), &settings, true).unwrap();
        let opened = bridge.open(&path).unwrap();
        assert!(opened.compiled, "{p:?}: {:?}", opened.errors);
    }
}

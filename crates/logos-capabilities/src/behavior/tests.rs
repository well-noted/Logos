use super::*;
use logos_nlogox::Nlogox;

#[test]
fn toml_round_trip_preserves_all_8_paradigms_and_5_topologies() {
    let mut settings = BehaviorSettings::default();
    for (i, &paradigm) in ParadigmKind::all().iter().enumerate() {
        let topology = TopologyKind::all()[i % TopologyKind::all().len()];
        let breed = format!("breed_{i}");
        let mut b = BreedBehavior {
            paradigm,
            topology,
            options: vec![
                ActionOption::new("forage", "energy * 0.5"),
                ActionOption::new("rest", "1.0"),
            ],
            payoff_reporter: "energy-gain".into(),
            ..BreedBehavior::default()
        };
        b.parameters.insert("logos-rationality-beta".into(), 2.5);
        settings.breeds.insert(breed, b);
    }

    let toml_text = settings.to_toml();
    let parsed = BehaviorSettings::parse(&toml_text).expect("valid toml");
    assert_eq!(parsed, settings);
}

/// `behavior.apply` writes the procedures and reports, in
/// `wiring`, where a model calls them. It does not add the three calls: the decision and the
/// payoff belong to a place in the model's own `go` that only its author knows, so a model
/// that never calls them runs the same under every paradigm (all behavior metrics stay 0).
/// What it does is say so, and this keeps that report right.
#[test]
fn wiring_says_where_the_lifecycle_is_called_and_where_it_is_not() {
    let settings = BehaviorSettings::starter(
        "households",
        ParadigmKind::RandomUtility,
        TopologyKind::all()[0],
    );
    let unwired = "to setup
  clear-all
end
to go
  tick
end
";
    let w = wiring(unwired, &settings);
    assert!(w.has_setup && w.has_go);
    assert!(w.init_in.is_empty() && w.decide_in.is_empty() && w.observe_in.is_empty());
    let wired = "to setup
  clear-all
  init-households-behavior
end
                     to go
  ask households [ decide-households ]
                       observe-households-outcome 1
  tick
end
";
    let w = wiring(wired, &settings);
    assert_eq!(w.init_in, ["setup"]);
    assert_eq!(w.decide_in, ["go"]);
    assert_eq!(w.observe_in, ["go"]);
}

/// Why two replicates (seeds 1001 and 1002) can give the same
/// numbers. The tournament seeds a run with `random-seed (1000 + replicate)`
/// before `setup`, as intended, but AA4's own `setup` then calls `random-seed run-seed`
/// ("[BASELINE] reproducible runs") and `run-seed` is the same constant in every run, so the
/// model replaced the replicate's seed and every replicate of a paradigm ran the same draws.
/// The generator was right; a model that seeds itself in `setup` cannot vary by replicate
/// until it seeds from `replicate` or leaves the seed alone.
#[test]
fn a_model_that_seeds_itself_in_setup_replaces_the_replicate_seed() {
    assert_eq!(
        seeded_setup("setup", REPLICATE_VARIABLE),
        "random-seed (1000 + replicate)
setup"
    );
    let aa4 = include_str!("../../../../corpus/own/aa4-combined/AA4-Combined.nlogox");
    let seeds = aa4
        .lines()
        .filter(|l| l.trim_start().starts_with("random-seed run-seed"))
        .count();
    assert_eq!(seeds, 1, "AA4's setup seeds from its run-seed slider");
}

#[test]
fn generates_valid_netlogo_7_for_all_8_paradigms_and_5_topologies() {
    for &paradigm in ParadigmKind::all() {
        for &topology in TopologyKind::all() {
            let settings = BehaviorSettings::starter("households", paradigm, topology);
            let nls = generate_nls(&settings);

            let parsed = logos_syntax::parse(&nls);
            assert!(
                parsed.errors.is_empty(),
                "syntax errors for {:?} / {:?}: {:?}",
                paradigm,
                topology,
                parsed.errors
            );

            assert!(nls.contains("to init-households-behavior"), "{nls}");
            assert!(nls.contains("to decide-households"), "{nls}");
            assert!(
                nls.contains("to observe-households-outcome [ payoff ]"),
                "{nls}"
            );
            assert!(nls.contains("to-report households-peers"), "{nls}");
            // No name of the library's says Logos.
            assert!(!nls.to_ascii_lowercase().contains("logos-"), "{nls}");

            for rep in settings.observer_reporters() {
                assert!(
                    nls.contains(&format!("to-report {rep}")),
                    "missing reporter {rep} in:\n{nls}"
                );
            }

            let expected_peers = settings
                .name_map()
                .apply(&topology.peers_expr("households"));
            assert!(
                nls.contains(&expected_peers),
                "missing peer expr `{expected_peers}` for {topology:?}"
            );
        }
    }
}

fn contract() -> Decision {
    Decision {
        name: "AAA contract".into(),
        options: vec![
            ActionOption::new("sign", "1.0"),
            ActionOption::new("decline", "0.5"),
        ],
        payoff_reporter: Some("contract-payoff".into()),
    }
}

/// A file without decisions reads and generates the same code, and no `decisions` key is written
/// back.
#[test]
fn a_file_without_decisions_generates_the_same_code() {
    let text = "[breeds.households]
paradigm = \"q-learning\"
topology = \"moore-radius\"
payoff_reporter = \"wealth\"

[[breeds.households.options]]
name = \"expand\"
utility = \"1\"

[[breeds.households.options]]
name = \"hold\"
utility = \"0\"
";
    let old = BehaviorSettings::parse(text).unwrap();
    assert!(old.breeds["households"].decisions.is_empty());
    assert!(!old.to_toml().contains("decisions"));
    // With a decision added, the first decision's code is all still there unchanged, and
    // the only other change to it is the init calling the decision's.
    let mut two = old.clone();
    two.breeds
        .get_mut("households")
        .unwrap()
        .decisions
        .push(contract());
    let (a, b) = (generate_nls(&old), generate_nls(&two));
    let added = "    init-households-aaa-contract
";
    let cut = b.find("; --- Breed `households`, decision").unwrap();
    assert_eq!(b[..cut].replacen(added, "", 1).trim_end(), a.trim_end());
    // And the toml keys round-trip.
    let back = BehaviorSettings::parse(&two.to_toml()).unwrap();
    assert_eq!(back, two);
}

/// A two-decision breed under each paradigm: the second decision's own procedures,
/// variables and reporters, the paradigm shared, and valid NetLogo.
#[test]
fn a_second_decision_has_its_own_names_under_each_paradigm() {
    for &p in ParadigmKind::all() {
        let mut cfg = BreedBehavior {
            paradigm: p,
            ..BreedBehavior::default()
        };
        cfg.decisions.push(contract());
        let mut settings = BehaviorSettings::default();
        settings.breeds.insert("households".into(), cfg.clone());
        let nls = generate_nls(&settings);
        let parsed = logos_syntax::parse(&nls);
        assert!(parsed.errors.is_empty(), "{p:?}: {:?}", parsed.errors);
        for name in [
            "to init-households-aaa-contract",
            "to decide-households-aaa-contract",
            "to observe-households-aaa-contract-outcome [ payoff ]",
            "to-report households-aaa-contract-share-sign",
            "to-report households-aaa-contract-share-decline",
        ] {
            assert!(
                nls.contains(name),
                "{p:?}: no {name}
{nls}"
            );
        }
        let decide = nls
            .split("to decide-households-aaa-contract")
            .nth(1)
            .unwrap()
            .split(
                "
end
",
            )
            .next()
            .unwrap();
        assert!(decide.contains("aaa-contract-action"), "{p:?}: {decide}");
        assert!(!decide.contains("set action "), "{p:?}: {decide}");
        assert!(decide.contains("\"sign\" \"decline\""), "{p:?}: {decide}");
        // A shared helper that reads the agent's choice gets the decision's own copy.
        if p == ParadigmKind::Consumat {
            assert!(
                nls.contains("to-report consumat-decide-aaa-contract"),
                "{nls}"
            );
        }
        // Each paradigm's memory is kept per decision.
        let own = cfg.breed_own_names();
        for v in p.breed_own_vars() {
            assert!(own.contains(&decision_var("aaa-contract", v)), "{p:?}: {v}");
        }
        // Its reporters are among the metrics a tournament records.
        assert!(
            settings
                .observer_reporters()
                .contains(&"households-aaa-contract-share-sign".to_string())
        );
    }
}

#[test]
fn names_are_renamed_whole() {
    let names = decision_names("homesteads", "aaa", &[]);
    let out = rename_names(
        "set logos-action-idx 1 set logos-action [logos-action] of x logos-actions",
        &names,
    );
    assert_eq!(
        out,
        "set logos-aaa-action-idx 1 set logos-aaa-action [logos-aaa-action] of x logos-actions"
    );
}

#[test]
fn multi_paradigm_and_heterogeneous_mix_dispatcher_generates_valid_netlogo() {
    let mut cfg = BreedBehavior {
        paradigm: ParadigmKind::Satisficing,
        topology: TopologyKind::SmallWorld,
        enabled_paradigms: vec![
            ParadigmKind::Satisficing,
            ParadigmKind::ProspectTheory,
            ParadigmKind::CulturalImitation,
        ],
        paradigm_switch_rate: Some(0.15),
        ..BreedBehavior::default()
    };
    cfg.heterogeneous_shares.insert("satisficing".into(), 0.5);
    cfg.heterogeneous_shares
        .insert("prospect-theory".into(), 0.3);
    cfg.heterogeneous_shares
        .insert("cultural-imitation".into(), 0.2);

    let mut settings = BehaviorSettings::default();
    settings.breeds.insert("households".into(), cfg);
    let nls = generate_nls(&settings);
    // The mix's weights are sliders, defaulting to the shares, normalized when sampled.
    assert!(
        nls.contains("let p-weights (list households-weight-cultural-imitation households-weight-prospect-theory households-weight-satisficing)"),
        "{nls}"
    );
    let sliders = settings.required_sliders();
    let weight = |n: &str| {
        sliders
            .iter()
            .find(|s| s.name == n)
            .map(|s| (s.min, s.max, s.default))
    };
    assert_eq!(
        weight("households-weight-satisficing"),
        Some((0.0, 1.0, 0.5))
    );
    assert_eq!(
        weight("households-weight-prospect-theory"),
        Some((0.0, 1.0, 0.3))
    );

    let parsed = logos_syntax::parse(&nls);
    assert!(
        parsed.errors.is_empty(),
        "syntax errors in multi-paradigm nls: {:?}",
        parsed.errors
    );
    assert!(
        nls.contains("to-report sample-households-paradigm"),
        "{nls}"
    );
    assert!(
        nls.contains("to-report active-households-paradigm"),
        "{nls}"
    );
    assert!(
        nls.contains("households-paradigm = \"heterogeneous-mix\""),
        "{nls}"
    );
    assert!(
        nls.contains("to-report households-paradigm-share-satisficing"),
        "{nls}"
    );
    assert!(
        nls.contains("to-report households-paradigm-share-prospect-theory"),
        "{nls}"
    );
    assert!(
        nls.contains("to-report households-paradigm-share-cultural-imitation"),
        "{nls}"
    );
}

#[test]
fn wires_includes_and_breed_own_into_nlogox() {
    let raw_xml = "<?xml version=\"1.0\" encoding=\"utf-8\"?>\n\
<model version=\"NetLogo 7.0.4\" snapToGrid=\"false\">\n  \
<code><![CDATA[breed [ households household ]\nhouseholds-own [ wealth ]\n\nto setup\n  clear-all\n  reset-ticks\nend\n\nto go\n  tick\nend]]></code>\n  \
<widgets/>\n  \
<info/>\n  \
<previewCommands/>\n\
</model>\n";
    let mut model = Nlogox::parse(raw_xml).unwrap();
    let mut settings = BehaviorSettings::starter(
        "households",
        ParadigmKind::Consumat,
        TopologyKind::SmallWorld,
    );
    settings.breeds.insert(
        "traders".into(),
        BreedBehavior {
            paradigm: ParadigmKind::QLearning,
            topology: TopologyKind::ScaleFree,
            ..BreedBehavior::default()
        },
    );

    let before = model.code().unwrap();
    let after = include_in_code(&before, &settings);
    model.set_code(&after).unwrap();

    let updated = model.code().unwrap();
    assert!(
        updated.contains("__includes [ \"behavior.nls\" ]"),
        "{updated}"
    );
    assert!(
        updated.contains("households-own [ wealth action consumat-satisfaction consumat-uncertainty consumat-mode last-payoff ]"),
        "{updated}"
    );
    assert!(updated.contains("breed [ traders trader ]"), "{updated}");
    assert!(
        updated.contains("traders-own [ action q-action-index q-values last-payoff ]"),
        "{updated}"
    );
    assert_eq!(include_in_code(&updated, &settings), updated);
}

#[test]
fn writes_files_and_updates_project_manifest() {
    let tmp = tempfile::tempdir().unwrap();
    let proj = Project::new(tmp.path(), "Model.nlogox").unwrap();
    proj.save().unwrap();

    let settings = BehaviorSettings::starter(
        "farmers",
        ParadigmKind::ProspectTheory,
        TopologyKind::MooreRadius,
    );
    let added = write_files(tmp.path(), &settings, true).unwrap();
    assert_eq!(added.len(), 2);
    assert!(tmp.path().join(SETTINGS_FILE).is_file());
    assert!(tmp.path().join(NLS_FILE).is_file());

    let reloaded = BehaviorSettings::load(tmp.path()).unwrap().unwrap();
    assert_eq!(reloaded, settings);

    let proj_reloaded = Project::open(tmp.path()).unwrap();
    let files = proj_reloaded.files().unwrap();
    assert!(
        files
            .iter()
            .any(|f| f.path == SETTINGS_FILE && f.role == Role::Config)
    );
    assert!(
        files
            .iter()
            .any(|f| f.path == NLS_FILE && f.role == Role::Code)
    );
}

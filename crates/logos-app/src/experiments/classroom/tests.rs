use super::*;
use logos_experiment::classroom::{LockedValue, Notes, PresetParameter};

const MODEL: &str = r#"<?xml version="1.0" encoding="utf-8"?>
<model version="NetLogo 7.0.4" snapToGrid="true">
  <code><![CDATA[globals [ ]
to setup clear-all reset-ticks end
to go tick end]]></code>
  <widgets>
    <view x="0" y="0" width="100" height="100" patchSize="5.0" minPxcor="-5" maxPxcor="5" minPycor="-5" maxPycor="5" wrappingAllowedX="true" wrappingAllowedY="true"></view>
  </widgets>
  <info></info>
</model>"#;

fn preset() -> Preset {
    Preset {
        name: "Part A".into(),
        instructions: "Vary the yield.".into(),
        parameters: vec![PresetParameter {
            name: "patch-yield".into(),
            values: vec!["2".into(), "10".into()],
            min: Some(1.0),
            max: Some(20.0),
        }],
        locked: vec![LockedValue {
            name: "foragers".into(),
            value: "5".into(),
        }],
        metrics: vec!["count turtles".into()],
        repetitions: 2,
        stop_tick: 100,
        questions: vec!["Why?".into()],
        choices: vec![],
        ..Preset::default()
    }
}

#[test]
fn presets_are_checked_saved_and_guard_their_experiments() {
    let dir = tempfile::tempdir().unwrap();
    let model = dir.path().join("Patch Choice.nlogox");
    std::fs::write(&model, MODEL).unwrap();
    let mut bad = preset();
    bad.parameters[0].values = vec!["30".into()];
    assert!(save_preset(&model, &bad).is_err());
    bad = preset();
    bad.locked.push(LockedValue {
        name: "patch-yield".into(),
        value: "3".into(),
    });
    assert!(save_preset(&model, &bad).is_err());
    save_preset(&model, &preset()).unwrap();
    assert_eq!(presets(&model), [preset()]);

    // An experiment made from it, linked to it.
    let mut n = logos_nlogox::Nlogox::parse(MODEL.to_owned()).unwrap();
    classroom::add_one_factor(&mut n, &preset().sweep("Part A run").unwrap()).unwrap();
    let text = n.text().to_owned();
    let mut f = SettingsFile::load(&model);
    let mut s = f.get("Part A run");
    s.preset = Some("Part A".into());
    s.notes = Notes {
        hypothesis: "More yield, more turtles".into(),
        ..Notes::default()
    };
    f.set("Part A run", &s);
    save_file(&model, &f).unwrap();
    // Saving settings without the link keeps it.
    let mut again = SettingsFile::load(&model).get("Part A run");
    again.preset = None;
    crate::experiments::save_settings(&model, "Part A run", &again).unwrap();
    assert_eq!(
        SettingsFile::load(&model)
            .get("Part A run")
            .preset
            .as_deref(),
        Some("Part A")
    );

    assert!(check_run(&model, &text, "Part A run").is_ok());
    let why = refuse_edit(&model, "Part A run", "foragers", &["6".into()]).unwrap();
    assert!(why.contains("locked at 5"), "{why}");
    assert!(refuse_edit(&model, "Part A run", "patch-yield", &["4".into()]).is_none());
    let mut n2 = logos_nlogox::Nlogox::parse(text.clone()).unwrap();
    let idx = n2.experiment_index("Part A run").unwrap();
    n2.set_experiment_values(idx, "foragers", &["7".into()])
        .unwrap();
    let err = check_run(&model, n2.text(), "Part A run").unwrap_err();
    assert!(
        err.message
            .contains("foragers is 7 where the assignment has 5"),
        "{}",
        err.message
    );
    // Enable anyway: the change is allowed and recorded, and runs carry it.
    unlock(&model, "Part A run", "foragers").unwrap();
    assert!(refuse_edit(&model, "Part A run", "foragers", &["7".into()]).is_none());
    assert!(check_run(&model, n2.text(), "Part A run").is_ok());
    let record = assignment_record(&model, n2.text(), "Part A run").unwrap();
    assert_eq!(record.deviations.len(), 1);
    assert_eq!(record.deviations[0].used, "7");
    assert!(record.deviations[0].unlocked.is_some());
    let results = dir.path().join("results");
    std::fs::create_dir_all(&results).unwrap();
    std::fs::write(&model, n2.text()).unwrap();
    record_assignment(&model, &results, "Part A run").unwrap();
    assert_eq!(classroom::AssignmentRecord::read(&results), Some(record));
    assert!(unlock(&model, "not from a preset", "foragers").is_err());

    // The report without runs still lays out the setup and the notes.
    std::fs::write(&model, &text).unwrap();
    let out = dir.path().join("Part A.md");
    let files = write_report(&model, &text, "Part A run", None, &out, None).unwrap();
    assert_eq!(files, std::slice::from_ref(&out));
    let md = std::fs::read_to_string(&out).unwrap();
    assert!(md.contains("More yield, more turtles"), "{md}");
    assert!(
        md.contains("patch-yield = 2") || md.contains("| Values | 2, 10 |"),
        "{md}"
    );
    assert!(md.contains("foragers = 5 (locked)"), "{md}");
    assert!(md.contains("at tick 100"), "{md}");
    assert!(md.contains("Vary the yield."), "{md}");
    // foragers is back at 5, but it was unlocked, so the report still says so first.
    assert!(
        md.starts_with(
            "# Part A run\n\n**These settings deviated from the assignment (preset Part A):**\n\n\
                 - foragers: the assignment has 5, these runs used 5 (unlocked "
        ),
        "{md}"
    );

    delete_preset(&model, "Part A").unwrap();
    assert!(presets(&model).is_empty());
    assert!(check_run(&model, n2.text(), "Part A run").is_ok());
}

#[test]
fn a_notebook_from_assignment_runs_says_first_where_they_deviated() {
    let dir = tempfile::tempdir().unwrap();
    let model = dir.path().join("Patch Choice.nlogox");
    std::fs::write(&model, MODEL).unwrap();
    let results = dir.path().join("results").join("run");
    logos_experiment::results::ResultsDir::create(
        &results,
        logos_experiment::results::RunMeta {
            experiment: "Part A run".into(),
            model: model.clone(),
            project: dir.path().to_path_buf(),
            setup_file: None,
            netlogo_version: "native-0.0.0".into(),
            run_count: 0,
            variables: vec!["patch-yield".into()],
            metrics: vec!["count turtles".into()],
            update_plots: false,
            created: "2026-11-01T18:00:00-07:00".into(),
            provenance: None,
            measuring: None,
        },
    )
    .unwrap();
    classroom::AssignmentRecord {
        preset: "Part A".into(),
        deviations: vec![classroom::Deviation {
            name: "foragers".into(),
            default: "5".into(),
            used: "8".into(),
            unlocked: Some("2026-11-01T18:00:00-07:00".into()),
        }],
        ..Default::default()
    }
    .write(&results)
    .unwrap();
    let nb = dir.path().join("analysis.ipynb");
    let emit: crate::session::Emit = std::sync::Arc::new(|_: &str, _: Json| {});
    crate::notebooks::Notebooks::default()
        .export_results(&model, &results, &nb, false, "python", &emit)
        .unwrap();
    let cells: Json = serde_json::from_str(&std::fs::read_to_string(&nb).unwrap()).unwrap();
    let first = &cells["cells"][0];
    assert_eq!(first["cell_type"], "markdown");
    let text: String = match &first["source"] {
        Json::Array(lines) => lines.iter().filter_map(|l| l.as_str()).collect(),
        other => other.as_str().unwrap_or_default().to_owned(),
    };
    assert!(
        text.starts_with("**These settings deviated from the assignment (preset Part A):**"),
        "{text}"
    );
    assert!(
        text.contains("- foragers: the assignment has 5, these runs used 8 (unlocked"),
        "{text}"
    );
}

/// A part where the student chooses which of two sliders to vary.
fn choosing() -> Preset {
    let choice = |name: &str, value: &str| classroom::PresetChoice {
        name: name.into(),
        values: vec!["1".into(), value.into(), "10".into()],
        min: Some(1.0),
        max: Some(10.0),
        value: value.into(),
    };
    Preset {
        name: "Part A".into(),
        locked: vec![LockedValue {
            name: "foragers".into(),
            value: "5".into(),
        }],
        choices: vec![choice("patch-yield", "2"), choice("speed", "3")],
        metrics: vec!["count turtles".into()],
        repetitions: 2,
        ..Preset::default()
    }
}

#[test]
fn a_part_where_the_student_chooses_locks_only_after_the_choice() {
    let dir = tempfile::tempdir().unwrap();
    let model = dir.path().join("Patch Choice.nlogox");
    std::fs::write(&model, MODEL).unwrap();
    // A preset with choices saves without a slider of its own, each choice checked.
    save_preset(&model, &choosing()).unwrap();
    let mut bad = choosing();
    bad.choices[1].min = Some(20.0);
    assert!(
        save_preset(&model, &bad)
            .unwrap_err()
            .message
            .contains("speed")
    );
    let mut both = choosing();
    both.locked.push(LockedValue {
        name: "speed".into(),
        value: "3".into(),
    });
    assert!(save_preset(&model, &both).is_err());
    let lga = dir.path().join("Patch Choice.lga");
    let spec = PackageSpec {
        title: "Patch choice".into(),
        parts: vec!["Part A".into()],
        ..PackageSpec::default()
    };
    make_assignment(&model, &spec, &lga).unwrap();
    let student = PathBuf::from(open_assignment(&lga).unwrap()["model"].as_str().unwrap());

    // Before the choice only "do not change" is locked on the Interface tab.
    let names = |j: &Json| {
        j["locked"]
            .as_array()
            .unwrap()
            .iter()
            .map(|l| l["name"].as_str().unwrap().to_owned())
            .collect::<Vec<_>>()
    };
    assert_eq!(names(&assignment_locks(&student, None)), ["foragers"]);

    // The student chooses speed: the experiment records it, and its part varies speed and
    // holds patch-yield at the part's value.
    let p = choosing().with_choice(Some("speed"));
    let mut n = logos_nlogox::Nlogox::parse(MODEL.to_owned()).unwrap();
    classroom::add_one_factor(&mut n, &p.sweep("Part A").unwrap()).unwrap();
    let mut f = SettingsFile::load(&student);
    let mut s = f.get("Part A");
    s.preset = Some("Part A".into());
    s.chosen = Some("speed".into());
    f.set("Part A", &s);
    save_file(&student, &f).unwrap();
    assert_eq!(
        SettingsFile::load(&student).get("Part A").chosen.as_deref(),
        Some("speed")
    );
    let open = preset_for(&student, "Part A").unwrap();
    assert_eq!(open.parameters[0].name, "speed");
    assert_eq!(
        names(&assignment_locks(&student, Some("Part A"))),
        ["foragers", "patch-yield"]
    );
    let record = assignment_record(&student, n.text(), "Part A").unwrap();
    assert_eq!(record.chosen.as_deref(), Some("speed"));

    // The check holds the runs to the part as chosen.
    let run = |n: u64, yield_: &str, speed: &str| {
        serde_json::to_vec(&json!({
            "result": { "runNumber": n, "settings": [
                { "name": "patch-yield", "text": yield_, "value": yield_.parse::<f64>().unwrap() },
                { "name": "speed", "text": speed, "value": speed.parse::<f64>().unwrap() },
                { "name": "foragers", "text": "5", "value": 5.0 }
            ] }
        }))
        .unwrap()
    };
    let mut files = std::collections::BTreeMap::new();
    files.insert(
        "results/Part A/runs/000001.json".to_owned(),
        run(1, "2", "1"),
    );
    files.insert(
        "results/Part A/runs/000002.json".to_owned(),
        run(2, "7", "10"),
    );
    let sub = |chosen: Option<&str>| package::SubmittedPart {
        part: "Part A".into(),
        experiment: "Part A".into(),
        results: "results/Part A".into(),
        runs: 2,
        chosen: chosen.map(str::to_owned),
    };
    let lines = against_part(&choosing(), &sub(Some("speed")), &files, &[]);
    assert_eq!(lines.len(), 1, "{lines:?}");
    assert!(
        lines[0].starts_with("In run 2: patch-yield is locked at 2"),
        "{lines:?}"
    );
    assert!(
        against_part(&choosing(), &sub(None), &files, &[])[0].starts_with("No setting was chosen")
    );
    assert!(
        against_part(&choosing(), &sub(Some("food")), &files, &[])[0]
            .starts_with("food was chosen")
    );
    // A setting the student's record already names isn't named twice.
    assert!(
        against_part(
            &choosing(),
            &sub(Some("speed")),
            &files,
            &["patch-yield: unlocked".into()]
        )
        .is_empty()
    );
}

/// The assignment and a submission made from a folder that holds the
/// instructor's whole settings file (a copied model folder, a TA's machine) carry no key.
#[test]
fn no_answer_key_is_in_an_assignment_or_a_submission() {
    const CANARY: &str = "CANARY-a17c3d55";
    let dir = tempfile::tempdir().unwrap();
    let model = dir.path().join("Patch Choice.nlogox");
    std::fs::write(&model, MODEL).unwrap();
    let part = Preset {
        name: "Part C: watch".into(),
        kind: PartKind::Observe,
        snapshots: vec![classroom::SnapshotSpec {
            name: "At tick 20".into(),
            questions: vec![],
        }],
        questions: vec!["Why?".into()],
        keys: vec![classroom::AnswerKey {
            question: "Why?".into(),
            expected: CANARY.into(),
            tolerance: None,
            percent: false,
        }],
        ..Preset::default()
    };
    let mut f = SettingsFile::load(&model);
    part.to_doc(f.doc_mut());
    save_file(&model, &f).unwrap();
    let keyed = std::fs::read(model.with_file_name("Patch Choice.experiments.toml")).unwrap();
    assert!(
        String::from_utf8_lossy(&keyed).contains(CANARY),
        "the instructor's file keeps its key"
    );
    let spec = PackageSpec {
        title: "Watch".into(),
        parts: vec![part.name.clone()],
        ..PackageSpec::default()
    };
    let lga = dir.path().join("Watch.lga");
    make_assignment(&model, &spec, &lga).unwrap();
    let grep = |what: &str, files: &std::collections::BTreeMap<String, Vec<u8>>| {
        for (name, bytes) in files {
            let text = String::from_utf8_lossy(bytes);
            assert!(!text.contains(CANARY), "{what}: {name} holds the canary");
            if name.ends_with(".toml") {
                assert!(
                    !text.contains("expected") && !text.contains("keys"),
                    "{what}: {name}: {text}"
                );
            }
        }
    };
    grep("assignment", &package::read_zip(&lga).unwrap());
    let student = PathBuf::from(open_assignment(&lga).unwrap()["model"].as_str().unwrap());
    // The instructor's whole file lands in the student's folder.
    std::fs::write(
        student.with_file_name("Patch Choice.experiments.toml"),
        &keyed,
    )
    .unwrap();
    let png = "data:image/png;base64,iVBORw0KGgo=";
    let snap = Snapshot {
        name: "At tick 20".into(),
        tick: 20.0,
        seed: Some(7),
        setup: "setup".into(),
        go: "go".into(),
        engine: "native".into(),
        ..Snapshot::default()
    };
    save_snapshot(&student, MODEL, "Part C: watch", snap, png).unwrap();
    let out = dir.path().join("s.lgs");
    submit(
        &student,
        MODEL,
        "Ada",
        &out,
        &std::collections::HashMap::new(),
        None,
        0,
    )
    .unwrap();
    let files = package::read_zip(&out).unwrap();
    assert!(
        files.contains_key("Patch Choice.experiments.toml"),
        "the settings are in the submission"
    );
    grep("submission", &files);
}

#[test]
fn an_observation_part_keeps_its_snapshots_and_submits_them() {
    let dir = tempfile::tempdir().unwrap();
    let model = dir.path().join("Patch Choice.nlogox");
    std::fs::write(&model, MODEL).unwrap();
    let part = Preset {
        name: "Part C: watch".into(),
        kind: PartKind::Observe,
        locked: vec![LockedValue {
            name: "foragers".into(),
            value: "5".into(),
        }],
        snapshots: vec![classroom::SnapshotSpec {
            name: "At tick 20".into(),
            questions: vec!["What do you see?".into()],
        }],
        questions: vec!["Why?".into()],
        keys: vec![classroom::AnswerKey {
            question: "Why?".into(),
            expected: "food.".into(),
            tolerance: None,
            percent: false,
        }],
        ..Preset::default()
    };
    let mut f = SettingsFile::load(&model);
    part.to_doc(f.doc_mut());
    save_file(&model, &f).unwrap();
    let spec = PackageSpec {
        title: "Watch".into(),
        parts: vec![part.name.clone()],
        ..PackageSpec::default()
    };
    let lga = dir.path().join("Watch.lga");
    make_assignment(&model, &spec, &lga).unwrap();
    let student = PathBuf::from(open_assignment(&lga).unwrap()["model"].as_str().unwrap());
    let view = assignment_view(&student, MODEL).unwrap();
    assert_eq!(view["parts"][0]["observe"], true);
    assert_eq!(view["parts"][0]["snapshots"], 0);
    // An observation part open greys its locks.
    let locks = assignment_locks(&student, Some("Part C: watch"));
    assert_eq!(locks["locked"][0]["name"], "foragers");

    // A snapshot: its picture beside the model, in a folder Windows can name.
    let png = "data:image/png;base64,iVBORw0KGgo=";
    let snap = Snapshot {
        name: "At tick 20".into(),
        tick: 20.0,
        monitors: vec![classroom::MonitorValue {
            label: "Foragers".into(),
            reporter: "count turtles".into(),
            text: "5".into(),
            precision: Some(0),
        }],
        settings: vec![LockedValue {
            name: "foragers".into(),
            value: "6".into(),
        }],
        seed: Some(7),
        setup: "setup".into(),
        go: "go".into(),
        engine: "native".into(),
        ..Snapshot::default()
    };
    let o = save_snapshot(&student, MODEL, "Part C: watch", snap.clone(), png).unwrap();
    assert_eq!(o.snapshots[0].picture, "snapshot 1.png");
    let folder = student
        .parent()
        .unwrap()
        .join("observations")
        .join("Part C- watch");
    assert!(folder.join("snapshot 1.png").is_file());
    assert!(!o.snapshots[0].model_core_sha256.is_empty());
    // A note and an answer are kept; what the snapshot recorded isn't changed.
    let mut edited = o.clone();
    edited.snapshots[0].note = "They cluster.".into();
    edited.snapshots[0].tick = 999.0;
    edited.answers = vec![classroom::Answer {
        question: "Why?".into(),
        answer: "Food.".into(),
    }];
    let o = save_observation(&student, &edited).unwrap();
    assert_eq!(o.snapshots[0].note, "They cluster.");
    assert_eq!(o.snapshots[0].tick, 20.0);
    assert_eq!(
        assignment_view(&student, MODEL).unwrap()["parts"][0]["snapshots"],
        1
    );

    // The submission carries the snapshots, their pictures and a report.
    let out = dir.path().join("s.lgs");
    submit(
        &student,
        MODEL,
        "Ada",
        &out,
        &std::collections::HashMap::new(),
        None,
        0,
    )
    .unwrap();
    let files = package::read_zip(&out).unwrap();
    assert!(files.contains_key("observations/Part C- watch/observation.json"));
    // The whole assignment with the answers goes in too, the part's snapshot inside.
    let page = String::from_utf8(files[package::DOCUMENT_FILE].clone()).unwrap();
    assert!(page.contains("data:image/png;base64,"), "{page}");
    assert!(files.contains_key("observations/Part C- watch/snapshot 1.png"));
    let report = String::from_utf8_lossy(&files["Part C: watch report.html"]).into_owned();
    assert!(
        report.contains("At tick 20 (tick 20)")
            && report.contains("They cluster.")
            && report.contains("data:image/png"),
        "{report}"
    );
    // The check counts the snapshots and holds them to the part's locks.
    let checked = check_submission(&model, &out).unwrap();
    let part = &checked["check"]["parts"][0];
    assert_eq!(part["runs"], 1);
    // The answer is marked against the instructor's key, which the student's copy lacks.
    assert_eq!(part["answers"][0]["mark"], "within", "{part}");
    assert_eq!(part["answers"][0]["answer"], "Food.");
    assert!(
        !std::fs::read_to_string(student.with_file_name("Patch Choice.experiments.toml"))
            .unwrap()
            .contains("food.")
    );
    assert!(
        check_submission(&student, &out).unwrap()["check"]["parts"][0]
            .get("answers")
            .is_none()
    );
    assert!(
        part["deviations"][0]
            .as_str()
            .unwrap()
            .contains("foragers was 6"),
        "{part}"
    );

    // Re-running: the experiment it adds, and a run that can't be repeated said so.
    let text = snapshot_model(MODEL, &snap).unwrap();
    let n = logos_nlogox::Nlogox::parse(text).unwrap();
    assert!(logos_experiment::find_experiment(n.text(), RECHECK).is_ok());
    let mut changed = snap.clone();
    changed.log.push(classroom::LogEvent {
        tick: 5.0,
        kind: "press".into(),
        name: "save movie".into(),
        value: String::new(),
    });
    assert!(changed.not_replayable().is_some());
}

#[test]
fn an_experiment_parts_pictures_are_planned_kept_submitted_and_checked_by_seed() {
    let dir = tempfile::tempdir().unwrap();
    let model = dir.path().join("Patch Choice.nlogox");
    let part = Preset {
        pictures: vec![classroom::PictureSpec {
            tick: Some(50),
            runs: classroom::FIRST_OF_EACH_VALUE.into(),
        }],
        ..preset()
    };
    let mut n = logos_nlogox::Nlogox::parse(MODEL.to_owned()).unwrap();
    classroom::add_one_factor(&mut n, &part.sweep("Part A run").unwrap()).unwrap();
    let text = n.into_text();
    std::fs::write(&model, &text).unwrap();
    let mut f = SettingsFile::load(&model);
    part.to_doc(f.doc_mut());
    f.doc_mut()["experiments"]["Part A run"]["preset"] = toml_edit::value("Part A");
    save_file(&model, &f).unwrap();

    // From the experiment: BehaviorSpace's runs, each with its seed, and one picture per value.
    let plan = replay_plan(&model, &text, "Part A run", None).unwrap();
    assert_eq!(plan.parameter, "patch-yield");
    assert_eq!(plan.time_limit, 100);
    assert_eq!(plan.runs.len(), 4);
    let first = &plan.runs[0];
    assert_eq!(first.run, 1);
    assert!(
        first.settings.iter().any(|l| l.name == classroom::SEED),
        "{first:?}"
    );
    assert!(first.finals.is_empty());
    let names: Vec<&str> = plan.pictures.iter().map(|p| p.name.as_str()).collect();
    let values: Vec<&str> = plan
        .pictures
        .iter()
        .map(|p| {
            plan.runs
                .iter()
                .find(|r| r.run == p.run)
                .unwrap()
                .value
                .as_str()
        })
        .collect();
    assert_eq!(names.len(), 2, "{names:?}");
    assert_eq!(names[0], "Run 1 at tick 50");
    assert_eq!(values, ["2", "10"]);

    // A picture of run 1, kept in a results folder of the model, replacing one of its name.
    let results = dir.path().join("results").join("Part A run-1");
    std::fs::create_dir_all(results.join("runs")).unwrap();
    let seed: i64 = first
        .settings
        .iter()
        .find(|l| l.name == classroom::SEED)
        .unwrap()
        .value
        .parse()
        .unwrap();
    let picture = Snapshot {
        name: "Run 1 at tick 50".into(),
        tick: 50.0,
        settings: first
            .settings
            .iter()
            .filter(|l| l.name != classroom::SEED)
            .cloned()
            .collect(),
        seed: Some(seed),
        setup: "setup".into(),
        go: "go".into(),
        engine: "native".into(),
        monitors: vec![classroom::MonitorValue {
            label: "Foragers".into(),
            reporter: "count turtles".into(),
            text: "5".into(),
            precision: Some(0),
        }],
        run: Some(1),
        ..Snapshot::default()
    };
    let png = "data:image/png;base64,iVBORw0KGgo=";
    assert!(save_picture(&model, &text, dir.path(), picture.clone(), png).is_err());
    save_picture(&model, &text, &results, picture.clone(), png).unwrap();
    let kept = save_picture(&model, &text, &results, picture.clone(), png).unwrap();
    assert_eq!(kept.len(), 1);
    assert_eq!(kept[0].picture, "pictures/run-1-tick-50.png");
    assert!(results.join("pictures").join("run-1-tick-50.png").is_file());
    assert_eq!(
        replay_plan(&model, &text, "Part A run", Some(&results))
            .unwrap()
            .taken
            .len(),
        1
    );

    // The submission's results carry them.
    let carried = package::results_files(&results, "results/Part A").unwrap();
    assert!(carried.contains_key("results/Part A/pictures.json"));
    assert!(carried.contains_key("results/Part A/pictures/run-1-tick-50.png"));

    // The check holds each picture to the run it names: its seed and settings.
    let run_json = |n: u64, yield_: &str, seed: i64| {
        serde_json::to_vec(&json!({
            "record": { "runNumber": n },
            "result": {
                "runNumber": n,
                "settings": first.settings.iter().map(|l| {
                    let v = if l.name == classroom::SEED { seed.to_string() } else if l.name == "patch-yield" { yield_.to_owned() } else { l.value.clone() };
                    json!({ "name": l.name, "text": v, "value": v.parse::<f64>().unwrap_or(0.0) })
                }).collect::<Vec<_>>(),
                "measurements": []
            }
        }))
        .unwrap()
    };
    let mut wrong = picture.clone();
    wrong.name = "Run 2 at tick 50".into();
    wrong.run = Some(2);
    let mut missing = picture.clone();
    missing.name = "Run 9 at tick 50".into();
    missing.run = Some(9);
    let mut files = std::collections::BTreeMap::new();
    files.insert(
        package::SUBMISSION_FILE.to_owned(),
        package::SubmissionManifest {
            student: "Ada".into(),
            parts: vec![package::SubmittedPart {
                part: "Part A".into(),
                experiment: "Part A run".into(),
                results: "results/Part A".into(),
                runs: 2,
                chosen: None,
            }],
            ..Default::default()
        }
        .to_toml()
        .into_bytes(),
    );
    files.insert(
        "results/Part A/runs/000001.json".into(),
        run_json(1, "2", seed),
    );
    files.insert(
        "results/Part A/runs/000002.json".into(),
        run_json(2, "2", seed + 1),
    );
    files.insert(
        "results/Part A/pictures.json".into(),
        serde_json::to_vec(&vec![picture.clone(), wrong, missing]).unwrap(),
    );
    let lgs = dir.path().join("Ada.lgs");
    package::write_zip(&lgs, &files).unwrap();
    // No engine here: the runs taken again fail to run, and say so.
    let no_engine: &RunCopy = &|_, _, _, _| Err(AppError::new("no engine in this test"));
    let out = recheck(&model, &text, &lgs, 1, no_engine).unwrap();
    let pictures: Vec<&Json> = out["runs"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|r| r["picture"] == true)
        .collect();
    assert_eq!(pictures.len(), 3, "{out}");
    assert_eq!(pictures[0]["snapshot"], "Run 1 at tick 50");
    assert_eq!(pictures[0]["error"], "no engine in this test");
    assert!(
        pictures[1]["error"]
            .as_str()
            .unwrap()
            .contains("aren't those run 2 recorded"),
        "{out}"
    );
    assert!(
        pictures[2]["error"].as_str().unwrap().contains("no run 9"),
        "{out}"
    );
    // An end picture is marked, and kept so.
    let json = serde_json::to_string(&Snapshot {
        end: true,
        ..picture.clone()
    })
    .unwrap();
    assert!(json.contains("\"end\":true"), "{json}");
    assert!(!serde_json::to_string(&picture).unwrap().contains("\"end\""));
    // The re-run of a picture stops at its tick with its monitors.
    let again = snapshot_model(&text, &picture).unwrap();
    let e = logos_experiment::find_experiment(&again, RECHECK).unwrap();
    assert_eq!(e.time_limit, 50);
    assert_eq!(e.metrics, ["count turtles"]);
    assert!(
        e.runs()[0]
            .values
            .iter()
            .any(|(n, v)| n == classroom::SEED && *v == seed.to_string())
    );
}

#[test]
fn an_assignment_that_turns_the_assistant_off_says_so_and_its_submission_records_it() {
    let dir = tempfile::tempdir().unwrap();
    let model = dir.path().join("Patch Choice.nlogox");
    std::fs::write(&model, MODEL).unwrap();
    let part = Preset {
        name: "Part C".into(),
        kind: PartKind::Observe,
        ..Preset::default()
    };
    let mut f = SettingsFile::load(&model);
    part.to_doc(f.doc_mut());
    save_file(&model, &f).unwrap();
    // The instructor's own model has the assistant.
    assert!(!assistant_off(&model));
    let spec = PackageSpec {
        title: "No AI".into(),
        parts: vec!["Part C".into()],
        assistant_off: true,
        ..PackageSpec::default()
    };
    let lga = dir.path().join("No AI.lga");
    make_assignment(&model, &spec, &lga).unwrap();
    // The draft keeps the choice for the next package.
    assert!(assignment_draft(&model).unwrap().assistant_off);
    let student = PathBuf::from(open_assignment(&lga).unwrap()["model"].as_str().unwrap());
    assert!(assistant_off(&student));
    assert_eq!(
        assignment_view(&student, MODEL).unwrap()["assistantOff"],
        true
    );

    // The submission records it, with the assistant's chats found.
    let snap = Snapshot {
        name: "Snapshot 1".into(),
        tick: 5.0,
        ..Snapshot::default()
    };
    save_snapshot(
        &student,
        MODEL,
        "Part C",
        snap,
        "data:image/png;base64,iVBORw0KGgo=",
    )
    .unwrap();
    let out = dir.path().join("Ada.lgs");
    submit(
        &student,
        MODEL,
        "Ada",
        &out,
        &std::collections::HashMap::new(),
        None,
        2,
    )
    .unwrap();
    let checked = check_submission(&model, &out).unwrap();
    assert_eq!(
        checked["check"]["manifest"]["assistantOff"], true,
        "{checked}"
    );
    assert_eq!(checked["check"]["manifest"]["assistantChats"], 2);
}

#[test]
fn in_an_assignment_run_waits_for_the_hypothesis_and_a_part_says_what_is_left() {
    let dir = tempfile::tempdir().unwrap();
    let model = dir.path().join("Patch Choice.nlogox");
    std::fs::write(&model, MODEL).unwrap();
    let mut f = SettingsFile::load(&model);
    preset().to_doc(f.doc_mut());
    save_file(&model, &f).unwrap();
    let spec = PackageSpec {
        title: "Gates".into(),
        parts: vec!["Part A".into()],
        ..PackageSpec::default()
    };
    let lga = dir.path().join("Gates.lga");
    make_assignment(&model, &spec, &lga).unwrap();
    let student = PathBuf::from(open_assignment(&lga).unwrap()["model"].as_str().unwrap());
    let mut n = logos_nlogox::Nlogox::parse(MODEL.to_owned()).unwrap();
    classroom::add_one_factor(&mut n, &preset().sweep("Part A run").unwrap()).unwrap();
    std::fs::write(&student, n.text()).unwrap();
    let mut settings = crate::experiments::LogosSettings {
        preset: Some("Part A".into()),
        ..Default::default()
    };
    crate::experiments::save_settings(&student, "Part A run", &settings).unwrap();

    // Run waits for the hypothesis and the reasoning.
    let err = check_run(&student, n.text(), "Part A run").unwrap_err();
    assert_eq!(
        err.message,
        "Before Run, write your hypothesis and your reasoning."
    );
    let left = part_left(&student, n.text(), &preset());
    assert_eq!(left, ["the runs", "3 answers"]);
    settings.notes = Notes {
        hypothesis: "More yield, more foragers.".into(),
        reasoning: "Food.".into(),
        answers: vec![],
    };
    crate::experiments::save_settings(&student, "Part A run", &settings).unwrap();
    if let Err(e) = check_run(&student, n.text(), "Part A run") {
        panic!("{}", e.message);
    }
    assert_eq!(
        part_left(&student, n.text(), &preset()),
        ["the runs", "1 answer"]
    );
    // The card says the same.
    let view = assignment_view(&student, n.text()).unwrap();
    assert_eq!(view["parts"][0]["complete"], false);
    assert_eq!(view["parts"][0]["left"][1], "1 answer");

    // The record keeps the hypothesis as it was at Run.
    let r = assignment_record(&student, n.text(), "Part A run").unwrap();
    assert_eq!(r.hypothesis.as_deref(), Some("More yield, more foragers."));

    // The instructor's own model, not from an assignment, runs without them.
    assert!(check_run(&model, MODEL, "Part A run").is_ok());
}

#[test]
fn the_draft_keeps_out_of_the_interface_tabs_unlocks() {
    let dir = tempfile::tempdir().unwrap();
    let model = dir.path().join("Patch Choice.nlogox");
    std::fs::write(&model, MODEL).unwrap();
    save_preset(&model, &preset()).unwrap();
    // A draft written in [assignment], beside the Interface tab's unlocks.
    let mut f = SettingsFile::load(&model);
    f.doc_mut()["assignment"] = toml_edit::Item::Table(toml_edit::Table::new());
    f.doc_mut()["assignment"]["title"] = toml_edit::value("Old");
    f.doc_mut()["assignment"]["parts"] = toml_edit::value(toml_edit::Array::from_iter(["Part A"]));
    save_file(&model, &f).unwrap();
    let mut f = SettingsFile::load(&model);
    classroom::add_interface_unlock(f.doc_mut(), "foragers", "2026-11-02T12:00:00-07:00");
    save_file(&model, &f).unwrap();
    assert_eq!(assignment_draft(&model).unwrap().title, "Old");
    let spec = PackageSpec {
        title: "New".into(),
        parts: vec!["Part A".into()],
        ..PackageSpec::default()
    };
    make_assignment(&model, &spec, &dir.path().join("a.lga")).unwrap();
    let f = SettingsFile::load(&model);
    assert_eq!(classroom::interface_unlocks(f.doc())[0].name, "foragers");
    assert!(f.doc()["assignment"].get("title").is_none());
    assert_eq!(assignment_draft(&model).unwrap().title, "New");
}

#[test]
fn a_rerun_takes_the_first_middle_and_last_runs_with_their_seeds() {
    let run = |n: u64, yield_: &str, seed: &str| {
        serde_json::to_vec(&json!({
            "record": { "runNumber": n },
            "result": {
                "runNumber": n,
                "settings": [
                    { "name": "patch-yield", "text": yield_, "value": yield_.parse::<f64>().unwrap() },
                    { "name": "random-seed", "text": seed, "value": seed.parse::<f64>().unwrap() },
                    { "name": "strategy", "text": "greedy", "value": "greedy" },
                    { "name": "foragers", "text": "5", "value": 5.0 }
                ],
                "measurements": [ { "step": 100, "values": [ { "text": format!("{n}0"), "value": 1.0 } ] } ]
            }
        }))
        .unwrap()
    };
    let mut files = std::collections::BTreeMap::new();
    for n in 1..=5u64 {
        files.insert(
            format!("results/Part A/runs/{n:06}.json"),
            run(n, if n < 3 { "2" } else { "10" }, &n.to_string()),
        );
    }
    let parts = [package::SubmittedPart {
        part: "Part A".into(),
        experiment: "Part A".into(),
        results: "results/Part A".into(),
        runs: 5,
        chosen: None,
    }];
    let picked = runs_to_recheck(&files, &parts, 3);
    assert_eq!(picked.iter().map(|r| r.run).collect::<Vec<_>>(), [1, 3, 5]);
    assert_eq!(picked[1].finals, ["30"]);
    assert_eq!(
        picked[1].settings[2],
        ("strategy".into(), "\"greedy\"".into())
    );
    assert_eq!(runs_to_recheck(&files, &parts, 1).len(), 1);

    let text = recheck_model(MODEL, &picked[2], &preset()).unwrap();
    let e = logos_experiment::find_experiment(&text, RECHECK).unwrap();
    assert_eq!(e.runs().len(), 1);
    let settings = &e.runs()[0].values;
    let get = |n: &str| {
        settings
            .iter()
            .find(|(k, _)| k == n)
            .map(|(_, v)| v.clone())
    };
    assert_eq!(get("random-seed").as_deref(), Some("5"));
    assert_eq!(get("patch-yield").as_deref(), Some("10"));
    assert_eq!(get("strategy").as_deref(), Some("\"greedy\""));
    assert_eq!(e.time_limit, 100);
    assert_eq!(e.metrics, ["count turtles"]);
}

#[test]
fn pictures_in_the_instructions_go_beside_the_model_and_into_the_package() {
    let dir = tempfile::tempdir().unwrap();
    let model = dir.path().join("Patch Choice.nlogox");
    std::fs::write(&model, MODEL).unwrap();
    let chosen = dir.path().join("elsewhere");
    std::fs::create_dir_all(&chosen).unwrap();
    std::fs::write(chosen.join("map (1).png"), b"PNG").unwrap();
    let md = add_picture(&model, &chosen.join("map (1).png")).unwrap();
    assert_eq!(
        md,
        "![map (1)](file:Patch%20Choice%20files/map%20%281%29.png)"
    );
    assert!(
        dir.path()
            .join("Patch Choice files")
            .join("map (1).png")
            .is_file()
    );

    let mut p = preset();
    p.instructions = format!("## Part A\n\n{md}");
    save_preset(&model, &p).unwrap();
    let lga = dir.path().join("Patch Choice.lga");
    let spec = PackageSpec {
        title: "Patch choice".into(),
        instructions: "Read **both** parts.".into(),
        parts: vec!["Part A".into()],
        ..PackageSpec::default()
    };
    let m = make_assignment(&model, &spec, &lga).unwrap();
    assert!(
        m.files
            .contains(&"Patch Choice files/map (1).png".to_owned()),
        "{:?}",
        m.files
    );
    let opened = open_assignment(&lga).unwrap();
    let student = PathBuf::from(opened["model"].as_str().unwrap());
    assert_eq!(
        std::fs::read(
            student
                .parent()
                .unwrap()
                .join("Patch Choice files")
                .join("map (1).png")
        )
        .unwrap(),
        b"PNG"
    );
    // A report takes the instructions as the app rendered them.
    let out = dir.path().join("r.html");
    let text = std::fs::read_to_string(&model).unwrap();
    let mut n = logos_nlogox::Nlogox::parse(text).unwrap();
    classroom::add_one_factor(&mut n, &preset().sweep("Part A run").unwrap()).unwrap();
    write_report(
        &model,
        n.text(),
        "Part A run",
        None,
        &out,
        Some("<h2>Part A</h2><p>rendered</p>".into()),
    )
    .unwrap();
    let html = std::fs::read_to_string(&out).unwrap();
    assert!(html.contains("<h2>Instructions</h2>\n<div class=\"instructions\"><h2>Part A</h2><p>rendered</p></div>"), "{html}");
}

#[test]
fn making_an_assignment_keeps_a_draft_and_an_opened_one_fills_in_too() {
    let dir = tempfile::tempdir().unwrap();
    let model = dir.path().join("Patch Choice.nlogox");
    std::fs::write(&model, MODEL).unwrap();
    std::fs::create_dir_all(dir.path().join("data")).unwrap();
    std::fs::write(dir.path().join("data").join("land.csv"), "1,2").unwrap();
    std::fs::create_dir_all(dir.path().join("Patch Choice files")).unwrap();
    std::fs::write(
        dir.path().join("Patch Choice files").join("map.png"),
        b"PNG",
    )
    .unwrap();
    save_preset(&model, &preset()).unwrap();
    assert_eq!(assignment_draft(&model), None);

    let spec = PackageSpec {
        title: "Patch choice".into(),
        instructions: "Read both parts.\n\n![map](file:Patch%20Choice%20files/map.png)".into(),
        parts: vec!["Part A".into()],
        author: String::new(),
        credit: "Model: A. Modeler.".into(),
        files: vec!["data/land.csv".into()],
        students_change_logos_settings: false,
        assistant_off: false,
        runs: Vec::new(),
    };
    let lga = dir.path().join("Patch Choice.lga");
    make_assignment(&model, &spec, &lga).unwrap();
    // The instructor's folder keeps the draft, and no assignment.toml, so the model doesn't
    // turn into a student's.
    assert_eq!(assignment_draft(&model), Some(spec.clone()));
    assert!(Manifest::beside(&model).is_none());

    // The package's settings carry the presets only.
    let opened = open_assignment(&lga).unwrap();
    let student = PathBuf::from(opened["model"].as_str().unwrap());
    let shared =
        std::fs::read_to_string(student.with_file_name("Patch Choice.experiments.toml")).unwrap();
    assert!(!shared.contains("[assignment]"), "{shared}");
    // Opened from the assignment, it fills in from the assignment: the data file the
    // instructor named, not those that go in by themselves.
    assert_eq!(assignment_draft(&student), Some(spec.clone()));

    // A change made there is the draft from then on.
    let changed = PackageSpec {
        title: "Patch choice, again".into(),
        ..spec
    };
    make_assignment(&student, &changed, &dir.path().join("again.lga")).unwrap();
    assert_eq!(assignment_draft(&student), Some(changed));
}

#[test]
fn importing_saves_the_pictures_and_names_them() {
    let dir = tempfile::tempdir().unwrap();
    let model = dir.path().join("Patch Choice.nlogox");
    std::fs::write(&model, MODEL).unwrap();
    let mut buf = std::io::Cursor::new(Vec::new());
    {
        use std::io::Write;
        let mut w = zip::ZipWriter::new(&mut buf);
        let o = zip::write::SimpleFileOptions::default();
        w.start_file("word/document.xml", o).unwrap();
        w.write_all(br#"<w:document xmlns:w="w" xmlns:r="r" xmlns:a="a"><w:body><w:p><w:pPr><w:pStyle w:val="Heading2"/></w:pPr><w:r><w:t>Step 1</w:t></w:r></w:p><w:p><w:r><w:drawing><a:blip r:embed="rId1"/></w:drawing></w:r></w:p></w:body></w:document>"#).unwrap();
        w.start_file("word/_rels/document.xml.rels", o).unwrap();
        w.write_all(br#"<Relationships><Relationship Id="rId1" Target="media/image1.png"/></Relationships>"#).unwrap();
        w.start_file("word/media/image1.png", o).unwrap();
        w.write_all(b"PNG").unwrap();
        w.finish().unwrap();
    }
    let docx = dir.path().join("assignment.docx");
    std::fs::write(&docx, buf.into_inner()).unwrap();
    let md = import_instructions(&model, &docx).unwrap();
    assert_eq!(
        md,
        "## Step 1\n\n![image1](file:Patch%20Choice%20files/assignment%20image1.png)\n"
    );
    assert!(import_instructions(&model, &dir.path().join("x.txt")).is_err());
}

#[test]
fn an_unreadable_experiment_leaves_the_others_listed() {
    let dir = tempfile::tempdir().unwrap();
    let model = dir.path().join("m.nlogox");
    let text = MODEL.replace(
        "<info></info>",
        "<info></info>\n  <experiments>\n    <experiment name=\"Old\" repetitions=\"1\" \
             sequentialRunOrder=\"true\" runMetricsEveryStep=\"false\">\n      \
             <preExperiment>clear-all</preExperiment>\n      <setup>setup</setup>\n      \
             <go>go</go>\n    </experiment>\n    <experiment name=\"Broken\" repetitions=\"1\">\n      \
             <setup>setup</setup>\n      <go>go</go>\n      <constants>\n        \
             <steppedValueSet variable=\"x\" first=\"one\" step=\"1\" last=\"3\"></steppedValueSet>\n      \
             </constants>\n    </experiment>\n  </experiments>",
    );
    let mut n = logos_nlogox::Nlogox::parse(text).unwrap();
    classroom::add_one_factor(&mut n, &preset().sweep("Mine").unwrap()).unwrap();
    std::fs::write(&model, n.text()).unwrap();
    assert!(logos_experiment::parse_experiments(n.text()).is_err());
    let listed = crate::experiments::list(&model, n.text()).unwrap();
    // "Broken" can't be read; "Old" can, pre-experiment command and all, as in Wolf Sheep
    // Predation's stock experiments.
    let names: Vec<&str> = listed.iter().map(|e| e.name.as_str()).collect();
    assert_eq!(names, ["Old", "Mine"]);
    let mine = &listed[1];
    assert_eq!(mine.run_count, 4);
    assert!(
        mine.parts.contains(&"metrics".to_owned()),
        "{:?}",
        mine.parts
    );
    assert!(logos_experiment::find_experiment(n.text(), "Mine").is_ok());
    // A model whose every experiment is unreadable lists none, without an error.
    for name in ["Mine", "Old"] {
        let idx = n.experiment_index(name).unwrap();
        n.delete_experiment(idx).unwrap();
    }
    assert!(
        crate::experiments::list(&model, n.text())
            .unwrap()
            .is_empty()
    );
}

#[test]
fn an_assignment_is_made_opened_shown_and_locks_its_settings_on_the_interface() {
    let dir = tempfile::tempdir().unwrap();
    let model = dir.path().join("Patch Choice.nlogox");
    std::fs::write(&model, MODEL).unwrap();
    save_preset(&model, &preset()).unwrap();
    let lga = dir.path().join("handout").join("Patch Choice.lga");
    let spec = PackageSpec {
        title: "Patch choice".into(),
        instructions: "Do part A.".into(),
        parts: vec!["Part A".into()],
        author: String::new(),
        credit: "Model by the instructor".into(),
        files: vec![],
        students_change_logos_settings: false,
        assistant_off: false,
        runs: Vec::new(),
    };
    let m = make_assignment(&model, &spec, &lga).unwrap();
    assert_eq!(m.parts, ["Part A"]);
    // The instructor's own model isn't an assignment's.
    assert!(assignment_view(&model, MODEL).is_none());
    assert_eq!(assignment_locks(&model, None)["locked"], json!([]));

    let opened = open_assignment(&lga).unwrap();
    let student = PathBuf::from(opened["model"].as_str().unwrap());
    let view = assignment_view(&student, MODEL).unwrap();
    assert_eq!(view["title"], "Patch choice");
    assert_eq!(view["modelUnchanged"], true);
    assert_eq!(view["parts"][0]["part"], "Part A");
    assert_eq!(view["parts"][0]["preset"], true);
    assert_eq!(view["parts"][0]["experiment"], Json::Null);
    let locks = assignment_locks(&student, None);
    assert_eq!(locks["locked"][0]["name"], "foragers");
    assert_eq!(locks["locked"][0]["value"], "5");

    // An experiment made from the part shows in the view.
    let mut n = logos_nlogox::Nlogox::parse(MODEL.to_owned()).unwrap();
    classroom::add_one_factor(&mut n, &preset().sweep("Part A").unwrap()).unwrap();
    let mut f = SettingsFile::load(&student);
    let mut s = f.get("Part A");
    s.preset = Some("Part A".into());
    f.set("Part A", &s);
    save_file(&student, &f).unwrap();
    let view = assignment_view(&student, n.text()).unwrap();
    assert_eq!(view["parts"][0]["experiment"], "Part A");
    assert_eq!(view["parts"][0]["results"], Json::Null);

    // Unlocking on the Interface tab is recorded, and the runs' record lists it.
    unlock_on_interface(&student, "foragers").unwrap();
    assert_eq!(
        assignment_locks(&student, None)["unlocked"][0]["name"],
        "foragers"
    );
    let record = assignment_record(&student, n.text(), "Part A").unwrap();
    assert!(record.deviations.is_empty());
    let lines = record.lines();
    assert!(lines[0].starts_with("These settings deviated"), "{lines:?}");
    assert!(
        lines[1].starts_with("foragers: unlocked on the Interface tab"),
        "{lines:?}"
    );
    assert!(unlock_on_interface(&model, "foragers").is_err());

    // A submission needs finished runs.
    let none = std::collections::HashMap::new();
    let err = submit(
        &student,
        n.text(),
        "Ada",
        &dir.path().join("s.lgs"),
        &none,
        None,
        0,
    )
    .unwrap_err();
    assert!(
        err.message
            .contains("No part has finished runs yet (Part A)"),
        "{}",
        err.message
    );
    assert!(
        submit(
            &student,
            n.text(),
            " ",
            &dir.path().join("s.lgs"),
            &none,
            None,
            0
        )
        .is_err()
    );
    assert!(
        submit(
            &model,
            n.text(),
            "Ada",
            &dir.path().join("s.lgs"),
            &none,
            None,
            0
        )
        .is_err()
    );
}

use super::*;

const MODEL: &str = "<?xml version=\"1.0\" encoding=\"utf-8\"?>\n<model version=\"NetLogo 7.0.4\" snapToGrid=\"true\">\n  <code><![CDATA[__includes [ \"lib.nls\" ]\nto setup end\nto go end]]></code>\n  <widgets>\n  </widgets>\n  <info></info>\n</model>\n";

fn instructor_folder() -> (tempfile::TempDir, PathBuf) {
    let dir = tempfile::tempdir().unwrap();
    let model = dir.path().join("Patch Choice.nlogox");
    std::fs::write(&model, MODEL).unwrap();
    std::fs::write(dir.path().join("lib.nls"), "to helper end\n").unwrap();
    std::fs::write(dir.path().join("data.csv"), "a,b\n1,2\n").unwrap();
    let mut doc: DocumentMut = "format = 1\n\n[experiments.mine]\nworkers = 2\n\n[experiments.mine.notes]\nhypothesis = \"the instructor's own\"\n"
        .parse()
        .unwrap();
    for name in ["Part A", "Part B", "Draft"] {
        Preset {
            name: name.into(),
            parameters: vec![crate::classroom::PresetParameter {
                name: "patch-yield".into(),
                values: vec!["2".into(), "10".into()],
                ..Default::default()
            }],
            metrics: vec!["count turtles".into()],
            repetitions: 2,
            ..Preset::default()
        }
        .to_doc(&mut doc);
    }
    std::fs::write(
        dir.path().join("Patch Choice.experiments.toml"),
        doc.to_string(),
    )
    .unwrap();
    std::fs::write(
        dir.path().join("logos.toml"),
        "[project]\nmodel = \"Patch Choice.nlogox\"\n\n[data.access]\ngrants = [\"C:/Users/me\"]\n\n[python]\ninterpreter = \"C:/Python/python.exe\"\n",
    )
    .unwrap();
    (dir, model)
}

#[test]
fn the_models_data_folder_and_notices_go_in_without_being_typed() {
    let (dir, model) = instructor_folder();
    let data = dir.path().join("data/relief");
    std::fs::create_dir_all(&data).unwrap();
    std::fs::write(
        data.join("relief.asc"),
        "ncols 1
",
    )
    .unwrap();
    std::fs::write(
        data.join("relief.dictionary.toml"),
        "[source]
",
    )
    .unwrap();
    std::fs::write(
        dir.path().join("ATTRIBUTION.md"),
        "notice
",
    )
    .unwrap();
    let spec = PackageSpec {
        title: "T".into(),
        parts: vec!["Part A".into()],
        ..PackageSpec::default()
    };
    let out = dir.path().join("out.lga");
    let m = make_package(&model, &spec, "test", &out).unwrap();
    for f in [
        "data/relief/relief.asc",
        "data/relief/relief.dictionary.toml",
        "ATTRIBUTION.md",
        "logos.toml",
    ] {
        assert!(
            m.files.iter().any(|x| x == f),
            "{f} missing from {:?}",
            m.files
        );
    }
}

#[test]
fn letting_students_change_logos_settings_is_off_unless_the_package_says_so() {
    let m = Manifest {
        model: "m.nlogox".into(),
        ..Manifest::default()
    };
    let text = m.to_toml();
    assert!(!text.contains("students_change_logos_settings"));
    assert!(
        !Manifest::from_toml(&text)
            .unwrap()
            .students_change_logos_settings
    );
    let on = Manifest {
        students_change_logos_settings: true,
        ..m
    };
    assert!(
        Manifest::from_toml(&on.to_toml())
            .unwrap()
            .students_change_logos_settings
    );
}

#[test]
fn the_assistant_is_on_unless_the_package_turns_it_off_and_the_submission_says_so() {
    let m = Manifest {
        model: "m.nlogox".into(),
        ..Manifest::default()
    };
    let text = m.to_toml();
    assert!(!text.contains("assistant_off"));
    assert!(!Manifest::from_toml(&text).unwrap().assistant_off);
    let off = Manifest {
        assistant_off: true,
        ..m
    };
    assert!(off.to_toml().contains("assistant_off = true"));
    // Who made it, apart from the model's credit.
    let by = Manifest {
        author: "Instructor, ABC 101".into(),
        credit: "Model: A. Modeler.".into(),
        ..off.clone()
    };
    let back = Manifest::from_toml(&by.to_toml()).unwrap();
    assert_eq!(
        (back.author.as_str(), back.credit.as_str()),
        ("Instructor, ABC 101", "Model: A. Modeler.")
    );
    assert!(Manifest::from_toml(&off.to_toml()).unwrap().assistant_off);

    // The submission records it, with the chats found.
    let s = SubmissionManifest {
        student: "Ada".into(),
        assistant_off: true,
        assistant_chats: 2,
        ..SubmissionManifest::default()
    };
    let back = SubmissionManifest::from_toml(&s.to_toml()).unwrap();
    assert!(back.assistant_off);
    assert_eq!(back.assistant_chats, 2);
    let plain = SubmissionManifest {
        student: "Ada".into(),
        ..SubmissionManifest::default()
    };
    assert!(!plain.to_toml().contains("assistant"));
}

/// Recorded runs go whole (every file of each folder named, under reference/ or runs/), and nothing outside those folders.
#[test]
fn a_package_carries_the_recorded_runs_named() {
    let (dir, model) = instructor_folder();
    let d = dir.path();
    for (rel, text) in [
        ("reference/usual/recording.json", "{}"),
        ("reference/usual/grids/kind.asc", "ncols 1"),
        ("runs/dry/run.toml", "name = \"Dry\""),
        ("runs/dry/frames/kind.txt", "0"),
        ("runs/wet/run.toml", "name = \"Wet\""),
    ] {
        let f = d.join(rel);
        std::fs::create_dir_all(f.parent().unwrap()).unwrap();
        std::fs::write(f, text).unwrap();
    }
    let spec = PackageSpec {
        title: "Patch choice".into(),
        parts: vec!["Part A".into()],
        runs: vec!["reference/usual".into(), "runs/dry/".into()],
        ..PackageSpec::default()
    };
    let out = d.join("out").join("Runs.lga");
    let m = make_package(&model, &spec, "Logos 0.0.0", &out).unwrap();
    let files = read_zip(&out).unwrap();
    for f in [
        "reference/usual/recording.json",
        "reference/usual/grids/kind.asc",
        "runs/dry/run.toml",
        "runs/dry/frames/kind.txt",
    ] {
        assert!(files.contains_key(f), "{f}: {:?}", files.keys());
        assert!(m.files.iter().any(|x| x == f));
    }
    assert!(!files.keys().any(|f| f.starts_with("runs/wet")));
    let u = open_package(&out).unwrap();
    assert!(u.folder.join("runs/dry/frames/kind.txt").is_file());
    for bad in [
        "runs",
        "../runs/dry",
        "data.csv",
        "runs/../reference/usual",
        "/tmp",
        "runs/missing",
    ] {
        let spec = PackageSpec {
            runs: vec![bad.into()],
            ..spec.clone()
        };
        assert!(
            make_package(&model, &spec, "Logos 0.0.0", &out).is_err(),
            "{bad}"
        );
    }
}

#[test]
fn the_answer_key_stays_with_the_instructor() {
    let (dir, model) = instructor_folder();
    let path = dir.path().join("Patch Choice.experiments.toml");
    let mut doc: DocumentMut = std::fs::read_to_string(&path).unwrap().parse().unwrap();
    let mut p = Preset::get(&doc, "Part A").unwrap();
    p.questions = vec!["How many turtles?".into()];
    p.keys = vec![crate::classroom::AnswerKey {
        question: "How many turtles?".into(),
        expected: "42".into(),
        tolerance: Some(3.0),
        percent: false,
    }];
    p.to_doc(&mut doc);
    std::fs::write(&path, doc.to_string()).unwrap();
    let out = dir.path().join("out").join("Patch Choice.lga");
    let spec = PackageSpec {
        title: "Patch choice".into(),
        parts: vec!["Part A".into()],
        ..PackageSpec::default()
    };
    make_package(&model, &spec, "Logos 0.0.0", &out).unwrap();
    let files = read_zip(&out).unwrap();
    let settings = String::from_utf8(files["Patch Choice.experiments.toml"].clone()).unwrap();
    assert!(settings.contains("How many turtles?"), "{settings}");
    assert!(
        !settings.contains("keys") && !settings.contains("42"),
        "{settings}"
    );
    // The instructor's own file keeps it.
    let mine: DocumentMut = std::fs::read_to_string(&path).unwrap().parse().unwrap();
    assert_eq!(Preset::get(&mine, "Part A").unwrap().keys.len(), 1);
}

/// Whatever the instructor puts in the package's file list, the
/// unpacked `.lga` holds no answer key (the canary), not under `keys` and not under `expected`.
#[test]
fn no_answer_key_is_in_any_file_of_a_package() {
    const CANARY: &str = "CANARY-6e41d0b9";
    let (dir, model) = instructor_folder();
    let path = dir.path().join("Patch Choice.experiments.toml");
    let mut doc: DocumentMut = std::fs::read_to_string(&path).unwrap().parse().unwrap();
    let mut p = Preset::get(&doc, "Part A").unwrap();
    p.questions = vec!["How many turtles?".into()];
    p.keys = vec![crate::classroom::AnswerKey {
        question: "How many turtles?".into(),
        expected: CANARY.into(),
        tolerance: None,
        percent: false,
    }];
    p.to_doc(&mut doc);
    std::fs::write(&path, doc.to_string()).unwrap();
    // The instructor names the settings file among the extra files: it must not replace the parts' presets.
    let spec = PackageSpec {
        title: "Patch choice".into(),
        parts: vec!["Part A".into()],
        files: vec!["Patch Choice.experiments.toml".into()],
        ..PackageSpec::default()
    };
    let out = dir.path().join("out").join("Patch Choice.lga");
    make_package(&model, &spec, "Logos 0.0.0", &out).unwrap();
    for (name, bytes) in read_zip(&out).unwrap() {
        let text = String::from_utf8_lossy(&bytes);
        assert!(!text.contains(CANARY), "{name} holds the canary");
        if name.ends_with(".toml") {
            assert!(
                !text.contains("expected") && !text.contains("keys"),
                "{name}: {text}"
            );
        }
    }
    // The writer itself refuses to put a keyed settings file in any zip, for any caller.
    let mut files = BTreeMap::new();
    files.insert(
        "x.experiments.toml".to_owned(),
        std::fs::read(&path).unwrap(),
    );
    let zip = dir.path().join("out").join("guard.zip");
    write_zip(&zip, &files).unwrap();
    let back = read_zip(&zip).unwrap();
    assert!(!String::from_utf8_lossy(&back["x.experiments.toml"]).contains(CANARY));
    files.insert(
        "y.experiments.toml".to_owned(),
        b"[presets.A
keys = ["
            .to_vec(),
    );
    assert!(write_zip(&dir.path().join("out").join("bad.zip"), &files).is_err());
    assert!(!dir.path().join("out").join("bad.zip").exists());
}

#[test]
fn a_package_carries_the_model_its_parts_and_nothing_that_grants_access() {
    let (dir, model) = instructor_folder();
    let out = dir.path().join("out").join("Patch Choice.lga");
    let spec = PackageSpec {
        title: "Patch choice".into(),
        instructions: "Do part A, then part B.".into(),
        parts: vec!["Part B".into(), "Part A".into()],
        author: String::new(),
        credit: String::new(),
        files: vec!["data.csv".into()],
        students_change_logos_settings: false,
        assistant_off: false,
        runs: Vec::new(),
    };
    let m = make_package(&model, &spec, "Logos 0.0.0", &out).unwrap();
    assert_eq!(m.parts, ["Part B", "Part A"]);
    assert_eq!(m.model_sha256, sha256_hex(MODEL.as_bytes()));
    let files = read_zip(&out).unwrap();
    let names: Vec<&str> = files.keys().map(String::as_str).collect();
    assert_eq!(
        names,
        [
            "Patch Choice.experiments.toml",
            "Patch Choice.nlogox",
            "assignment.toml",
            "data.csv",
            "lib.nls",
            "logos.toml"
        ]
    );
    let settings = String::from_utf8(files["Patch Choice.experiments.toml"].clone()).unwrap();
    assert!(settings.contains("[presets.\"Part A\"]") && settings.contains("[presets.\"Part B\"]"));
    assert!(
        !settings.contains("Draft") && !settings.contains("instructor's own"),
        "{settings}"
    );
    let project = String::from_utf8(files["logos.toml"].clone()).unwrap();
    assert!(
        !project.contains("access") && !project.contains("python"),
        "{project}"
    );
    assert!(project.contains("model = \"Patch Choice.nlogox\""));

    // A preset that doesn't exist, or a file outside the folder, is refused.
    let mut bad = spec.clone();
    bad.parts.push("Part C".into());
    assert!(make_package(&model, &bad, "", &out).is_err());
    let mut bad = spec.clone();
    bad.files = vec!["../secret.txt".into()];
    assert!(make_package(&model, &bad, "", &out).is_err());

    // Opening unpacks it beside the file; opening again finds the same folder.
    let u = open_package(&out).unwrap();
    assert_eq!(u.folder, dir.path().join("out").join("Patch Choice"));
    assert!(!u.reopened);
    assert_eq!(std::fs::read_to_string(&u.model).unwrap(), MODEL);
    assert_eq!(Manifest::beside(&u.model), Some(m.clone()));
    let again = open_package(&out).unwrap();
    assert!(again.reopened);
    assert_eq!(again.folder, u.folder);
    // A different folder of that name is left alone.
    std::fs::remove_file(u.folder.join(ASSIGNMENT_FILE)).unwrap();
    let other = open_package(&out).unwrap();
    assert_eq!(other.folder, dir.path().join("out").join("Patch Choice 2"));
}

#[test]
fn a_parts_experiment_leaves_the_model_s_core_hash_as_it_was() {
    let mut n = logos_nlogox::Nlogox::parse(MODEL.to_owned()).unwrap();
    let before = model_core_sha256(MODEL);
    let preset = Preset {
        name: "A".into(),
        parameters: vec![crate::classroom::PresetParameter {
            name: "x".into(),
            values: vec!["1".into()],
            ..Default::default()
        }],
        metrics: vec!["ticks".into()],
        ..Preset::default()
    };
    crate::classroom::add_one_factor(&mut n, &preset.sweep("A").unwrap()).unwrap();
    assert_ne!(
        sha256_hex(n.text().as_bytes()),
        sha256_hex(MODEL.as_bytes())
    );
    assert_eq!(model_core_sha256(n.text()), before);
    crate::classroom::add_one_factor(&mut n, &preset.sweep("B").unwrap()).unwrap();
    assert_eq!(model_core_sha256(n.text()), before);
    // A change to the code shows.
    let edited = n.text().replace("to go end", "to go tick end");
    assert_ne!(model_core_sha256(&edited), before);
}

#[test]
fn a_package_with_a_changed_model_or_a_file_outside_itself_is_refused() {
    let dir = tempfile::tempdir().unwrap();
    let manifest = Manifest {
        title: "T".into(),
        model: "m.nlogox".into(),
        model_sha256: sha256_hex(b"original"),
        parts: vec!["A".into()],
        ..Manifest::default()
    };
    let mut files = BTreeMap::new();
    files.insert(ASSIGNMENT_FILE.to_owned(), manifest.to_toml().into_bytes());
    files.insert("m.nlogox".to_owned(), b"edited".to_vec());
    let lga = dir.path().join("t.lga");
    write_zip(&lga, &files).unwrap();
    let err = open_package(&lga).unwrap_err();
    assert!(err.contains("SHA-256 differs"), "{err}");
    assert!(!inside("../x") && !inside("/x") && !inside("a\\b") && inside("data/x.csv"));
}

#[test]
fn the_worked_example_makes_a_package_of_its_three_parts() {
    let src =
        Path::new(env!("CARGO_MANIFEST_DIR")).join("../../examples/classroom/Wolf Sheep Predation");
    let dir = tempfile::tempdir().unwrap();
    for f in [
        "Wolf Sheep Predation.nlogox",
        "Wolf Sheep Predation.experiments.toml",
    ] {
        std::fs::copy(src.join(f), dir.path().join(f)).unwrap();
    }
    let model = dir.path().join("Wolf Sheep Predation.nlogox");
    let spec = PackageSpec {
        title: "Wolf Sheep Predation".into(),
        parts: vec!["Part A".into(), "Part B".into(), "Part C".into()],
        ..PackageSpec::default()
    };
    let lga = dir.path().join("Wolf Sheep Predation.lga");
    make_package(&model, &spec, "Logos test", &lga).unwrap();
    let u = open_package(&lga).unwrap();
    let settings: DocumentMut =
        std::fs::read_to_string(u.folder.join("Wolf Sheep Predation.experiments.toml"))
            .unwrap()
            .parse()
            .unwrap();
    for part in ["Part A", "Part B"] {
        let p = Preset::get(&settings, part).unwrap();
        assert_eq!(p.repetitions, 4);
        assert_eq!(p.stop_tick, 500);
        assert_eq!(p.locked.len(), 8, "{part}");
        assert_eq!(p.questions.len(), 3, "{part}");
        // Every locked or varied name is a global of the model's interface.
        let model_text = std::fs::read_to_string(&u.model).unwrap();
        for name in p
            .locked
            .iter()
            .map(|l| &l.name)
            .chain(p.parameters.iter().map(|q| &q.name))
        {
            assert!(
                model_text.contains(&format!("variable=\"{name}\"")),
                "{part}: {name}"
            );
        }
        let sweep = p.sweep(part).unwrap();
        assert_eq!(sweep.values.len(), 4);
    }
    // Part C is an observation part: two moments, the same locks, nothing varied.
    let c = Preset::get(&settings, "Part C").unwrap();
    assert_eq!(c.kind, crate::classroom::PartKind::Observe);
    assert_eq!(
        c.snapshots
            .iter()
            .map(|x| x.name.as_str())
            .collect::<Vec<_>>(),
        ["At tick 100", "When the wolves peak"]
    );
    assert!(c.parameters.is_empty());
    let model_text = std::fs::read_to_string(&u.model).unwrap();
    for l in &c.locked {
        assert!(
            model_text.contains(&format!("variable=\"{}\"", l.name)),
            "{}",
            l.name
        );
    }
    // The example's own package reads, with its three parts (read in place, not unpacked).
    let shipped = read_zip(&src.join("Wolf Sheep Predation.lga")).unwrap();
    let m = Manifest::from_toml(&String::from_utf8_lossy(&shipped[ASSIGNMENT_FILE])).unwrap();
    assert_eq!(m.parts, ["Part A", "Part B", "Part C"]);
}

#[test]
fn an_assignment_of_format_1_still_opens() {
    let m = Manifest {
        title: "Patch choice".into(),
        model: "patch_choice.nlogox".into(),
        parts: vec!["Part A (move-dist)".into()],
        ..Manifest::default()
    };
    let text = m.to_toml();
    assert!(text.contains("format = 2"));
    let old = Manifest::from_toml(&text.replace("format = 2", "format = 1")).unwrap();
    assert_eq!(old.parts, ["Part A (move-dist)"]);
    assert!(Manifest::from_toml(&text.replace("format = 2", "format = 3")).is_err());
}

#[test]
fn a_submission_is_checked_against_the_assignments_model() {
    let manifest = SubmissionManifest {
        student: "Ada".into(),
        submitted: "2026-11-01T20:00:00-07:00".into(),
        made_with: "Logos 0.0.0".into(),
        assignment: "Patch choice".into(),
        model_sha256: "abc".into(),
        parts: vec![SubmittedPart {
            part: "Part A".into(),
            experiment: "Part A".into(),
            results: "results/Part A".into(),
            runs: 2,
            chosen: Some("move-dist".into()),
        }],
        assistant_off: false,
        assistant_chats: 0,
    };
    assert_eq!(
        SubmissionManifest::from_toml(&manifest.to_toml()).unwrap(),
        manifest
    );
    // Format 1 (parts without choices) still reads; a later format doesn't.
    let text = manifest.to_toml();
    assert!(text.contains("format = 2"));
    let old = SubmissionManifest::from_toml(&text.replace("format = 2", "format = 1")).unwrap();
    assert_eq!(old.parts[0].part, "Part A");
    assert!(SubmissionManifest::from_toml(&text.replace("format = 2", "format = 3")).is_err());
    let run = |n: u64, hash: &str| {
        serde_json::to_vec(&serde_json::json!({
            "record": { "runNumber": n, "provenance": { "files": [ { "path": "m.nlogox", "role": "model", "sha256": hash } ] } },
            "result": {}
        }))
        .unwrap()
    };
    let mut files = BTreeMap::new();
    files.insert(SUBMISSION_FILE.to_owned(), manifest.to_toml().into_bytes());
    files.insert("results/Part A/runs/000001.json".to_owned(), run(1, "abc"));
    files.insert(
        "results/Part A/runs/000002.json".to_owned(),
        run(2, "edited"),
    );
    files.insert(
        "results/Part A/assignment.json".to_owned(),
        serde_json::to_vec(&crate::classroom::AssignmentRecord {
            preset: "Part A".into(),
            deviations: vec![],
            ..Default::default()
        })
        .unwrap(),
    );
    files.insert("Part A report.html".to_owned(), b"<html></html>".to_vec());
    let c = check_submission(&files, "abc", "").unwrap();
    assert!(c.same_assignment);
    assert_eq!(c.parts[0].runs, 2);
    assert_eq!(c.parts[0].unmodified_runs, 1);
    assert_eq!(c.parts[0].other_model_runs, [2]);
    assert_eq!(
        c.parts[0].deviations,
        ["No settings deviated from the assignment (preset Part A)."]
    );
    assert_eq!(c.reports, ["Part A report.html"]);
    assert!(
        !check_submission(&files, "other", "")
            .unwrap()
            .same_assignment
    );
    // A part's record with the model's hash without experiments counts every run of it,
    // though the experiment the part added changed the file's hash.
    files.insert(
        "results/Part A/assignment.json".to_owned(),
        serde_json::to_vec(&crate::classroom::AssignmentRecord {
            preset: "Part A".into(),
            model_core_sha256: Some("core".into()),
            ..Default::default()
        })
        .unwrap(),
    );
    let c = check_submission(&files, "abc", "core").unwrap();
    assert_eq!(c.parts[0].unmodified_runs, 2);
    assert!(c.parts[0].other_model_runs.is_empty());
    let c = check_submission(&files, "abc", "edited core").unwrap();
    assert_eq!(c.parts[0].other_model_runs, [2]);
}

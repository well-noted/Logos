//! `logos export` writes the `.nlogox` and the files the model needs beside it.

use std::process::Command;

const MODEL: &str = "<?xml version=\"1.0\" encoding=\"utf-8\"?>\n<model version=\"NetLogo 7.0.4\" snapToGrid=\"true\">\n  <code><![CDATA[__includes [ \"logos-time.nls\" ]\nto go\n  tick\nend\n]]></code>\n  <widgets>\n  </widgets>\n  <info></info>\n  <turtleShapes></turtleShapes>\n  <linkShapes></linkShapes>\n</model>\n";

fn logos(args: &[&str]) -> (bool, String, String) {
    let out = Command::new(env!("CARGO_BIN_EXE_logos"))
        .args(args)
        .output()
        .unwrap();
    (
        out.status.success(),
        String::from_utf8_lossy(&out.stdout).into_owned(),
        String::from_utf8_lossy(&out.stderr).into_owned(),
    )
}

#[test]
fn export_writes_the_model_and_logos_time_nls() {
    let dir = tempfile::tempdir().unwrap();
    let model = dir.path().join("m.nlogox");
    std::fs::write(&model, MODEL).unwrap();
    let out = dir.path().join("out").join("m.nlogox");
    let (m, o) = (model.to_str().unwrap(), out.to_str().unwrap());

    let (ok, stdout, stderr) = logos(&["export", m, o, "--dry-run", "--no-compile"]);
    assert!(ok, "{stderr}");
    assert!(stdout.contains("translated: Continuous time"), "{stdout}");
    assert!(!out.exists());

    let (ok, stdout, stderr) = logos(&["export", m, o, "--no-compile"]);
    assert!(ok, "{stderr}");
    assert!(stdout.contains("wrote"), "{stdout}");
    assert!(
        std::fs::read_to_string(&out)
            .unwrap()
            .contains("__includes [ \"logos-time.nls\" ]")
    );
    let shim = std::fs::read_to_string(dir.path().join("out").join("logos-time.nls")).unwrap();
    assert!(shim.contains("to schedule-at"), "{shim}");

    // A file with other content is not replaced without --force.
    std::fs::write(&out, "mine").unwrap();
    let (ok, _, stderr) = logos(&["export", m, o, "--no-compile"]);
    assert!(!ok);
    assert!(stderr.contains("--force"), "{stderr}");
    assert_eq!(std::fs::read_to_string(&out).unwrap(), "mine");
    let (ok, _, stderr) = logos(&["export", m, o, "--force", "--no-compile"]);
    assert!(ok, "{stderr}");
}

#[test]
fn import_restores_what_export_carried() {
    let dir = tempfile::tempdir().unwrap();
    let model = dir.path().join("m.nlogox");
    std::fs::write(&model, MODEL).unwrap();
    std::fs::write(
        dir.path().join("logos.toml"),
        "[project]\nmodel = \"m.nlogox\"\n",
    )
    .unwrap();
    std::fs::write(
        dir.path().join("m.flow.json"),
        "{ \"format\": \"logos-flow\", \"version\": 1 }\n",
    )
    .unwrap();
    let out = dir.path().join("out").join("n.nlogox");
    let (m, o) = (model.to_str().unwrap(), out.to_str().unwrap());
    let (ok, stdout, stderr) = logos(&["export", m, o, "--no-compile"]);
    assert!(ok, "{stderr}");
    assert!(stdout.contains("carried: In the Logos block"), "{stdout}");
    assert!(stdout.contains("NetLogo: not compiled"), "{stdout}");
    assert!(!dir.path().join("out").join("n.flow.json").exists());

    let (ok, stdout, stderr) = logos(&["import", o, "--dry-run"]);
    assert!(ok, "{stderr}");
    assert!(stdout.contains("n.flow.json: restored"), "{stdout}");
    assert!(!dir.path().join("out").join("n.flow.json").exists());

    let (ok, stdout, stderr) = logos(&["import", o]);
    assert!(ok, "{stderr}");
    assert!(stdout.contains("wrote"), "{stdout}");
    let toml = std::fs::read_to_string(dir.path().join("out").join("logos.toml")).unwrap();
    assert!(toml.contains("model = \"n.nlogox\""), "{toml}");
    assert!(dir.path().join("out").join("n.flow.json").is_file());
    let text = std::fs::read_to_string(&out).unwrap();
    assert!(!text.contains("@logos:block"), "{text}");
    // The same code; the code element may be written escaped rather than as CDATA.
    let code = |t: &str| logos_nlogox::Nlogox::parse(t).unwrap().code().unwrap();
    assert_eq!(code(&text), code(MODEL), "the code comes back as it was");

    let (ok, stdout, _) = logos(&["import", o]);
    assert!(ok);
    assert!(stdout.contains("Nothing to restore"), "{stdout}");
}

/// From the model's own folder a bare file name has an empty parent; `data/` still travels.
#[test]
fn export_of_a_bare_file_name_copies_the_data() {
    let dir = tempfile::tempdir().unwrap();
    let from = dir.path().join("from");
    std::fs::create_dir_all(from.join("data")).unwrap();
    std::fs::write(from.join("m.nlogox"), MODEL).unwrap();
    std::fs::write(from.join("data/a.csv"), "x\n1\n").unwrap();
    for (model, out) in [("m.nlogox", "bare"), ("./m.nlogox", "dotted")] {
        let to = dir.path().join(out);
        let target = to.join("m.nlogox");
        let run = Command::new(env!("CARGO_BIN_EXE_logos"))
            .args(["export", model, target.to_str().unwrap(), "--no-compile"])
            .current_dir(&from)
            .output()
            .unwrap();
        assert!(
            run.status.success(),
            "{}",
            String::from_utf8_lossy(&run.stderr)
        );
        assert!(to.join("data/a.csv").is_file(), "{model}");
    }
}

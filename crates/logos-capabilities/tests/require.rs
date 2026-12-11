//! Kept and named: a model that uses NetLogo's LLM extension, which NetLogo 7.0.4
//! doesn't ship but its Extensions Manager installs, is exported with its code as it is, and
//! the report says what NetLogo needs to run it.

#![cfg(feature = "llm-and-publishing")]

use std::path::Path;

use logos_capabilities::export::export_nlogox;
use logos_nlogox::Nlogox;

fn read(p: &Path) -> Option<String> {
    std::fs::read_to_string(p).ok()
}

fn model_text(code: &str) -> String {
    format!(
        "<?xml version=\"1.0\" encoding=\"utf-8\"?>\n<model version=\"NetLogo 7.0.4\" snapToGrid=\"true\">\n  <code><![CDATA[{code}]]></code>\n  <widgets>\n  </widgets>\n  <info></info>\n  <turtleShapes></turtleShapes>\n  <linkShapes></linkShapes>\n</model>\n"
    )
}

const CODE: &str = "extensions [ llm ]\nturtles-own [ plan ]\n\n\
    to setup\n  clear-all\n  llm:load-config \"config.txt\"\n  create-turtles 3\n  reset-ticks\nend\n\n\
    to go\n  ask turtles [ set plan llm:choose \"Rest or move?\" [\"rest\" \"move\"] ]\n  tick\nend\n";

#[test]
fn the_llm_extension_is_kept_and_named() {
    let dir = tempfile::tempdir().unwrap();
    let model = dir.path().join("agents.nlogox");
    std::fs::write(&model, model_text(CODE)).unwrap();

    let exported = export_nlogox(&model, &read).unwrap();
    let r = &exported.report;
    assert_eq!(r.features, ["llm-extension"]);
    assert!(r.disabled_features.is_empty(), "{:?}", r.disabled_features);
    let note = r
        .carried_features
        .iter()
        .find(|n| n.contains("llm extension"))
        .expect("a note on the llm extension");
    assert!(
        note.contains("NetLogo's LLM extension 1.1.0, installed from NetLogo's Extensions Manager"),
        "{note}"
    );
    assert!(
        r.summary.contains("once it has the extensions"),
        "{}",
        r.summary
    );
    // NetLogo sees the code as it was: only the Logos block's comments are added.
    let code = Nlogox::parse(exported.nlogox).unwrap().code().unwrap();
    let seen: Vec<&str> = code
        .lines()
        .filter(|l| !l.trim_start().starts_with(';'))
        .collect();
    let before: Vec<&str> = CODE.lines().collect();
    assert_eq!(seen[..before.len()], before[..]);
    assert!(seen[before.len()..].iter().all(|l| l.trim().is_empty()));
}

#[test]
fn a_model_without_it_has_no_note() {
    let dir = tempfile::tempdir().unwrap();
    let model = dir.path().join("plain.nlogox");
    std::fs::write(&model, model_text("to setup\n  clear-all\nend\n")).unwrap();
    let exported = export_nlogox(&model, &read).unwrap();
    assert!(exported.report.features.is_empty());
    assert!(
        exported
            .report
            .carried_features
            .iter()
            .all(|n| !n.contains("llm"))
    );
}

#[test]
fn logos_embedding_primitives_are_named_as_not_in_netlogos_extension() {
    let dir = tempfile::tempdir().unwrap();
    let model = dir.path().join("embed.nlogox");
    let code =
        "extensions [ llm ]\nto go\n  let v llm:embed \"grass\"\n  show llm:nearest v [v] 1\nend\n";
    std::fs::write(&model, model_text(code)).unwrap();
    let exported = export_nlogox(&model, &read).unwrap();
    let note = exported
        .report
        .carried_features
        .iter()
        .find(|n| n.contains("Logos's own additions"))
        .expect("a note on the embedding primitives");
    assert!(
        note.contains("llm:embed")
            && note.contains("llm:nearest")
            && !note.contains("llm:embed-all"),
        "{note}"
    );
    assert!(note.contains("NetLogo will not compile them"), "{note}");
    // A model that uses only NetLogo's own primitives gets no such note.
    std::fs::write(&model, model_text(CODE)).unwrap();
    let exported = export_nlogox(&model, &read).unwrap();
    assert!(
        !exported
            .report
            .carried_features
            .iter()
            .any(|n| n.contains("Logos's own additions"))
    );
}

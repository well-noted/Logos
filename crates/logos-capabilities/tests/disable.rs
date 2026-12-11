//! Disable and restore: code NetLogo can't run (the `fetch`
//! extension, which NetLogo 7.0.4 doesn't ship) is held in `@logos:disabled` comments with a
//! stand-in in the export, in the model and in its included files, and comes back on import;
//! a disabled block edited after the export is left as it is.

use std::path::Path;

use logos_capabilities::export::{export_nlogox, write_export};
use logos_nlogox::Nlogox;
use logos_project::carry::{RestoreState, plan_import, write_restored};

fn read(p: &Path) -> Option<String> {
    std::fs::read_to_string(p).ok()
}

fn model_text(code: &str) -> String {
    format!(
        "<?xml version=\"1.0\" encoding=\"utf-8\"?>\n<model version=\"NetLogo 7.0.4\" snapToGrid=\"true\">\n  <code><![CDATA[{code}]]></code>\n  <widgets>\n  </widgets>\n  <info></info>\n  <turtleShapes></turtleShapes>\n  <linkShapes></linkShapes>\n</model>\n"
    )
}

fn code_of(model: &Path) -> String {
    Nlogox::parse(read(model).unwrap()).unwrap().code().unwrap()
}

const CODE: &str = "extensions [ csv fetch ]\n__includes [ \"web.nls\" ]\nglobals [ page ]\n\n\
    to setup\n  clear-all\n  reset-ticks\nend\n\n\
    to-report remote-text [ address ]\n  report fetch:url address\nend\n\n\
    to go\n  tick\nend\n";
const WEB: &str =
    "to fetch-later [ address ]\n  fetch:url-async address [ t -> set page t ]\nend\n";

/// What NetLogo compiles: the lines outside comments.
fn netlogo_sees(code: &str) -> Vec<&str> {
    code.lines()
        .filter(|l| !l.trim_start().starts_with(';'))
        .collect()
}

#[test]
fn fetch_is_disabled_in_the_export_and_comes_back() {
    let dir = tempfile::tempdir().unwrap();
    let model = dir.path().join("web.nlogox");
    std::fs::write(&model, model_text(CODE)).unwrap();
    std::fs::write(dir.path().join("web.nls"), WEB).unwrap();

    let exported = export_nlogox(&model, &read).unwrap();
    let r = &exported.report;
    assert_eq!(r.features, ["included-code", "fetch"]);
    assert_eq!(r.disabled_features.len(), 2, "{:?}", r.disabled_features);
    assert!(
        r.disabled_features[0]
            .starts_with("In web.nls: fetch-later, which use the fetch extension"),
        "{:?}",
        r.disabled_features
    );
    assert!(
        r.disabled_features[1]
            .starts_with("In the model's code: the extensions entry, remote-text,"),
        "{:?}",
        r.disabled_features
    );
    let other = tempfile::tempdir().unwrap();
    let out = other.path().join("web.nlogox");
    write_export(&exported, &out, false).unwrap();
    let code = code_of(&out);
    let web = read(&other.path().join("web.nls")).unwrap();
    for text in [&code, &web] {
        assert!(
            text.contains("; --- @logos:disabled fetch ---\n; sha256 "),
            "{text}"
        );
        assert!(
            !netlogo_sees(text).iter().any(|l| l.contains("fetch:")),
            "NetLogo would see fetch: {text}"
        );
    }
    assert!(
        netlogo_sees(&code).contains(&"extensions [ csv ]"),
        "{code}"
    );
    assert!(
        netlogo_sees(&code).contains(&"to-report remote-text [ address ]"),
        "the stand-in keeps the procedure for its callers: {code}"
    );
    assert!(code.contains("to setup\n  clear-all\n  reset-ticks\nend\n"));

    let plan = plan_import(&out, &code, &read);
    assert_eq!(plan.code, CODE);
    let files: Vec<(&str, RestoreState)> = plan
        .files
        .iter()
        .map(|f| (f.name.as_str(), f.state))
        .collect();
    assert_eq!(files, [("web.nls", RestoreState::Updated)]);
    write_restored(&out, &plan).unwrap();
    assert_eq!(read(&other.path().join("web.nls")).unwrap(), WEB);
    let notes = plan.notes.join("\n");
    assert!(
        notes.contains("fetch: the code the export disabled is back"),
        "{notes}"
    );
    assert!(notes.contains("disabled in web.nls is back"), "{notes}");
}

#[test]
fn a_disabled_block_edited_after_the_export_is_left_as_it_is() {
    let dir = tempfile::tempdir().unwrap();
    let model = dir.path().join("web.nlogox");
    std::fs::write(&model, model_text(CODE)).unwrap();
    std::fs::write(dir.path().join("web.nls"), WEB).unwrap();
    let exported = export_nlogox(&model, &read).unwrap();
    let other = tempfile::tempdir().unwrap();
    let out = other.path().join("web.nlogox");
    write_export(&exported, &out, false).unwrap();

    // In NetLogo, someone has remote-text's stand-in report something.
    let code = code_of(&out);
    let edited = code.replacen(
        "  error \"remote-text uses",
        "  report \"\"\n  error \"remote-text uses",
        1,
    );
    assert_ne!(edited, code);
    let plan = plan_import(&out, &edited, &read);
    // That block stays as edited; the untouched one (the extensions entry) comes back.
    assert!(plan.code.contains("; --- @logos:disabled fetch ---\n"));
    assert!(plan.code.contains("  report \"\"\n"));
    assert!(plan.code.contains("extensions [ csv fetch ]\n"));
    assert!(
        !plan.code.contains("@logos:block"),
        "the Logos block, untouched, comes out"
    );
    let notes = plan.notes.join("\n");
    assert!(notes.contains("disabled code was edited"), "{notes}");
}

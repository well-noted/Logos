//! Export to NetLogo and back: a model with a diagram, a behavior
//! module, split sections and Logos settings is exported to another folder, then opened there
//! the way Logos imports it; everything comes back.

use std::path::Path;

use logos_capabilities::export::{export_nlogox, write_export};
use logos_capabilities::{Actor, Channel, Layer, Mode, Permissions};
use logos_nlogox::Nlogox;
use logos_project::carry::{RestoreState, plan_import, write_restored};
use logos_project::{CodeSplit, Project, SplitMode, split};
use serde_json::json;

mod common;
use common::*;

const MODEL: &str = "AA4-Combined.nlogox";

fn read(p: &Path) -> Option<String> {
    std::fs::read_to_string(p).ok()
}

fn code_of(model: &Path) -> String {
    Nlogox::parse(read(model).unwrap()).unwrap().code().unwrap()
}

fn set_code(model: &Path, code: &str) {
    let mut m = Nlogox::parse(read(model).unwrap()).unwrap();
    m.set_code(code).unwrap();
    std::fs::write(model, m.text()).unwrap();
}

/// AA4 with the behavior library applied, its code split into marked sections, two diagrams,
/// and a `logos.toml` that records the split.
fn logos_model() -> tempfile::TempDir {
    let dir = aa4();
    let layer = Layer::new(Box::new(TestHost::new()));
    let s = layer.open_session(
        Actor::Client("test".into()),
        Channel::Api,
        Some(dir.path().to_path_buf()),
    );
    layer.set_permissions(
        s,
        Permissions {
            mode: Mode::AskBeforeRunningOrSpending,
            ..Permissions::default()
        },
    );
    call(&layer, s, "project.open", json!({ "path": MODEL }));
    call(
        &layer,
        s,
        "behavior.apply",
        json!({
            "breed": "households",
            "config": {
                "paradigm": "satisficing",
                "topology": "small-world",
                "options": [
                    { "name": "stay", "utility": "1.0" },
                    { "name": "migrate", "utility": "0.5" }
                ]
            }
        }),
    );
    let model = dir.path().join(MODEL);
    set_code(&model, &split::join(&split::propose(&code_of(&model))));
    let mut p = Project::new(dir.path(), MODEL).unwrap();
    p.set_code_split(Some(&CodeSplit {
        mode: SplitMode::Sections,
        folder: String::new(),
    }));
    p.save().unwrap();
    std::fs::write(
        dir.path().join("AA4-Combined.flow.json"),
        "{\n  \"format\": \"logos-flow\",\n  \"version\": 1,\n  \"blocks\": {\n    \"proc:GO\": { \"x\": 40.0, \"y\": 80.0, \"note\": \"the yearly loop\" }\n  }\n}\n",
    )
    .unwrap();
    std::fs::write(
        dir.path().join("AA4-Combined.annual.flow.json"),
        "{ \"format\": \"logos-flow\", \"version\": 1, \"title\": \"Annual\" }\n",
    )
    .unwrap();
    dir
}

#[test]
fn an_export_imported_elsewhere_brings_back_the_logos_features() {
    let dir = logos_model();
    let model = dir.path().join(MODEL);
    let code = code_of(&model);
    let sections = split::sections(&code);
    assert!(sections.len() >= 3, "{} sections", sections.len());

    let exported = export_nlogox(&model, &read).unwrap();
    let r = &exported.report;
    assert_eq!(
        r.features,
        [
            "split-sections",
            "behavior-library",
            "behavior-settings",
            "diagram",
            "project-settings"
        ]
    );
    assert_eq!(r.compile, "not compiled");
    assert!(r.disabled_features.is_empty(), "{:?}", r.disabled_features);
    let names: Vec<&str> = exported.files.iter().map(|f| f.name.as_str()).collect();
    assert_eq!(names, ["behavior.nls"]);

    // Another folder, another name, as a NetLogo user would keep it.
    let other = tempfile::tempdir().unwrap();
    let out = other.path().join("Exported.nlogox");
    write_export(&exported, &out, false).unwrap();
    let mut written: Vec<String> = std::fs::read_dir(other.path())
        .unwrap()
        .map(|e| e.unwrap().file_name().to_string_lossy().into_owned())
        .collect();
    written.sort();
    // The model's data folder comes along beside it.
    assert_eq!(written, ["Exported.nlogox", "behavior.nls", "data"]);
    let exported_code = code_of(&out);
    assert!(exported_code.contains("; --- @logos:block 1 ---"));
    assert!(
        exported_code.starts_with(&code),
        "the export adds the block at the end and changes nothing else"
    );

    // Opening it in Logos.
    let plan = plan_import(&out, &exported_code, &read);
    assert_eq!(plan.code, code, "the code comes back as it was");
    let restored: Vec<(&str, RestoreState)> = plan
        .files
        .iter()
        .map(|f| (f.name.as_str(), f.state))
        .collect();
    assert_eq!(
        restored,
        [
            ("logos.toml", RestoreState::Absent),
            ("Exported.flow.json", RestoreState::Absent),
            ("Exported.annual.flow.json", RestoreState::Absent),
            ("behavior.toml", RestoreState::Absent),
        ]
    );
    write_restored(&out, &plan).unwrap();
    set_code(&out, &plan.code);

    assert_eq!(split::sections(&code_of(&out)), sections);
    let p = Project::open(other.path()).unwrap();
    assert_eq!(p.model().unwrap(), "Exported.nlogox");
    assert_eq!(p.code_split().unwrap().unwrap().mode, SplitMode::Sections);
    for (from, to) in [
        ("AA4-Combined.flow.json", "Exported.flow.json"),
        ("AA4-Combined.annual.flow.json", "Exported.annual.flow.json"),
        ("behavior.toml", "behavior.toml"),
        ("behavior.nls", "behavior.nls"),
    ] {
        assert_eq!(
            read(&other.path().join(to)),
            read(&dir.path().join(from)),
            "{to}"
        );
    }
    let charts = logos_project::flow::charts::list(&out);
    assert_eq!(charts.len(), 2, "{charts:?}");
    assert_eq!(charts[1].name, "annual");

    // Opening it again finds nothing more to do.
    let again = plan_import(&out, &code_of(&out), &read);
    assert!(again.is_empty(), "{:?}", again.notes);
}

#[test]
fn a_block_edited_after_the_export_is_left_in_the_code() {
    let dir = logos_model();
    let model = dir.path().join(MODEL);
    let exported = export_nlogox(&model, &read).unwrap();
    let other = tempfile::tempdir().unwrap();
    let out = other.path().join(MODEL);
    write_export(&exported, &out, false).unwrap();

    // In NetLogo, someone changes a line of the Logos block.
    let code = code_of(&out);
    let data = code
        .lines()
        .skip_while(|l| !l.starts_with("; sha256 "))
        .nth(1)
        .unwrap()
        .to_owned();
    let edited = code.replacen(&data, &format!("; {}", "A".repeat(data.len() - 2)), 1);
    let plan = plan_import(&out, &edited, &read);
    assert_eq!(plan.code, edited);
    assert!(!plan.code_changed);
    assert!(plan.files.is_empty());
    let notes = plan.notes.join("\n");
    assert!(notes.contains("Logos block was edited"), "{notes}");
}

#[test]
fn a_model_without_logos_features_exports_as_it_is() {
    let dir = aa4();
    let model = dir.path().join(MODEL);
    let exported = export_nlogox(&model, &read).unwrap();
    assert!(exported.report.features.is_empty());
    assert_eq!(code_of(&model), {
        let m = Nlogox::parse(exported.nlogox.clone()).unwrap();
        m.code().unwrap()
    });
    assert!(plan_import(&model, &code_of(&model), &read).is_empty());
}

#[test]
fn a_widget_label_is_a_comment_netlogo_keeps_and_logos_reads_back() {
    let dir = aa4();
    let model = dir.path().join(MODEL);
    let code = code_of(&model);
    let with = logos_nlogox::labels::set(&code, "fertility", Some("Soil fertility (assumption)"));
    set_code(&model, &with);

    let exported = export_nlogox(&model, &read).unwrap();
    assert!(
        exported
            .report
            .features
            .iter()
            .any(|f| f == "widget-labels"),
        "{:?}",
        exported.report.features
    );
    let said = exported.report.carried_features.join("\n");
    assert!(said.contains("shows the variable's name"), "{said}");
    // Nothing is held or translated, and no file is written beside the export; the comment stays
    // in the code, and opening the export in Logos finds the label again.
    assert!(exported.files.is_empty(), "{:?}", exported.files);
    let out = Nlogox::parse(exported.nlogox.clone())
        .unwrap()
        .code()
        .unwrap();
    assert!(out.starts_with(&with));
    let plan = plan_import(&model, &out, &read);
    assert!(plan.files.is_empty(), "{:?}", plan.files);
    assert_eq!(plan.code, with);
    assert_eq!(
        logos_nlogox::labels::parse(&plan.code),
        [(
            "fertility".to_owned(),
            "Soil fertility (assumption)".to_owned()
        )]
    );
}

#[test]
fn a_widget_color_is_a_comment_netlogo_keeps_and_logos_reads_back() {
    let dir = aa4();
    let model = dir.path().join(MODEL);
    let code = code_of(&model);
    let with = logos_nlogox::colors::set(&code, "fertility", Some("violet"));
    set_code(&model, &with);

    let exported = export_nlogox(&model, &read).unwrap();
    assert!(
        exported
            .report
            .features
            .iter()
            .any(|f| f == "widget-colors"),
        "{:?}",
        exported.report.features
    );
    let said = exported.report.carried_features.join("\n");
    assert!(said.contains("in its own colors"), "{said}");
    assert!(exported.files.is_empty(), "{:?}", exported.files);
    let out = Nlogox::parse(exported.nlogox.clone())
        .unwrap()
        .code()
        .unwrap();
    assert!(out.starts_with(&with));
    let plan = plan_import(&model, &out, &read);
    assert!(plan.files.is_empty(), "{:?}", plan.files);
    assert_eq!(plan.code, with);
    assert_eq!(
        logos_nlogox::colors::parse(&plan.code),
        [("fertility".to_owned(), "violet".to_owned())]
    );
}

#[test]
fn an_interface_background_is_a_comment_netlogo_keeps_and_logos_reads_back() {
    let dir = aa4();
    let model = dir.path().join(MODEL);
    let code = code_of(&model);
    let with = logos_project::background::set(&code, Some("#1a3a5a")).unwrap();
    set_code(&model, &with);

    let exported = export_nlogox(&model, &read).unwrap();
    assert!(
        exported
            .report
            .features
            .iter()
            .any(|f| f == "interface-background"),
        "{:?}",
        exported.report.features
    );
    let said = exported.report.carried_features.join("\n");
    assert!(
        said.contains("NetLogo has no such setting and ignores it"),
        "{said}"
    );
    // Nothing is held or translated, and no file is written beside the export. The comment
    // stays in the code as it was, the Logos block after it only lists the feature, and opening
    // the export in Logos takes the block off again with the background still declared.
    assert!(exported.files.is_empty(), "{:?}", exported.files);
    let out = Nlogox::parse(exported.nlogox.clone())
        .unwrap()
        .code()
        .unwrap();
    assert!(out.starts_with(&with));
    let plan = plan_import(&model, &out, &read);
    assert!(plan.files.is_empty(), "{:?}", plan.files);
    assert_eq!(plan.code, with);
    assert_eq!(
        logos_project::background::parse(&plan.code),
        Some("#1a3a5a".to_owned())
    );
}

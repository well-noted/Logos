//! The capability table and the read capabilities, on a copy of AA4 and without an engine.

use std::path::Path;

#[cfg(feature = "llm-and-publishing")]
use logos_capabilities::reference;
use logos_capabilities::{Actor, Category, Channel, DiskHost, ErrorKind, Layer};
use serde_json::{Value, json};

mod common;
use common::*;

fn layer() -> Layer {
    Layer::new(Box::new(DiskHost::new(Box::new(Env))))
}

fn open(layer: &Layer, dir: &Path) -> u64 {
    let s = layer.open_session(
        Actor::Client("test".into()),
        Channel::Api,
        Some(dir.to_path_buf()),
    );
    call(
        layer,
        s,
        "project.open",
        json!({ "path": dir.to_string_lossy() }),
    );
    s
}

#[test]
fn every_capability_is_described() {
    let table = layer().table();
    let mut names: Vec<&str> = table.iter().map(|c| c.name.as_str()).collect();
    for c in &table {
        assert!(c.name.contains('.'), "{}", c.name);
        assert!(!c.description.is_empty(), "{}", c.name);
        assert!(!c.categories.is_empty(), "{}", c.name);
        assert_eq!(c.params["type"], "object", "{}", c.name);
        assert!(c.result.is_object(), "{}", c.name);
    }
    names.sort();
    names.dedup();
    assert_eq!(names.len(), table.len(), "names are unique");
    // Every category in use is one the policy knows; edits are edits and nothing else.
    for c in &table {
        if c.name.starts_with("model.set_") || c.name.starts_with("experiment.set_") {
            assert_eq!(c.categories, [Category::Edit], "{}", c.name);
        }
        assert!(c.description.ends_with('.'), "{}", c.name);
    }
}

// The generated files describe a build with `llm-and-publishing`, the default of the programs; a build
// without it has a shorter table, so these two checks run only in the full build.
#[cfg(feature = "llm-and-publishing")]
#[test]
fn the_api_reference_is_generated_from_the_table() {
    let path = repo().join("protocol/API.md");
    let document = std::fs::read_to_string(&path).unwrap();
    let expected = reference::splice(&document, &reference::markdown(&layer().table()));
    assert!(
        document == expected,
        "protocol/API.md is out of date; run `cargo run -p logos-capabilities --features llm-and-publishing --example reference`"
    );
}

/// The Python client's typed methods are generated from the same table.
#[cfg(feature = "llm-and-publishing")]
#[test]
fn the_python_client_is_generated_from_the_table() {
    let path = repo().join(logos_capabilities::python::PATH);
    let module = std::fs::read_to_string(&path).unwrap_or_default();
    assert!(
        module == logos_capabilities::python::module(&layer().table()),
        "{} is out of date; run `cargo run -p logos-capabilities --features llm-and-publishing --example python`",
        logos_capabilities::python::PATH
    );
}

#[test]
fn reads_aa4() {
    let dir = aa4();
    let layer = layer();
    let s = open(&layer, dir.path());

    let code = call(&layer, s, "model.code", Value::Null);
    assert!(code["code"].as_str().unwrap().contains("to setup"));
    assert_eq!(code["includes"], json!([]));

    let info = call(&layer, s, "model.info", json!({}));
    assert!(!info["info"].as_str().unwrap().is_empty());

    let exported = call(&layer, s, "model.export_nlogox", json!({}));
    let text = exported["nlogox"].as_str().unwrap();
    assert!(text.contains("<model") && text.contains("to setup"));
    assert_eq!(exported["files"], json!([]));
    assert_eq!(exported["report"]["disabledFeatures"], json!([]));
    assert_eq!(exported["report"]["translatedFeatures"], json!([]));
    assert!(
        exported["report"]["summary"]
            .as_str()
            .unwrap()
            .contains("no native-only")
    );

    let widgets = call(&layer, s, "model.widgets", json!({}));
    let widgets = widgets.as_array().unwrap();
    assert!(widgets.iter().any(|w| w["element"] == "view"));

    // AA4 has eight BehaviorSpace experiments.
    let experiments = call(&layer, s, "model.experiments", json!({}));
    let experiments = experiments.as_array().unwrap();
    assert_eq!(experiments.len(), 8);
    let n3 = experiments
        .iter()
        .find(|e| e["name"] == "N3-limit1")
        .expect("N3-limit1");
    assert!(!n3["parts"].as_array().unwrap().is_empty());

    let outline = call(&layer, s, "model.outline", json!({}));
    let setup = outline
        .as_array()
        .unwrap()
        .iter()
        .find(|e| e["name"] == "setup" && e["kind"] == "procedure")
        .expect("setup in the outline")
        .clone();

    // Without an engine, Logos's parser alone checks the code, with Logos's own primitive
    // table, and AA4 has no errors.
    let d = call(&layer, s, "model.diagnostics", json!({}));
    assert_eq!(d["netlogoChecked"], false);
    assert_eq!(d["problems"], json!([]));

    // The definition is where the outline puts it.
    let refs = call(&layer, s, "model.references", json!({ "name": "SETUP" }));
    let refs = refs.as_array().unwrap();
    assert_eq!(refs.len(), 1);
    assert_eq!(refs[0]["kind"], "procedure");
    let def = &refs[0]["definitions"][0];
    assert_eq!(def["line"], setup["line"]);
    assert!(def["text"].as_str().unwrap().contains("setup"));
    assert_eq!(def["file"], Value::Null);

    // Not a project yet.
    let p = call(&layer, s, "project.info", json!({}));
    assert_eq!(p["project"], false);
    assert_eq!(call(&layer, s, "secrets.state", json!({})), json!([]));
}

/// A model that includes `logos-time.nls` is exported with the file: Logos's own when
/// the model's folder has none, the model's copy when it has one.
#[test]
fn export_gives_the_continuous_time_file() {
    use logos_engine_native::prims::time::SHIM;

    let dir = aa4();
    let file = dir.path().join("AA4-Combined.nlogox");
    let mut model = logos_nlogox::Nlogox::parse(std::fs::read_to_string(&file).unwrap()).unwrap();
    let code = model.code().unwrap();
    model
        .set_code(&format!("__includes [ \"logos-time.nls\" ]\n{code}"))
        .unwrap();
    std::fs::write(&file, model.into_text()).unwrap();
    let layer = layer();
    let s = open(&layer, dir.path());

    let exported = call(&layer, s, "model.export_nlogox", json!({}));
    assert!(
        exported["nlogox"]
            .as_str()
            .unwrap()
            .contains("logos-time.nls")
    );
    assert_eq!(exported["files"][0]["name"], "logos-time.nls");
    assert_eq!(exported["files"][0]["text"], SHIM);
    assert_eq!(exported["files"].as_array().unwrap().len(), 1);
    let features = exported["report"]["translatedFeatures"].as_array().unwrap();
    assert_eq!(features.len(), 1);
    assert!(features[0].as_str().unwrap().contains("Continuous time"));
    assert_eq!(exported["report"]["disabledFeatures"], json!([]));

    let edited = format!("{SHIM}\n; edited\n");
    std::fs::write(dir.path().join("logos-time.nls"), &edited).unwrap();
    let exported = call(&layer, s, "model.export_nlogox", json!({}));
    assert_eq!(exported["files"][0]["text"], edited.as_str());
    let feature = exported["report"]["translatedFeatures"][0]
        .as_str()
        .unwrap();
    assert!(feature.contains("model's own"), "{feature}");
}

#[test]
fn reads_a_project() {
    let dir = aa4();
    std::fs::write(
        dir.path().join("logos.toml"),
        "[project]\nmodel = \"AA4-Combined.nlogox\"\n\n\
         [[files]]\npath = \"data/water.txt\"\nrole = \"input\"\ndescription = \"Water sources\"\n\n\
         [secrets]\nrequired = [\"SET_KEY\"]\noptional = [\"OTHER_KEY\"]\n",
    )
    .unwrap();
    let layer = layer();
    let s = open(&layer, dir.path());

    let p = call(&layer, s, "project.info", json!({}));
    assert_eq!(p["project"], true);
    assert_eq!(p["model"], "AA4-Combined.nlogox");
    assert_eq!(
        p["files"],
        json!([{ "path": "data/water.txt", "role": "input", "description": "Water sources",
                 "dictionary": null, "language": null }])
    );

    assert_eq!(
        call(&layer, s, "secrets.state", json!({})),
        json!([
            { "name": "SET_KEY", "required": true, "set": true },
            { "name": "OTHER_KEY", "required": false, "set": false },
        ])
    );

    let findings = call(&layer, s, "project.check", json!({}));
    let findings = findings.as_array().unwrap();
    assert!(
        findings
            .iter()
            .any(|f| f["subject"] == "file data/water.txt" && f["severity"] == "ok"),
        "{findings:?}"
    );
}

#[test]
fn diagnostics_and_includes() {
    let dir = aa4();
    let model = dir.path().join("AA4-Combined.nlogox");
    let mut m = logos_nlogox::Nlogox::parse(std::fs::read_to_string(&model).unwrap()).unwrap();
    m.set_code("__includes [ \"extra.nls\" ]\nto setup\n  helper\nend\nto broken\n")
        .unwrap();
    std::fs::write(&model, m.text()).unwrap();
    std::fs::write(dir.path().join("extra.nls"), "to helper\nend\n").unwrap();
    let layer = layer();
    let s = open(&layer, dir.path());

    // Only the missing `end`: the include file is parsed with the code, so `helper` is
    // defined.
    let d = call(&layer, s, "model.diagnostics", json!({}));
    let problems = d["problems"].as_array().unwrap();
    assert_eq!(problems.len(), 1, "{problems:?}");
    assert_eq!(problems[0]["origin"], "logos");
    assert_eq!(problems[0]["line"], 5);

    let refs = call(&layer, s, "model.references", json!({ "name": "helper" }));
    assert_eq!(refs[0]["definitions"][0]["file"], "extra.nls");
    assert_eq!(refs[0]["definitions"][0]["line"], 1);

    let e = layer
        .call(s, "model.references", json!({ "name": "nothing-here" }))
        .unwrap_err();
    assert_eq!(e.kind, ErrorKind::NotFound);
}

/// The return type `model.outline` gives the reporter `n` in a copy of AA4 with `code` in
/// place of its own.
fn returns_of_n(code: &str) -> Value {
    let dir = aa4();
    let model = dir.path().join("AA4-Combined.nlogox");
    let mut m = logos_nlogox::Nlogox::parse(std::fs::read_to_string(&model).unwrap()).unwrap();
    m.set_code(code).unwrap();
    std::fs::write(&model, m.text()).unwrap();
    let layer = layer();
    let s = open(&layer, dir.path());
    let outline = call(&layer, s, "model.outline", json!({}));
    outline
        .as_array()
        .unwrap()
        .iter()
        .find(|e| e["name"] == "n")
        .expect("n in the outline")["returns"]
        .clone()
}

/// Without an engine, code without extensions is parsed with Logos's own primitive table
/// so the outline knows what `count turtles + 1` reports. The table has no
/// extensions' primitives, so code with extensions is parsed only for its declarations and
/// procedures.
#[test]
fn without_an_engine_code_without_extensions_uses_logos_own_table() {
    let code = "to-report n report count turtles + 1 end\n";
    assert_eq!(returns_of_n(code), "number");
    assert_eq!(
        returns_of_n(&format!("extensions [ gis ]\n{code}")),
        Value::Null
    );
}

#[test]
fn errors() {
    let dir = aa4();
    let layer = layer();
    let s = layer.open_session(
        Actor::Assistant,
        Channel::App,
        Some(dir.path().to_path_buf()),
    );

    let e = layer.call(s, "model.code", json!({})).unwrap_err();
    assert_eq!(e.kind, ErrorKind::NotFound, "no model open yet");

    let e = layer
        .call(s, "project.open", json!({ "path": "../" }))
        .unwrap_err();
    assert_eq!(e.kind, ErrorKind::Refused, "outside the session's folder");

    let e = layer.call(s, "model.delete", json!({})).unwrap_err();
    assert_eq!(e.kind, ErrorKind::UnknownCapability);

    call(
        &layer,
        s,
        "project.open",
        json!({ "path": "AA4-Combined.nlogox" }),
    );
    let e = layer
        .call(s, "model.code", json!({ "modle": "x" }))
        .unwrap_err();
    assert_eq!(
        e.kind,
        ErrorKind::InvalidParams,
        "unknown fields are refused"
    );

    let e = layer.call(99, "model.code", json!({})).unwrap_err();
    assert_eq!(e.kind, ErrorKind::NotFound, "no such session");
}

#[test]
fn the_ai_switch_refuses_the_assistant_and_agents_only() {
    use logos_capabilities::{AiSettings, ProviderConfig, ProviderKind};
    let dir = aa4();
    let settings = AiSettings {
        ai_features: false,
        gabm_features: true,
        providers: vec![
            ProviderConfig {
                kind: ProviderKind::MicrosoftDecision,
                model: Some("Microsoft-Decision-1".into()),
                endpoint: Some("https://example.invalid/foundry".into()),
                key_name: Some("SET_FOUNDRY".into()),
                takes_pdfs: false,
            },
            ProviderConfig {
                kind: ProviderKind::Jev,
                model: None,
                endpoint: None,
                key_name: None,
                takes_pdfs: false,
            },
        ],
        pdfs: Default::default(),
    };
    let mut host = TestHost::new();
    host.ai = settings;
    let layer = Layer::new(Box::new(host));
    let root = Some(dir.path().to_path_buf());
    for (actor, channel) in [
        (Actor::Assistant, Channel::App),
        (Actor::Client("claude-code".into()), Channel::Mcp),
    ] {
        let s = layer.open_session(actor, channel, root.clone());
        let e = layer.call(s, "capabilities.list", json!({})).unwrap_err();
        assert_eq!(e.kind, ErrorKind::Refused);
    }
    // A script on the local API and the app's own session still work.
    for (actor, channel) in [
        (Actor::Client("script".into()), Channel::Api),
        (Actor::User, Channel::App),
    ] {
        let s = layer.open_session(actor, channel, root.clone());
        let ai = call(&layer, s, "settings.ai", json!({}));
        assert_eq!(ai["aiFeatures"], false);
        assert_eq!(ai["gabmFeatures"], true);
        assert_eq!(
            ai["providers"],
            json!([
                { "kind": "microsoft-decision", "label": "Microsoft-Decision-1 (Microsoft Foundry)",
                  "decision": true, "model": "Microsoft-Decision-1",
                  "endpoint": "https://example.invalid/foundry",
                  "keyName": "SET_FOUNDRY", "keySet": true },
                { "kind": "jev", "label": "Jev (TypeSafe AI)", "decision": true, "model": null,
                  "endpoint": null, "keyName": "JEV_API_KEY", "keySet": false },
            ])
        );
    }
}

/// The capabilities behind `llm-and-publishing` are in the table only in a build with the feature.
#[test]
fn gated_capabilities_follow_the_feature() {
    let layer = layer();
    for name in logos_capabilities::llm_and_publishing::gated_names() {
        let in_table = layer.table().iter().any(|c| c.name == *name);
        assert_eq!(in_table, cfg!(feature = "llm-and-publishing"), "{name}");
    }
    assert_eq!(
        logos_capabilities::llm_and_publishing::build_features().contains(&"llm-and-publishing"),
        cfg!(feature = "llm-and-publishing")
    );
}

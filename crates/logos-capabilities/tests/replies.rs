//! `experiment.export_replies` and `experiment.import_replies` on a results folder of two
//! recorded runs: exported inside the project, imported into a copy of it, and refused where
//! the copy's model differs. The format itself is tested in `logos-experiment`, and end to end
//! with a real engine in `logos-cli/tests/gabm.rs`.

use std::path::Path;

use logos_capabilities::{Actor, Channel, Layer, Mode, Permissions};
use logos_experiment::provenance::{HashedFile, Provenance, RunRecord};
use logos_experiment::results::{ResultsDir, RunMeta};
use serde_json::json;

mod common;
use common::*;

const MODEL: &str = r#"<?xml version="1.0" encoding="utf-8"?>
<model version="NetLogo 7.0.4" snapToGrid="true">
  <code><![CDATA[to setup
  clear-all
  reset-ticks
end]]></code>
  <widgets>
    <view x="0" y="0" width="100" height="100" patchSize="5.0" minPxcor="-5" maxPxcor="5" minPycor="-5" maxPycor="5" wrappingAllowedX="true" wrappingAllowedY="true"></view>
  </widgets>
  <info></info>
</model>"#;

fn session(dir: &Path) -> (Layer, u64) {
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
    call(&layer, s, "project.open", json!({ "path": "m.nlogox" }));
    (layer, s)
}

fn recorded(dir: &Path) {
    std::fs::write(dir.join("m.nlogox"), MODEL).unwrap();
    let provenance = Provenance {
        logos_version: "0.0.0".into(),
        netlogo_version: "7.0.4".into(),
        engine: None,
        tool: None,
        tool_version: None,
        netlogo_let_quirk: None,
        bridge_version: "0.0.0".into(),
        java_version: "21".into(),
        java_vendor: "test".into(),
        os: "windows".into(),
        arch: "x86_64".into(),
        files: vec![HashedFile::new("m.nlogox", "model", &dir.join("m.nlogox"))],
        secrets: Vec::new(),
    };
    let results = dir.join("results/e-1");
    ResultsDir::create(
        &results,
        RunMeta {
            experiment: "e".into(),
            model: dir.join("m.nlogox"),
            project: dir.to_owned(),
            setup_file: None,
            netlogo_version: "7.0.4".into(),
            run_count: 2,
            variables: Vec::new(),
            metrics: vec!["ticks".into()],
            update_plots: false,
            created: "2026-11-01T00:00:00Z".into(),
            provenance: Some(provenance.clone()),
            measuring: None,
        },
    )
    .unwrap();
    let store = logos_llm::Store::new(&results);
    for run in 1..=2u64 {
        let record = RunRecord {
            run_number: run,
            started: "2026-11-01T00:00:00Z".into(),
            ended: "2026-11-01T00:00:01Z".into(),
            worker: 0,
            random_seed: None,
            seed: Some(5),
            llm: None,
            design: None,
            provenance: provenance.clone(),
        };
        let result = json!({"runNumber": run, "settings": [], "reason": "completed",
            "steps": 1, "errors": [], "measurements": [{"step": 1, "values": [{"text": "1", "value": 1.0}]}]});
        std::fs::write(
            results.join(format!("runs/{run:06}.json")),
            serde_json::to_vec(&json!({"record": record, "result": result})).unwrap(),
        )
        .unwrap();
        let call: logos_llm::CallRecord = serde_json::from_value(json!({
            "run": run, "seq": 1, "provider": "ollama", "started": "2026-11-01T00:00:00Z",
            "elapsedMs": 1.0, "method": "POST", "path": "/api/chat",
            "upstream": "http://127.0.0.1:11434", "request": {"model": "g"}, "status": 200,
            "response": "{}", "model": "g", "tokens": {"input": 3, "output": 2}}))
        .unwrap();
        store.save(run, &[call]).unwrap();
    }
}

#[test]
fn exports_and_imports_replies() {
    let dir = tempfile::tempdir().unwrap();
    recorded(dir.path());
    let (layer, s) = session(dir.path());
    let out = call(
        &layer,
        s,
        "experiment.export_replies",
        json!({ "results": "results/e-1" }),
    );
    assert_eq!(out["runs"], 2);
    assert_eq!(out["calls"], 2);
    let zip = dir.path().join("results/e-1.replies.zip");
    assert!(zip.is_file());
    // Unlicensed and with no authors unless they are given or the project names them.
    assert_eq!(out["license"], serde_json::Value::Null);
    assert_eq!(out["authors"], json!([]));
    std::fs::write(
        dir.path().join("logos.toml"),
        "[project]\nmodel = \"m.nlogox\"\n\n[[authors]]\nname = \"Ada Lovelace\"\norcid = \"0000-0002-1825-0097\"\n",
    )
    .unwrap();
    let named = call(
        &layer,
        s,
        "experiment.export_replies",
        json!({ "results": "results/e-1", "out": "results/named.replies.zip", "license": "CC-BY-4.0" }),
    );
    assert_eq!(named["license"], "CC-BY-4.0");
    assert_eq!(
        named["authors"],
        json!([{"name": "Ada Lovelace", "orcid": "0000-0002-1825-0097"}])
    );
    // Given authors are saved to logos.toml when asked; a bad ORCID iD is refused.
    call(
        &layer,
        s,
        "experiment.export_replies",
        json!({ "results": "results/e-1", "out": "results/saved.replies.zip",
                "authors": [{"name": "B. Herder"}], "saveAuthors": true }),
    );
    let toml = std::fs::read_to_string(dir.path().join("logos.toml")).unwrap();
    assert!(
        toml.contains("B. Herder") && !toml.contains("Ada"),
        "{toml}"
    );
    assert!(
        layer
            .call(
                s,
                "experiment.export_replies",
                json!({ "results": "results/e-1", "out": "results/bad.zip",
                        "authors": [{"name": "X", "orcid": "0000-0002-1825-0098"}] }),
            )
            .is_err()
    );
    // Outside the project: refused.
    assert!(
        layer
            .call(
                s,
                "experiment.export_replies",
                json!({ "results": "results/e-1", "out": "../elsewhere.zip" }),
            )
            .is_err()
    );

    // A copy of the project imports it.
    let other = tempfile::tempdir().unwrap();
    std::fs::write(other.path().join("m.nlogox"), MODEL).unwrap();
    std::fs::copy(&zip, other.path().join("e.replies.zip")).unwrap();
    let (layer2, s2) = session(other.path());
    let imported = call(
        &layer2,
        s2,
        "experiment.import_replies",
        json!({ "file": "e.replies.zip", "out": "results/from-zip" }),
    );
    assert_eq!(imported["folder"], "results/from-zip");
    assert_eq!(imported["tool"], "NetLogo");
    assert_eq!(imported["engine"], "netlogo");
    assert_eq!(imported["engineVersion"], "7.0.4");
    assert_eq!(imported["runs"], 2);
    assert!(
        other
            .path()
            .join("results/from-zip/llm/run-000002.jsonl")
            .is_file()
    );

    // A copy whose model differs: refused, saying what differs.
    let changed = tempfile::tempdir().unwrap();
    std::fs::write(
        changed.path().join("m.nlogox"),
        MODEL.replace("reset-ticks", "reset-ticks tick"),
    )
    .unwrap();
    std::fs::copy(&zip, changed.path().join("e.replies.zip")).unwrap();
    let (layer3, s3) = session(changed.path());
    let err = layer3
        .call(
            s3,
            "experiment.import_replies",
            json!({ "file": "e.replies.zip" }),
        )
        .unwrap_err();
    assert!(err.message.contains("m.nlogox changed"), "{err:?}");
}

/// An embedding call is a call like any other: it is in the replies file, with the vector as the
/// provider sent it, and comes back from an import unchanged (docs/llm-embeddings.md).
#[test]
fn an_embedding_call_travels_in_the_replies_file() {
    let dir = tempfile::tempdir().unwrap();
    recorded(dir.path());
    let store = logos_llm::Store::new(&dir.path().join("results/e-1"));
    let response = r#"{"object":"list","data":[{"object":"embedding","index":0,"embedding":[0.1,-0.3333333333333333,1e-7]}],"model":"text-embedding-3-small","usage":{"prompt_tokens":3,"total_tokens":3}}"#;
    let chat: logos_llm::CallRecord = serde_json::from_value(json!({
        "run": 1, "seq": 1, "provider": "ollama", "started": "2026-11-01T00:00:00Z",
        "elapsedMs": 1.0, "method": "POST", "path": "/api/chat",
        "upstream": "http://127.0.0.1:11434", "request": {"model": "g"}, "status": 200,
        "response": "{}", "model": "g", "tokens": {"input": 3, "output": 2}}))
    .unwrap();
    let embed: logos_llm::CallRecord = serde_json::from_value(json!({
        "run": 1, "seq": 2, "provider": "openai", "started": "2026-11-01T00:00:01Z",
        "elapsedMs": 2.0, "method": "POST", "path": "/v1/embeddings",
        "upstream": "https://api.openai.com",
        "request": {"model": "text-embedding-3-small", "input": "dry grass", "encoding_format": "float"},
        "status": 200, "response": response, "model": "text-embedding-3-small",
        "tokens": {"input": 3}}))
    .unwrap();
    store.save(1, &[chat, embed]).unwrap();
    let (layer, s) = session(dir.path());
    let out = call(
        &layer,
        s,
        "experiment.export_replies",
        json!({ "results": "results/e-1" }),
    );
    assert_eq!(out["calls"], 3);
    let other = tempfile::tempdir().unwrap();
    std::fs::write(other.path().join("m.nlogox"), MODEL).unwrap();
    std::fs::copy(
        dir.path().join("results/e-1.replies.zip"),
        other.path().join("e.replies.zip"),
    )
    .unwrap();
    let (layer2, s2) = session(other.path());
    call(
        &layer2,
        s2,
        "experiment.import_replies",
        json!({ "file": "e.replies.zip", "out": "results/back" }),
    );
    let text =
        std::fs::read_to_string(other.path().join("results/back/llm/run-000001.jsonl")).unwrap();
    let lines: Vec<&str> = text.lines().collect();
    assert_eq!(lines.len(), 2);
    let back: logos_llm::CallRecord = serde_json::from_str(lines[1]).unwrap();
    assert_eq!(back.path, "/v1/embeddings");
    assert_eq!(back.response, response);
    assert_eq!(back.tokens.input, Some(3));
    assert_eq!(back.text, None);
}

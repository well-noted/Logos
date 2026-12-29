//! `analysis.surrogate` over a results folder.

use logos_capabilities::{Actor, Channel, Layer};
use logos_experiment::provenance::{Provenance, RunRecord};
use logos_experiment::results::{ResultsDir, RunMeta};
use serde_json::json;

mod common;
use common::*;

fn record(n: u64) -> RunRecord {
    RunRecord {
        run_number: n,
        started: "2026-10-18T09:00:00-07:00".into(),
        ended: "2026-10-18T09:00:01-07:00".into(),
        worker: 0,
        random_seed: None,
        seed: None,
        llm: None,
        design: None,
        provenance: Provenance {
            logos_version: "0.0.0".into(),
            netlogo_version: "7.0.4".into(),
            engine: None,
            tool: None,
            tool_version: None,
            netlogo_let_quirk: None,
            bridge_version: "0.0.0".into(),
            java_version: "17".into(),
            java_vendor: "x".into(),
            os: "linux".into(),
            arch: "x86_64".into(),
            files: Vec::new(),
            secrets: Vec::new(),
        },
    }
}

/// Thirty runs of crowding in [0, 1] and fertility in [0.1, 0.3], three replicates each, whose
/// population is a smooth function of both plus noise; a surrogate predicts held-out points.
#[test]
fn a_surrogate_predicts_runs_it_did_not_see() {
    let dir = aa4();
    let model = dir.path().join("AA4-Combined.nlogox");
    let results = dir.path().join("results/E-surrogate");
    let truth = |c: f64, f: f64| 100.0 + 400.0 * f - 60.0 * (c - 0.4).powi(2) * 4.0;
    let meta = RunMeta {
        experiment: "E-surrogate".into(),
        model: model.clone(),
        project: dir.path().to_path_buf(),
        setup_file: None,
        netlogo_version: "7.0.4".into(),
        run_count: 30,
        variables: vec!["crowding".into(), "fertility".into(), "seed".into()],
        metrics: vec!["ticks".into(), "count households".into()],
        update_plots: false,
        created: "2026-10-18T09:00:00-07:00".into(),
        provenance: None,
        measuring: None,
    };
    let r = ResultsDir::create(&results, meta).unwrap();
    let mut n = 0;
    for (i, c) in [0.0, 0.25, 0.5, 0.75, 1.0].iter().enumerate() {
        for f in [0.1, 0.2, 0.3] {
            for rep in 0..2 {
                n += 1;
                let noise = (((n * 7919) % 13) as f64 - 6.0) * 0.5;
                let run = logos_protocol::LabRunResult::from_json(&json!({
                    "runNumber": n,
                    "settings": [
                        {"name": "crowding", "value": c, "text": c.to_string()},
                        {"name": "fertility", "value": f, "text": f.to_string()},
                        {"name": "seed", "value": 1.0, "text": "1"}
                    ],
                    "reason": "completed",
                    "steps": 10,
                    "measurements": [
                        {"step": 0, "values": [{"value": 0.0, "text": "0"}, {"value": 1.0, "text": "1"}]},
                        {"step": 10, "values": [{"value": 10.0, "text": "10"}, {"value": truth(*c, f) + noise, "text": "x"}]}
                    ],
                    "errors": [],
                    "elapsedMillis": 1.0 + (i + rep) as f64
                }))
                .unwrap();
                r.save_run(&run, &record(n)).unwrap();
            }
        }
    }

    let layer = Layer::new(Box::new(TestHost::new()));
    let s = layer.open_session(
        Actor::Client("test".into()),
        Channel::Api,
        Some(dir.path().to_path_buf()),
    );
    call(
        &layer,
        s,
        "project.open",
        json!({ "path": "AA4-Combined.nlogox" }),
    );
    let out = call(
        &layer,
        s,
        "analysis.surrogate",
        json!({
            "folder": "results/E-surrogate",
            "metric": "count households",
            "at": [[0.4, 0.15], [0.9, 0.25]]
        }),
    );
    // `seed` doesn't vary, so it isn't a parameter.
    assert_eq!(out["parameters"], json!(["crowding", "fertility"]));
    assert_eq!(out["summary"]["points"], 30);
    assert!(out["summary"]["looR2"].as_f64().unwrap() > 0.9, "{out}");
    for (k, (c, f)) in [(0.4, 0.15), (0.9, 0.25)].iter().enumerate() {
        let p = &out["predictions"][k];
        let err = (p["mean"].as_f64().unwrap() - truth(*c, *f)).abs();
        assert!(err < 4.0, "point {k}: {p} vs {}", truth(*c, *f));
        assert!(p["sd"].as_f64().unwrap() < 5.0, "{p}");
    }
    let bad = layer.call(
        s,
        "analysis.surrogate",
        json!({ "folder": "results/E-surrogate", "metric": "nothing" }),
    );
    assert!(bad.is_err());
}

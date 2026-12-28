//! The resilience-indicators library (`resilience_indicators.*`): the capabilities on a copy of AA4
//! and, in NetLogo 7.0.4, that the generated code compiles, gives the numbers of an independent
//! Python reference exactly (`tests/resilience_indicators_fixtures/resilience_ref.py`, the cases in
//! `cases.tsv`; only the density ratio and mutual information, which use sin, cos and ln, are
//! compared to 1e-12), reproduces small hand-computed cases and the known behavior of the signals
//! (white noise: Kendall's tau near 0; a rising AR(1) coefficient: positive tau), refuses what it
//! cannot compute, and draws random numbers only where the catalog says so.
//!
//! The NetLogo tests are ignored by default because they need NetLogo 7.0.4 and the bridge jar
//! (`LOGOS_BRIDGE_JAR`, or `bridge/build/libs/logos-bridge-0.0.0.jar` in the repository):
//!
//! ```text
//! cargo test -p logos-capabilities --test resilience_indicators -- --ignored --test-threads=1
//! ```

use std::path::{Path, PathBuf};

use logos_capabilities::resilience_indicators::*;
use logos_capabilities::{Actor, Channel, Layer, Mode, Permissions};
use logos_nlogox::Nlogox;
use serde_json::json;

mod common;
use common::*;

const MODEL: &str = "AA4-Combined.nlogox";

fn editing(dir: &Path) -> (Layer, u64) {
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
    call(&layer, s, "project.open", json!({ "path": MODEL }));
    (layer, s)
}

fn reporter_names(nls: &str) -> Vec<String> {
    nls.lines()
        .filter(|l| l.starts_with("to-report "))
        .map(|l| {
            l["to-report ".len()..]
                .split_whitespace()
                .next()
                .unwrap()
                .to_owned()
        })
        .collect()
}

#[test]
fn the_catalog_cites_its_sources_and_names_only_reporters_the_file_has() {
    let c = catalog();
    assert_eq!(c.id, "resilience-indicators");
    assert_eq!(c.file, "resilience-indicators.nls");
    let refs = c.references.join("\n");
    for needle in [
        "O'Brien",
        "EWSmethods",
        "2022",
        "Dakos",
        "PLoS ONE",
        "e41010",
        "Drake",
        "Griffen",
        "Nature, 467",
        "Weinans",
        "Scientific Reports",
        "11, 9148",
        "Scheffer",
        "Switzer",
        "Kendall",
    ] {
        assert!(refs.contains(needle), "no {needle} in the references");
    }
    let uni: Vec<&str> = c
        .indicators
        .iter()
        .filter(|i| i.kind == "univariate")
        .map(|i| i.name.as_str())
        .collect();
    assert_eq!(
        uni,
        ["sd", "cv", "ar1", "skew", "skew-abs", "kurt", "rr", "dr"]
    );
    // Every indicator carries a plain-language description, so the user can choose with context.
    assert!(
        c.indicators.iter().all(|i| i.description.len() > 40),
        "an indicator lacks a description"
    );
    // The paper's twelve multivariate indicators, and the explained-variance form of the first PC.
    let multi: Vec<&str> = c
        .indicators
        .iter()
        .filter(|i| i.kind == "multivariate")
        .map(|i| i.name.as_str())
        .collect();
    for want in [
        "meanSD", "maxSD", "meanAR", "maxAR", "eigenMAF", "mafAR", "mafSD", "pcaAR", "pcaSD",
        "eigenCOV", "maxCOV", "mutINFO", "pcaVAR",
    ] {
        assert!(multi.contains(&want), "{want}");
    }
    assert_eq!(multi.len(), 13);
    let nls = generate_nls();
    // Every indicator the catalog names is one the file's dispatch handles.
    for i in &c.indicators {
        assert!(
            nls.contains(&format!("ews-name = \"{}\"", i.name)),
            "{} is not handled in resilience-indicators.nls",
            i.name
        );
    }
    // Catalog and file name the same public reporters, with the same arguments.
    for r in &c.reporters {
        let line = nls
            .lines()
            .find(|l| l.starts_with(&format!("to-report {} [", r.name)))
            .unwrap_or_else(|| panic!("{} is not in resilience-indicators.nls", r.name));
        let args = line.split_once('[').unwrap().1.trim_end_matches(']').trim();
        let want: Vec<&str> = args.split_whitespace().collect();
        assert_eq!(want, r.arguments, "arguments of {}", r.name);
    }
    // Every name the file defines starts `ews-`, so none can clash with a model's own.
    for n in reporter_names(&nls) {
        assert!(n.starts_with("ews-"), "{n}");
    }
    // The file declares no variables or breeds: applying changes only the include.
    for line in nls.lines() {
        let code = line.split(';').next().unwrap().trim();
        for kw in ["globals", "breed", "-own", "extensions"] {
            assert!(!code.starts_with(kw), "the file has {kw}: {line}");
        }
    }
    // Only the two test-series reporters draw from the caller's generator, as the catalog says.
    let drawing: Vec<&str> = c
        .reporters
        .iter()
        .filter(|r| r.draws_random_numbers)
        .map(|r| r.name.as_str())
        .collect();
    assert_eq!(drawing, ["ews-ar1-series", "ews-drifting-ar1"]);
    let mut current = String::new();
    let mut users = vec![];
    for line in nls.lines() {
        if let Some(rest) = line.strip_prefix("to-report ") {
            current = rest.split_whitespace().next().unwrap().to_owned();
        }
        let code = line.split(';').next().unwrap();
        if code.contains("random-normal") || code.contains("random-float") {
            users.push(current.clone());
        }
    }
    assert_eq!(users, ["ews-drifting-ar1"]);
    // Choices the sources could not confirm are flagged in the catalog.
    assert!(c.verify.join(" ").contains("mutINFO"));
    assert!(c.verify.join(" ").contains("EWSmethods"));
    // mutINFO states the rule it follows, the verified agreement and the change from earlier versions.
    let verify = c.verify.join(" ");
    assert!(verify.contains("infotheo"));
    assert!(verify.contains("1e-14"));
    assert!(verify.contains("earlier Logos versions"));
    assert!(!verify.contains("not reproduced"));
    let limits = c.limits.join(" ");
    assert!(limits.contains("default burn-in of 5"));
    let mut_info = c.indicators.iter().find(|i| i.name == "mutINFO").unwrap();
    assert!(mut_info.description.contains("earlier Logos versions"));
}

#[test]
fn the_file_parses_without_errors() {
    let parsed = logos_syntax::parse(&generate_nls());
    assert!(parsed.errors.is_empty(), "{:?}", parsed.errors);
}

#[test]
fn applies_once_and_again_changes_nothing() {
    let dir = aa4();
    let (layer, s) = editing(dir.path());
    let listed = call(&layer, s, "resilience_indicators.list", json!({}));
    assert_eq!(listed["id"], "resilience-indicators");
    let before = call(&layer, s, "resilience_indicators.read", json!({}));
    assert_eq!(before["present"], false);
    assert_eq!(before["included"], false);

    let applied = call(&layer, s, "resilience_indicators.apply", json!({}));
    assert_eq!(applied["change"]["unchanged"], false);
    assert!(dir.path().join(NLS_FILE).is_file());
    let code = Nlogox::parse(std::fs::read_to_string(dir.path().join(MODEL)).unwrap())
        .unwrap()
        .code()
        .unwrap();
    assert!(code.contains("\"resilience-indicators.nls\""));
    let after = call(&layer, s, "resilience_indicators.read", json!({}));
    assert_eq!(after["present"], true);
    assert_eq!(after["included"], true);

    let again = call(&layer, s, "resilience_indicators.apply", json!({}));
    assert_eq!(again["change"]["unchanged"], true);
    let nls = std::fs::read_to_string(dir.path().join(NLS_FILE)).unwrap();
    assert!(nls.contains("to-report ews-rolling-tau ["));
}

// ============================================================================
// NetLogo 7.0.4
// ============================================================================

use logos_bridge_client::protocol::NlValue;
use logos_bridge_client::{Bridge, BridgeConfig, find_netlogo_home};

const NETLOGO_VERSION: &str = "7.0.4";

const HOST: &str = r#"<?xml version="1.0" encoding="utf-8"?>
<model version="NetLogo 7.0.4" snapToGrid="true">
  <code><![CDATA[globals [ s ]

to setup
  clear-all
  reset-ticks
end

to go
  tick
end]]></code>
  <widgets>
    <view x="0" wrappingAllowedX="true" y="0" frameRate="30.0" minPycor="-2" height="54" showTickCounter="true" patchSize="10.0" fontSize="10" wrappingAllowedY="true" width="54" tickCounterLabel="ticks" maxPycor="2" updateMode="1" maxPxcor="2" minPxcor="-2"></view>
  </widgets>
  <info></info>
</model>"#;

fn bridge() -> Bridge {
    let home = find_netlogo_home(NETLOGO_VERSION).expect("NetLogo 7.0.4; set LOGOS_NETLOGO_HOME");
    let jar = std::env::var_os("LOGOS_BRIDGE_JAR")
        .map(PathBuf::from)
        .unwrap_or_else(|| repo().join("bridge/build/libs/logos-bridge-0.0.0.jar"));
    Bridge::spawn(&BridgeConfig::new(home, NETLOGO_VERSION, jar)).expect("bridge")
}

type Ws = logos_bridge_client::protocol::WorkspaceId;

fn open_host(b: &Bridge) -> (tempfile::TempDir, Ws) {
    let dir = tempfile::tempdir().unwrap();
    let mut n = Nlogox::parse(HOST).unwrap();
    let code = n.code().unwrap();
    n.set_code(&include_in_code(&code)).unwrap();
    let path = dir.path().join("Resilience-Test.nlogox");
    std::fs::write(&path, n.text()).unwrap();
    // After the model, so that the file's locals are renamed where they clash with its globals
    // (the host's global `s` is also a local name in the file).
    write_files(dir.path()).unwrap();
    let opened = b.open(&path).unwrap();
    assert!(
        opened.compiled && opened.errors.is_empty(),
        "NetLogo 7.0.4 did not compile the generated code: {:?}",
        opened.errors
    );
    b.command(opened.workspace, "setup").unwrap();
    (dir, opened.workspace)
}

fn number(b: &Bridge, ws: Ws, r: &str) -> f64 {
    match &b.observe(ws, &[r]).unwrap().values[0] {
        Ok(NlValue::Number(x)) => *x,
        other => panic!("{r}: {other:?}"),
    }
}

fn list(b: &Bridge, ws: Ws, r: &str) -> Vec<f64> {
    match &b.observe(ws, &[r]).unwrap().values[0] {
        Ok(NlValue::List(v)) => v
            .iter()
            .map(|x| match x {
                NlValue::Number(n) => *n,
                other => panic!("{r}: {other:?}"),
            })
            .collect(),
        other => panic!("{r}: {other:?}"),
    }
}

fn is_error(b: &Bridge, ws: Ws, r: &str) -> bool {
    b.observe(ws, &[r]).unwrap().values[0].is_err()
}

fn close(got: f64, want: f64, tol: f64) -> bool {
    (got - want).abs() <= tol * want.abs().max(1.0)
}

fn cases() -> Vec<(String, String, Vec<f64>)> {
    let text = std::fs::read_to_string(
        repo().join("crates/logos-capabilities/tests/resilience_indicators_fixtures/cases.tsv"),
    )
    .unwrap();
    text.lines()
        .map(|l| {
            let mut it = l.split('\t');
            let id = it.next().unwrap().to_owned();
            let expr = it.next().unwrap().to_owned();
            let want = it.next().unwrap();
            let want = if want.is_empty() {
                vec![]
            } else {
                want.split(',').map(|v| v.parse().unwrap()).collect()
            };
            (id, expr, want)
        })
        .collect()
}

/// Every case through NetLogo, in batches; returns the number compared.
fn run_cases(b: &Bridge, ws: Ws) -> usize {
    let all = cases();
    let mut checked = 0;
    for chunk in all.chunks(10) {
        let exprs: Vec<String> = chunk.iter().map(|(_, e, _)| e.clone()).collect();
        let refs: Vec<&str> = exprs.iter().map(String::as_str).collect();
        let got = b.observe(ws, &refs).unwrap();
        for ((id, _e, want), v) in chunk.iter().zip(&got.values) {
            let Ok(NlValue::List(g)) = v else {
                panic!("{id}: {v:?}")
            };
            let g: Vec<f64> = g
                .iter()
                .map(|x| match x {
                    NlValue::Number(n) => *n,
                    other => panic!("{id}: {other:?}"),
                })
                .collect();
            assert_eq!(g.len(), want.len(), "{id}");
            for (i, (x, y)) in g.iter().zip(want).enumerate() {
                if id.contains("tol-") {
                    assert!(
                        close(*x, *y, 1e-12),
                        "{id} item {i}: NetLogo {x:?}, reference {y:?}"
                    );
                } else {
                    assert_eq!(
                        x.to_bits(),
                        y.to_bits(),
                        "{id} item {i}: NetLogo {x:?}, reference {y:?}"
                    );
                }
            }
            checked += 1;
        }
    }
    checked
}

#[test]
#[ignore = "needs NetLogo 7.0.4 and the bridge jar"]
fn netlogo_matches_the_independent_reference() {
    let b = bridge();
    let (_dir, ws) = open_host(&b);
    let n = run_cases(&b, ws);
    assert_eq!(n, cases().len());
    assert!(n > 100);
    eprintln!("{n} fixture cases: exact except the ln ones (mutINFO, 1e-12)");
    b.shutdown().unwrap();
}

#[test]
#[ignore = "needs NetLogo 7.0.4 and the bridge jar"]
fn netlogo_the_indicators_draw_no_random_numbers() {
    let b = bridge();
    let (_dir, ws) = open_host(&b);
    b.command(ws, "random-seed 5").unwrap();
    let want = number(&b, ws, "random 1000000");
    b.command(ws, "random-seed 5").unwrap();
    run_cases(&b, ws);
    assert_eq!(number(&b, ws, "random 1000000"), want);
    b.shutdown().unwrap();
}

#[test]
#[ignore = "needs NetLogo 7.0.4 and the bridge jar"]
fn netlogo_small_cases_by_hand() {
    let b = bridge();
    let (_dir, ws) = open_host(&b);
    // x = 1 3 2 4: mean 2.5, d = -1.5 .5 -.5 1.5, sum d^2 = 5, sum d(i) d(i+1) = -1.75,
    // sum d^3 = 0, sum d^4 = 10.25.
    let x = "[1 3 2 4]";
    assert!(close(
        number(&b, ws, &format!("ews-uni-metric \"sd\" {x}")),
        (5.0f64 / 3.0).sqrt(),
        1e-15
    ));
    assert_eq!(
        number(&b, ws, &format!("ews-uni-metric \"ar1\" {x}")),
        -0.35
    );
    assert_eq!(number(&b, ws, &format!("ews-uni-metric \"skew\" {x}")), 0.0);
    assert!(close(
        number(&b, ws, &format!("ews-uni-metric \"kurt\" {x}")),
        1.64,
        1e-15
    ));
    assert!(close(
        number(&b, ws, &format!("ews-uni-metric \"cv\" {x}")),
        (5.0f64 / 3.0).sqrt() / 2.5,
        1e-15
    ));
    // A negative AR(1) has no return rate.
    assert_eq!(number(&b, ws, &format!("ews-uni-metric \"rr\" {x}")), 0.0);
    // 1 2 3 4 5 6: sum of d d' = 8.75 and sum d^2 = 17.5, so ar1 = 0.5 and the return rate 2.
    assert!(close(
        number(&b, ws, "ews-uni-metric \"ar1\" [1 2 3 4 5 6]"),
        0.5,
        1e-15
    ));
    assert!(close(
        number(&b, ws, "ews-uni-metric \"rr\" [1 2 3 4 5 6]"),
        2.0,
        1e-15
    ));
    // The density ratio of 1 2 3 4 5 6 is ((1 + 0.5) / (1 - 0.5))^2 = 9.
    assert!(close(
        number(&b, ws, "ews-uni-metric \"dr\" [1 2 3 4 5 6]"),
        9.0,
        1e-15
    ));
    // Kendall's tau-b.
    assert_eq!(number(&b, ws, "ews-kendall-tau [1 2 3]"), 1.0);
    assert_eq!(number(&b, ws, "ews-kendall-tau [3 2 1]"), -1.0);
    assert!(close(
        number(&b, ws, "ews-kendall-tau [1 1 2]"),
        2.0 / 6.0f64.sqrt(),
        1e-15
    ));
    // Rolling: windows of round(8 * 50 / 100) = 4 values.
    assert_eq!(
        list(
            &b,
            ws,
            "ews-rolling-values [1 2 4 8 16 32 64 128] \"sd\" 50"
        )
        .len(),
        5
    );
    assert_eq!(
        number(&b, ws, "ews-rolling-tau [1 2 4 8 16 32 64 128] \"sd\" 50"),
        1.0
    );
    // Expanding z: 1 2 4 -> 0, (2 - 1.5) / sd[1 2], (4 - 7/3) / sd[1 2 4].
    let z = list(&b, ws, "ews-expanding-z [1 2 4]");
    assert_eq!(z[0], 0.0);
    assert!(close(z[1], 0.5 / (0.5f64).sqrt(), 1e-15));
    assert!(close(
        z[2],
        (4.0 - 7.0 / 3.0) / (7.0f64 / 3.0).sqrt(),
        1e-13
    ));
    // The consecutive rule keeps only the second of two signals in a row.
    assert_eq!(
        list(&b, ws, "ews-signals (list 0 1.5 2.5 3) 2 \"one\""),
        [0.0, 0.0, 1.0, 1.0]
    );
    assert_eq!(
        list(&b, ws, "ews-warnings (list 0 0 1 1) true"),
        [0.0, 0.0, 0.0, 1.0]
    );
    assert_eq!(
        list(&b, ws, "ews-warnings (list 0 1 0 1) true"),
        [0.0, 0.0, 0.0, 0.0]
    );
    assert_eq!(
        list(&b, ws, "ews-signals (list -3 3 0) 2 \"two\""),
        [1.0, 1.0, 0.0]
    );
    assert_eq!(
        list(&b, ws, "ews-composite (list [1 2 3] [10 20 30])"),
        [11.0, 22.0, 33.0]
    );
    // Multivariate: meanSD of two series is the mean of their SDs, maxSD the larger.
    let two = "(list [1 3 2 5 4 6] [2 1 4 3 6 5])";
    let sd1 = number(&b, ws, "ews-sd [1 3 2 5 4 6]");
    let sd2 = number(&b, ws, "ews-sd [2 1 4 3 6 5]");
    assert!(close(
        number(&b, ws, &format!("ews-multi-metric \"meanSD\" {two}")),
        (sd1 + sd2) / 2.0,
        1e-15
    ));
    assert_eq!(
        number(&b, ws, &format!("ews-multi-metric \"maxSD\" {two}")),
        sd1.max(sd2)
    );
    // A linear detrend leaves a straight line with no residual.
    let r = list(&b, ws, "ews-detrend-linear [2 4 6 8 10]");
    assert!(r.iter().all(|v| v.abs() < 1e-12));
    b.shutdown().unwrap();
}

#[test]
#[ignore = "needs NetLogo 7.0.4 and the bridge jar"]
fn netlogo_refuses_what_it_cannot_compute() {
    let b = bridge();
    let (_dir, ws) = open_host(&b);
    for r in [
        "ews-uni-metric \"nope\" [1 2 3 4 5]",
        "ews-uni-metric \"sd\" [1 2 3]",
        "ews-rolling-values [1 2 3 4 5 6 7 8] \"sd\" 10",
        "ews-expanding-values [1 2 3 4 5 6] \"sd\" 3",
        "ews-expanding-values [1 2 3 4 5 6] \"sd\" 7",
        "ews-multi-metric \"meanSD\" (list [1 2 3 4 5 6])",
        "ews-multi-metric \"nope\" (list [1 3 2 5 4 6] [2 1 4 3 6 5])",
        "ews-multi-metric \"eigenMAF\" (list [1 1 1 1 1 1 1 1] [2 1 4 3 6 5 7 9])",
        "ews-multi-metric \"meanSD\" (list [1 3 2] [2 1 4])",
        // mutINFO needs a value per bin: a window of 4 values passes the variables + 1 rule
        // (2 variables) but cannot fill 5 bins.
        "ews-multi-metric \"mutINFO\" (list [1 2 3 4] [4 3 1 2])",
        "ews-rank-bins [1 2 3 4] 5",
    ] {
        assert!(is_error(&b, ws, r), "{r}");
    }
    b.shutdown().unwrap();
}

#[test]
#[ignore = "needs NetLogo 7.0.4 and the bridge jar"]
fn netlogo_known_behavior_of_the_signals() {
    let b = bridge();
    let (_dir, ws) = open_host(&b);
    // White noise: the rolling tau of every indicator averages near 0 over many series.
    let mut sum = 0.0;
    let runs = 30;
    for seed in 1..=runs {
        b.command(
            ws,
            &format!("random-seed {seed} set s ews-ar1-series 200 0 1"),
        )
        .unwrap();
        sum += number(&b, ws, "ews-rolling-tau s \"ar1\" 50");
    }
    let mean = sum / runs as f64;
    eprintln!("white noise: mean rolling tau of ar1 over {runs} series {mean:.3}");
    assert!(mean.abs() < 0.2, "{mean}");
    // A rising AR(1) coefficient: positive tau for ar1 and sd, in every one of several series.
    for seed in 1..=5 {
        b.command(
            ws,
            &format!("random-seed {seed} set s ews-drifting-ar1 300 0.05 0.95 1"),
        )
        .unwrap();
        let t_ar = number(&b, ws, "ews-rolling-tau s \"ar1\" 50");
        let t_sd = number(&b, ws, "ews-rolling-tau s \"sd\" 50");
        eprintln!("seed {seed}: tau ar1 {t_ar:.3}, sd {t_sd:.3}");
        assert!(t_ar > 0.3, "seed {seed}: ar1 {t_ar}");
        assert!(t_sd > 0.3, "seed {seed}: sd {t_sd}");
    }
    // The expanding window warns late, not early, in a slowing series.
    b.command(ws, "random-seed 3 set s ews-drifting-ar1 300 0.05 0.95 1")
        .unwrap();
    let w = list(
        &b,
        ws,
        "ews-expanding-warnings s (list \"ar1\" \"sd\") 50 2 \"one\" true",
    );
    let n = w.len();
    let first_half: f64 = w[..n / 2].iter().sum();
    let second_half: f64 = w[n / 2..].iter().sum();
    eprintln!("expanding warnings: {first_half} in the first half, {second_half} in the second");
    assert!(second_half >= first_half);
    b.shutdown().unwrap();
}

#[test]
#[ignore = "needs NetLogo 7.0.4 and the bridge jar"]
fn netlogo_same_seed_same_numbers_and_the_permutation_leaves_the_callers_generator_alone() {
    let b = bridge();
    let (_dir, ws) = open_host(&b);
    let run = "random-seed 11 set s ews-drifting-ar1 200 0.05 0.95 1";
    b.command(ws, run).unwrap();
    let t1 = number(&b, ws, "ews-rolling-tau s \"ar1\" 50");
    let sh1 = list(&b, ws, "ews-permutation-taus s \"ar1\" 50 5 99");
    b.command(ws, run).unwrap();
    assert_eq!(t1, number(&b, ws, "ews-rolling-tau s \"ar1\" 50"));
    assert_eq!(sh1, list(&b, ws, "ews-permutation-taus s \"ar1\" 50 5 99"));
    // A different seed gives different copies.
    assert_ne!(sh1, list(&b, ws, "ews-permutation-taus s \"ar1\" 50 5 100"));
    // The shuffles ran in local randomness: the next draw is the same with or without them.
    b.command(
        ws,
        "random-seed 5 let x ews-permutation-taus s \"sd\" 50 3 1",
    )
    .unwrap();
    let with = number(&b, ws, "random 1000000");
    b.command(ws, "random-seed 5").unwrap();
    let without = number(&b, ws, "random 1000000");
    assert_eq!(with, without);
    // The rising series scores above its shuffles. (Rolling windows overlap heavily, so the shuffled
    // taus are widely spread and the score is modest.)
    let score = number(&b, ws, "ews-permutation-score s \"ar1\" 50 40 3");
    let p = number(&b, ws, "ews-permutation-p s \"ar1\" 50 40 3");
    eprintln!("permutation score {score:.3}, p {p:.3}");
    assert!(score > 1.0, "score {score}");
    assert!(p < 0.25, "p {p}");
    b.shutdown().unwrap();
}

// ============================================================================
// The R package EWSmethods (MIT license), run as a black box on its bundled simTransComms data
// ============================================================================

fn csv(name: &str) -> Vec<Vec<String>> {
    let path = repo()
        .join("crates/logos-capabilities/tests/ewsmethods_fixtures")
        .join(name);
    std::fs::read_to_string(path)
        .unwrap()
        .lines()
        .skip(1)
        .map(|l| {
            l.split(',')
                .map(|v| v.trim_matches('"').to_owned())
                .collect()
        })
        .collect()
}

fn lit(v: &[f64]) -> String {
    let items: Vec<String> = v.iter().map(|x| format!("{x:.8}")).collect();
    format!("[{}]", items.join(" "))
}

/// The column of a file as numbers (NA as None).
fn col(rows: &[Vec<String>], i: usize) -> Vec<Option<f64>> {
    rows.iter().map(|r| r[i].parse().ok()).collect()
}

fn near(got: f64, want: f64, tol: f64) -> bool {
    (got - want).abs() <= tol * want.abs().max(1.0)
}

#[test]
#[ignore = "needs NetLogo 7.0.4 and the bridge jar"]
fn netlogo_agrees_with_the_r_package_on_simtranscomms() {
    let b = bridge();
    let (_dir, ws) = open_host(&b);
    let data = csv("data.csv");
    let spp = |k: usize| -> Vec<f64> { col(&data, k).into_iter().map(Option::unwrap).collect() };
    let x = spp(3); // species 3
    let cols: Vec<Vec<f64>> = (1..=5).map(spp).collect();
    b.command(ws, &format!("set s {}", lit(&x))).unwrap();
    let cols_lit = format!(
        "(list {})",
        cols.iter().map(|c| lit(c)).collect::<Vec<_>>().join(" ")
    );
    let mut compared = 0usize;
    let mut worst = 0.0f64;
    let mut check = |label: &str, got: f64, want: f64, tol: f64| {
        let e = (got - want).abs() / want.abs().max(1.0);
        worst = worst.max(e);
        assert!(near(got, want, tol), "{label}: NetLogo {got:?}, R {want:?}");
        compared += 1;
    };

    // Univariate, rolling window of 50 percent: every window of every indicator, and tau.
    let raw = csv("uni_roll_raw.csv");
    let tau = csv("uni_roll_tau.csv");
    for (i, (r_name, name)) in [
        (1, "ar1"),
        (2, "sd"),
        (3, "cv"),
        (4, "skew"),
        (5, "kurt"),
        (6, "rr"),
        (7, "dr"),
    ]
    .iter()
    .enumerate()
    {
        let want: Vec<f64> = col(&raw, *r_name).into_iter().map(Option::unwrap).collect();
        let mut got = list(&b, ws, &format!("ews-rolling-values s \"{name}\" 50"));
        // The R package's rolling skewness is the absolute value of the skewness.
        if *name == "skew" {
            got = got.iter().map(|v| v.abs()).collect();
        }
        assert_eq!(got.len(), want.len(), "{name}");
        for (k, (g, w)) in got.iter().zip(&want).enumerate() {
            check(&format!("{name} window {k}"), *g, *w, 1e-10);
        }
        let want_tau: f64 = tau[0][i].parse().unwrap();
        let got_tau = if *name == "skew" {
            number(
                &b,
                ws,
                &format!("ews-kendall-tau map [ v -> abs v ] ews-rolling-values s \"{name}\" 50"),
            )
        } else {
            number(&b, ws, &format!("ews-rolling-tau s \"{name}\" 50"))
        };
        check(&format!("tau {name}"), got_tau, want_tau, 1e-12);
    }

    // Univariate, expanding window (burn-in 50): the strength of single indicators and of two
    // composites. R's column is NA for the first row.
    let exp = csv("uni_exp.csv");
    for (code, names) in [
        ("ar1", "\"ar1\""),
        ("SD", "\"sd\""),
        ("cv", "\"cv\""),
        ("skew", "\"skew\""),
        ("kurt", "\"kurt\""),
        ("SD + ar1", "\"sd\" \"ar1\""),
        ("ar1 + cv + kurt + skew", "\"ar1\" \"cv\" \"kurt\" \"skew\""),
    ] {
        let rows: Vec<Vec<String>> = exp.iter().filter(|r| r[1] == code).cloned().collect();
        let want: Vec<f64> = col(&rows, 2)
            .into_iter()
            .map(|v| v.unwrap_or(0.0))
            .collect();
        let got = list(
            &b,
            ws,
            &format!("ews-expanding-strength s (list {names}) 50"),
        );
        assert_eq!(got.len(), want.len(), "{code}");
        for (k, (g, w)) in got.iter().zip(&want).enumerate() {
            check(&format!("strength {code} {k}"), *g, *w, 1e-9);
        }
        // Where R crosses the 2-sigma threshold, so does the signal.
        let crossed: Vec<f64> = col(&rows, 3).into_iter().map(Option::unwrap).collect();
        let sig = list(
            &b,
            ws,
            &format!("ews-signals ews-expanding-strength s (list {names}) 50 2 \"one\""),
        );
        assert_eq!(sig, crossed, "threshold crossings of {code}");
    }

    // Multivariate: all twelve indicators, rolling and expanding.
    let mraw = csv("multi_roll_raw.csv");
    let mtau = csv("multi_roll_tau.csv");
    let header = [
        "meanAR", "maxAR", "meanSD", "maxSD", "eigenMAF", "mafAR", "mafSD", "pcaAR", "pcaSD",
        "eigenCOV", "maxCOV", "mutINFO",
    ];
    let mexp = csv("multi_exp.csv");
    for (i, name) in header.iter().enumerate() {
        let want: Vec<f64> = col(&mraw, i + 1).into_iter().map(Option::unwrap).collect();
        let got = list(
            &b,
            ws,
            &format!("ews-multi-rolling-values {cols_lit} \"{name}\" 50"),
        );
        assert_eq!(got.len(), want.len(), "{name}");
        for (k, (g, w)) in got.iter().zip(&want).enumerate() {
            check(&format!("multi {name} window {k}"), *g, *w, 1e-9);
        }
        let want_tau: f64 = mtau[0][i].parse().unwrap();
        check(
            &format!("multi tau {name}"),
            number(
                &b,
                ws,
                &format!("ews-multi-rolling-tau {cols_lit} \"{name}\" 50"),
            ),
            want_tau,
            1e-12,
        );
        let rows: Vec<Vec<String>> = mexp.iter().filter(|r| r[1] == *name).cloned().collect();
        let want: Vec<f64> = col(&rows, 2)
            .into_iter()
            .map(|v| v.unwrap_or(0.0))
            .collect();
        let got = list(
            &b,
            ws,
            &format!("ews-multi-expanding-strength {cols_lit} \"{name}\" 50"),
        );
        assert_eq!(got.len(), want.len(), "{name}");
        for (k, (g, w)) in got.iter().zip(&want).enumerate() {
            check(&format!("multi strength {name} {k}"), *g, *w, 1e-8);
        }
    }
    eprintln!(
        "{compared} values agree with EWSmethods 1.3.4 (worst relative difference {worst:.2e})"
    );
    b.shutdown().unwrap();
}

/// The bin rule of the R package infotheo (`discEF`) on small columns worked out by hand: sorted
/// values, `n div 5` and `n mod 5`, edges at sorted positions, last edge the maximum + 0.01.
#[test]
#[ignore = "needs NetLogo 7.0.4 and the bridge jar"]
fn netlogo_mutinfo_bins_follow_the_equal_frequency_rule() {
    let b = bridge();
    let (_dir, ws) = open_host(&b);
    // A window length that is not a multiple of 5: n = 7 has freq 1 and md 2, so the edges are the
    // sorted values at positions 1, 2, 2 and 3, and the last bin takes the rest (bin 2 stays empty).
    assert_eq!(
        list(&b, ws, "ews-rank-bins [1 2 3 4 5 6 7] 5"),
        [0.0, 0.0, 1.0, 3.0, 4.0, 4.0, 4.0]
    );
    // The same column in another order gets the same bins by value.
    assert_eq!(
        list(&b, ws, "ews-rank-bins [7 3 1 5 2 6 4] 5"),
        [4.0, 1.0, 0.0, 4.0, 0.0, 4.0, 3.0]
    );
    // Tied values: equal values share a bin (a rank rule would split the five 1s and the five 2s).
    assert_eq!(
        list(&b, ws, "ews-rank-bins [1 1 1 1 1 2 2 2 2 2] 5"),
        [0.0, 0.0, 0.0, 0.0, 0.0, 2.0, 2.0, 2.0, 2.0, 2.0]
    );
    // Ties and a length that is not a multiple of 5 together (freq 2, md 2).
    assert_eq!(
        list(&b, ws, "ews-rank-bins [3 1 2 3 3 1 2 2 3 1 2 3] 5"),
        [3.0, 0.0, 1.0, 3.0, 3.0, 0.0, 1.0, 1.0, 3.0, 0.0, 1.0, 3.0]
    );
    // A constant column falls entirely into the first bin.
    assert_eq!(list(&b, ws, "ews-rank-bins [4 4 4 4 4 4 4 4] 5"), [0.0; 8]);
    b.shutdown().unwrap();
}

#[test]
#[ignore = "needs NetLogo 7.0.4 and the bridge jar"]
fn netlogo_mutinfo_small_cases() {
    let b = bridge();
    let (_dir, ws) = open_host(&b);
    // Five values, one per bin, perfectly dependent: five equally likely joint states, so the
    // multi-information is ln 5 (marginals ln 5 each, joint ln 5).
    let got = number(
        &b,
        ws,
        "ews-multi-metric \"mutINFO\" (list [1 2 3 4 5] [5 4 3 2 1])",
    );
    assert!(close(got, 5f64.ln(), 1e-14), "{got}");
    // A constant column carries no information and adds nothing.
    let got = number(
        &b,
        ws,
        "ews-multi-metric \"mutINFO\" (list [3 3 3 3 3 3 3 3 3 3] [1 4 2 8 5 7 3 6 9 10])",
    );
    assert!(got.abs() < 1e-12, "{got}");
    // Two columns made of the same tied values are as dependent as their one column's entropy:
    // five 1s and five 2s fall into bins 0 and 2, half each, so the multi-information is ln 2.
    let got = number(
        &b,
        ws,
        "ews-multi-metric \"mutINFO\" (list [1 1 1 1 1 2 2 2 2 2] [1 1 1 1 1 2 2 2 2 2])",
    );
    assert!(close(got, 2f64.ln(), 1e-14), "{got}");
    b.shutdown().unwrap();
}

/// Windows of `mutinfo_infotheo.tsv`: the values `infotheo::multiinformation(infotheo::discretize(w,
/// nbins = 5), method = "emp")` gave in R (the call EWSmethods makes), against this library.
#[test]
#[ignore = "needs NetLogo 7.0.4 and the bridge jar"]
fn netlogo_mutinfo_matches_infotheo_windows() {
    let b = bridge();
    let (_dir, ws) = open_host(&b);
    let path = repo().join(
        "crates/logos-capabilities/tests/resilience_indicators_fixtures/mutinfo_infotheo.tsv",
    );
    let text = std::fs::read_to_string(path).unwrap();
    let mut n = 0;
    for line in text
        .lines()
        .filter(|l| !l.starts_with('#') && !l.is_empty())
    {
        let f: Vec<&str> = line.split('\t').collect();
        assert_eq!(f.len(), 7, "{line}");
        let cols: Vec<String> = f[2..6].iter().map(|c| format!("[{c}]")).collect();
        let want: f64 = f[6].parse().unwrap();
        let got = number(
            &b,
            ws,
            &format!("ews-multi-metric \"mutINFO\" (list {})", cols.join(" ")),
        );
        assert!(
            (got - want).abs() < 1e-12,
            "{}: got {got}, R gave {want}",
            f[0]
        );
        n += 1;
    }
    assert!(n >= 10);
    b.shutdown().unwrap();
}

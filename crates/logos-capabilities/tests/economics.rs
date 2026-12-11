//! The economics paradigms library (`economics.*`): the capabilities on a copy of AA4 and, in NetLogo
//! 7.0.4, that the generated code compiles, gives exactly the numbers of an independent Python
//! reference (`tests/economics_fixtures/economics_ref.py`, 1186 cases in `cases.tsv`), reproduces
//! the published relations of Battiston et al. (2007) and Kiyotaki and Moore (1997), and draws random
//! numbers only where the catalog says so.
//!
//! The NetLogo tests are ignored by default because they need NetLogo 7.0.4 and the bridge jar
//! (`LOGOS_BRIDGE_JAR`, or `bridge/build/libs/logos-bridge-0.0.0.jar` in the repository):
//!
//! ```text
//! cargo test -p logos-capabilities --test economics -- --ignored --test-threads=1
//! ```

use std::path::{Path, PathBuf};

use logos_capabilities::economics::*;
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
fn the_catalog_has_five_paradigms_cites_their_sources_and_names_only_reporters_the_file_has() {
    let c = catalog();
    assert_eq!(c.id, "economics");
    assert_eq!(c.file, "economics-paradigms.nls");
    assert_ne!(
        c.file, "economics.nls",
        "that name is the Circular Financing model's"
    );
    let ids: Vec<&str> = c.paradigms.iter().map(|p| p.id.as_str()).collect();
    assert_eq!(
        ids,
        [
            "strategic-reporting",
            "directed-ties",
            "true-and-reported-payoff",
            "credit-chain-bankruptcy",
            "collateral-borrowing"
        ]
    );
    let refs = |id: &str| {
        c.paradigms
            .iter()
            .find(|p| p.id == id)
            .unwrap()
            .references
            .join("\n")
    };
    for needle in ["Becker", "1968", "Journal of Political Economy", "76(2)"] {
        assert!(refs("strategic-reporting").contains(needle), "{needle}");
    }
    for needle in [
        "Battiston",
        "Delli Gatti",
        "Stiglitz",
        "2007",
        "Journal of Economic Dynamics and Control",
        "31(6)",
        "2061-2084",
    ] {
        assert!(refs("credit-chain-bankruptcy").contains(needle), "{needle}");
    }
    for needle in [
        "Kiyotaki",
        "Moore",
        "1997",
        "105(2)",
        "211-248",
        "Arslan",
        "Caverzasi",
        "2016",
        "Journal of Artificial Societies and Social Simulation",
        "19(1)",
    ] {
        assert!(refs("collateral-borrowing").contains(needle), "{needle}");
    }
    // The constructed paradigms cite no paper; each catalog paradigm marks what is published.
    assert!(refs("directed-ties").is_empty());
    assert!(refs("true-and-reported-payoff").is_empty());
    for p in &c.paradigms {
        assert!(!p.method.is_empty() && !p.limits.is_empty(), "{}", p.id);
        for r in &p.reporters {
            assert!(
                r.source == "published" || r.source == "constructed",
                "{}",
                r.name
            );
            if p.status == "constructed" {
                assert_eq!(r.source, "constructed", "{}", r.name);
            }
        }
    }
    // Values read only through a summarizing fetch tool carry the mark into the catalog.
    let km = c
        .paradigms
        .iter()
        .find(|p| p.id == "collateral-borrowing")
        .unwrap();
    assert!(km.verify.join(" ").contains("CAR* 0.12"));

    // Catalog and file name exactly the same reporters.
    let nls = generate_nls();
    let in_file = reporter_names(&nls);
    let mut in_catalog: Vec<String> = c
        .paradigms
        .iter()
        .flat_map(|p| p.reporters.iter().map(|r| r.name.clone()))
        .collect();
    in_catalog.push("ecp-sum".into());
    let mut a = in_file.clone();
    a.sort();
    in_catalog.sort();
    assert_eq!(a, in_catalog);
    for r in c.paradigms.iter().flat_map(|p| &p.reporters) {
        let line = nls
            .lines()
            .find(|l| l.starts_with(&format!("to-report {} ", r.name)))
            .unwrap();
        let args = line.split_once('[').unwrap().1.trim_end_matches(']').trim();
        let want: Vec<&str> = args.split_whitespace().collect();
        assert_eq!(want, r.arguments, "arguments of {}", r.name);
    }
    // Every name the file defines starts `ecp-`.
    for n in &in_file {
        assert!(n.starts_with("ecp-"), "{n}");
        assert!(
            !n.starts_with("econ-"),
            "{n} clashes with the Circular Financing names"
        );
    }
    // Random draws are exactly the reporters marked, and they are the only ones that call random-float.
    let drawing: Vec<String> = c
        .paradigms
        .iter()
        .flat_map(|p| &p.reporters)
        .filter(|r| r.draws_random_numbers)
        .map(|r| r.name.clone())
        .collect();
    assert_eq!(
        drawing,
        [
            "ecp-draw-detection",
            "ecp-assign-partners",
            "ecp-bat-prices"
        ]
    );
}

#[test]
fn the_file_declares_nothing_and_uses_only_exact_operations() {
    let nls = generate_nls();
    for line in nls.lines() {
        let code = line.split(';').next().unwrap().trim();
        for kw in [
            "globals",
            "breed",
            "directed-link-breed",
            "undirected-link-breed",
            "patches-own",
            "turtles-own",
            "links-own",
        ] {
            assert!(!code.starts_with(kw), "the file declares {kw}: {line}");
        }
        assert!(!code.contains("-own ["), "{line}");
        assert!(!code.contains('^'), "{line}");
        // Only exactly rounded operations: no exp, ln, trigonometry, or library sums and means.
        for tok in code.split(|c: char| !(c.is_alphanumeric() || c == '-' || c == '?')) {
            assert!(
                ![
                    "exp",
                    "ln",
                    "log",
                    "sin",
                    "cos",
                    "tan",
                    "atan",
                    "sum",
                    "mean",
                    "variance",
                    "standard-deviation",
                    "median"
                ]
                .contains(&tok),
                "{tok} in {line}"
            );
        }
    }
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
    let listed = call(&layer, s, "economics.list", json!({}));
    assert_eq!(listed["id"], "economics");
    assert_eq!(listed["paradigms"].as_array().unwrap().len(), 5);
    let before = call(&layer, s, "economics.read", json!({}));
    assert_eq!(before["present"], false);
    assert_eq!(before["included"], false);

    let applied = call(&layer, s, "economics.apply", json!({}));
    assert_eq!(applied["change"]["unchanged"], false);
    assert!(dir.path().join(NLS_FILE).is_file());
    let code = Nlogox::parse(std::fs::read_to_string(dir.path().join(MODEL)).unwrap())
        .unwrap()
        .code()
        .unwrap();
    assert!(code.contains("\"economics-paradigms.nls\""));
    let after = call(&layer, s, "economics.read", json!({}));
    assert_eq!(after["present"], true);
    assert_eq!(after["included"], true);

    let again = call(&layer, s, "economics.apply", json!({}));
    assert_eq!(again["change"]["unchanged"], true);
    assert!(dir.path().join(NLS_FILE).is_file());
}

#[test]
fn the_feature_row_names_the_file_and_the_capability() {
    let f = logos_capabilities::features::feature(
        logos_capabilities::features::Target::NetLogo,
        "economics-library",
    )
    .expect("the economics-library feature");
    assert_eq!(f.files, ["economics-paradigms.nls"]);
    assert_eq!(f.capabilities, ["economics.apply"]);
}

// ============================================================================
// NetLogo 7.0.4
// ============================================================================

use logos_bridge_client::protocol::NlValue;
use logos_bridge_client::{Bridge, BridgeConfig, find_netlogo_home};

const NETLOGO_VERSION: &str = "7.0.4";

const HOST: &str = r#"<?xml version="1.0" encoding="utf-8"?>
<model version="NetLogo 7.0.4" snapToGrid="true">
  <code><![CDATA[breed [ suppliers supplier ]
breed [ customers customer ]
directed-link-breed [ supplies supply ]
suppliers-own [ cash ]
customers-own [ liquidity ]
globals [ learned-value ]

to setup
  clear-all
  reset-ticks
end

to go
  tick
end

to-report flat [ x ]
  if is-list? x [
    let out []
    foreach x [ y -> set out sentence out flat y ]
    report out
  ]
  if is-boolean? x [ report ifelse-value x [ [ 1 ] ] [ [ 0 ] ] ]
  if is-string? x [ report [] ]
  report (list x)
end

to make-world [ ns nc ]
  clear-all
  create-suppliers ns [ set cash 10 + who ]
  create-customers nc [ set liquidity 100 + 2 * who ]
end

to link-them [ pairs ]
  foreach pairs [ p -> ask first p [ create-supply-to last p ] ]
end

;; A learner that smooths the payoff it is given.
to learn [ payoff ]
  set learned-value 0.8 * learned-value + 0.2 * payoff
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
    let path = dir.path().join("Economics-Test.nlogox");
    std::fs::write(&path, n.text()).unwrap();
    // After the model, so that the file's locals are renamed where they clash with its names.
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

fn num(v: &NlValue, what: &str) -> f64 {
    match v {
        NlValue::Number(x) => *x,
        other => panic!("{what}: {other:?}"),
    }
}

fn number(b: &Bridge, ws: Ws, r: &str) -> f64 {
    match &b.observe(ws, &[r]).unwrap().values[0] {
        Ok(v) => num(v, r),
        other => panic!("{r}: {other:?}"),
    }
}

fn numbers(b: &Bridge, ws: Ws, r: &str) -> Vec<f64> {
    match &b.observe(ws, &[r]).unwrap().values[0] {
        Ok(NlValue::List(v)) => v.iter().map(|x| num(x, r)).collect(),
        other => panic!("{r}: {other:?}"),
    }
}

fn is_error(b: &Bridge, ws: Ws, r: &str) -> bool {
    b.observe(ws, &[r]).unwrap().values[0].is_err()
}

fn cases() -> Vec<(String, String, Vec<f64>)> {
    let text = std::fs::read_to_string(
        repo().join("crates/logos-capabilities/tests/economics_fixtures/cases.tsv"),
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
    for chunk in all.chunks(100) {
        let exprs: Vec<String> = chunk.iter().map(|(_, e, _)| format!("flat {e}")).collect();
        let refs: Vec<&str> = exprs.iter().map(String::as_str).collect();
        let got = b.observe(ws, &refs).unwrap();
        for ((id, e, want), v) in chunk.iter().zip(&got.values) {
            let Ok(NlValue::List(g)) = v else {
                panic!("{id} {e}: {v:?}")
            };
            let g: Vec<f64> = g.iter().map(|x| num(x, id)).collect();
            assert_eq!(g.len(), want.len(), "{id}: {e}");
            for (i, (x, y)) in g.iter().zip(want).enumerate() {
                assert_eq!(
                    x.to_bits(),
                    y.to_bits(),
                    "{id} item {i}: NetLogo {x:?}, reference {y:?} ({e})"
                );
            }
            checked += 1;
        }
    }
    checked
}

#[test]
#[ignore = "needs NetLogo 7.0.4 and the bridge jar"]
fn netlogo_matches_the_independent_reference_bit_for_bit() {
    let b = bridge();
    let (_dir, ws) = open_host(&b);
    let n = run_cases(&b, ws);
    assert_eq!(n, cases().len());
    assert!(n > 1000);
    eprintln!("{n} fixture cases identical to the last bit");
    b.shutdown().unwrap();
}

#[test]
#[ignore = "needs NetLogo 7.0.4 and the bridge jar"]
fn netlogo_the_fixture_reporters_draw_no_random_numbers() {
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
fn netlogo_refuses_what_it_cannot_compute() {
    let b = bridge();
    let (_dir, ws) = open_host(&b);
    for r in [
        "ecp-payoff-record 1 2 \"honest\"",
        "ecp-percent-of 1 0",
        "ecp-belief-honest [0 0]",
        "ecp-best-index []",
        "ecp-weighted-mean [1 2] [1]",
        "ecp-scale-by-partner 1 1 0",
        "ecp-bat-parameter \"nope\"",
        "ecp-bat-critical-price 1 1 0 0.2",
        "ecp-bat-bankruptcy-probability 1 0",
        "ecp-bat-costs 0.35 0.35 [1 2] [1] [1 1] 1",
        "ecp-bat-chain [1 1] [1 1] [[[1 1]] [[0 1]]] [1 2] [0 0] 0.35 0.2",
        "ecp-bat-chain [1 1] [1 1] [[[5 1]] [[-1 1]]] [1 2] [0 0] 0.35 0.2",
        "ecp-km-limit 1 1 0 0",
        "ecp-km-price-capitalized 1 1",
        "ecp-km-demand 0.5 1 2 1.05 1 1",
        "ecp-km-response 0.1 0 1.05",
        "ecp-arslan-parameter \"nope\"",
        "ecp-car-capacity 1 1 0",
        "ecp-pro-rata [1 2] -1",
    ] {
        assert!(is_error(&b, ws, r), "{r} should be an error");
    }
    b.shutdown().unwrap();
}

#[test]
#[ignore = "needs NetLogo 7.0.4 and the bridge jar"]
fn netlogo_the_random_reporters_are_deterministic_and_in_range() {
    let b = bridge();
    let (_dir, ws) = open_host(&b);
    // Prices: the paper's uniform [1 - delta, 1 + delta], one draw each from the caller's generator.
    b.command(ws, "random-seed 17").unwrap();
    let p1 = numbers(&b, ws, "ecp-bat-prices 50 0.2");
    b.command(ws, "random-seed 17").unwrap();
    let p2 = numbers(&b, ws, "ecp-bat-prices 50 0.2");
    assert_eq!(p1, p2);
    assert_eq!(p1.len(), 50);
    assert!(p1.iter().all(|&x| (0.8..=1.2).contains(&x)));
    b.command(ws, "random-seed 17").unwrap();
    let by_hand = numbers(&b, ws, "n-values 50 [ 0.8 + random-float 0.4 ]");
    assert_eq!(p1, by_hand);
    // Detection: certain at 1, never at 0, one draw each.
    b.command(ws, "random-seed 3").unwrap();
    assert!(
        matches!(b.observe(ws, &["n-values 200 [ ecp-draw-detection 1 ]"]).unwrap().values[0].as_ref().unwrap(), NlValue::List(v) if v.iter().all(|x| matches!(x, NlValue::Boolean(true))))
    );
    assert!(
        matches!(b.observe(ws, &["n-values 200 [ ecp-draw-detection 0 ]"]).unwrap().values[0].as_ref().unwrap(), NlValue::List(v) if v.iter().all(|x| matches!(x, NlValue::Boolean(false))))
    );
    b.command(ws, "random-seed 3").unwrap();
    let hits = number(
        &b,
        ws,
        "length filter [ x -> x ] n-values 2000 [ ecp-draw-detection 0.25 ]",
    );
    assert!((hits / 2000.0 - 0.25).abs() < 0.04, "{hits}");
    b.shutdown().unwrap();
}

#[test]
#[ignore = "needs NetLogo 7.0.4 and the bridge jar"]
fn netlogo_directed_ties_read_the_other_sides_state() {
    let b = bridge();
    let (_dir, ws) = open_host(&b);
    b.command(ws, "random-seed 9 make-world 5 8").unwrap();
    b.command(ws, "link-them ecp-assign-partners suppliers customers 3")
        .unwrap();
    // Each supplier has exactly three different customers; links are directed supplier to customer.
    assert_eq!(number(&b, ws, "count supplies"), 15.0);
    assert_eq!(
        numbers(
            &b,
            ws,
            "sort remove-duplicates [ count out-link-neighbors ] of suppliers"
        ),
        vec![3.0]
    );
    // A supplier reads its customers' liquidity in who order.
    let got = numbers(
        &b,
        ws,
        "[ ecp-partner-values out-link-neighbors [ p -> [liquidity] of p ] ] of supplier 0",
    );
    let want = numbers(
        &b,
        ws,
        "[ map [ p -> [liquidity] of p ] sort out-link-neighbors ] of supplier 0",
    );
    assert_eq!(got, want);
    assert_eq!(got.len(), 3);
    // A customer reads its suppliers' cash through its in-links, and the share at a gate.
    let got = number(
        &b,
        ws,
        "[ ecp-share-at-least (ecp-partner-values in-link-neighbors [ p -> [cash] of p ]) 12 ] of max-one-of customers [ count in-link-neighbors ]",
    );
    let want = number(
        &b,
        ws,
        "[ (count in-link-neighbors with [ cash >= 12 ]) / count in-link-neighbors ] of max-one-of customers [ count in-link-neighbors ]",
    );
    assert_eq!(got, want);
    // The same seed gives the same ties.
    b.command(ws, "random-seed 9 make-world 5 8").unwrap();
    let first = numbers(
        &b,
        ws,
        "map [ p -> [who] of last p ] ecp-assign-partners suppliers customers 3",
    );
    b.command(ws, "random-seed 9 make-world 5 8").unwrap();
    let second = numbers(
        &b,
        ws,
        "map [ p -> [who] of last p ] ecp-assign-partners suppliers customers 3",
    );
    assert_eq!(first, second);
    // Fewer targets than k: every target once.
    b.command(ws, "make-world 2 2").unwrap();
    assert_eq!(
        number(&b, ws, "length ecp-assign-partners suppliers customers 5"),
        4.0
    );
    b.shutdown().unwrap();
}

#[test]
#[ignore = "needs NetLogo 7.0.4 and the bridge jar"]
fn netlogo_the_learned_payoff_is_the_one_the_basis_names() {
    let b = bridge();
    let (_dir, ws) = open_host(&b);
    // A learner given the learned payoff of a firm that overstates its payoff by 5 each period.
    b.command(
        ws,
        "set learned-value 0 repeat 40 [ learn ecp-learned-payoff ecp-payoff-record 10 15 \"true\" ]",
    )
    .unwrap();
    let from_true = number(&b, ws, "learned-value");
    b.command(
        ws,
        "set learned-value 0 repeat 40 [ learn ecp-learned-payoff ecp-payoff-record 10 15 \"reported\" ]",
    )
    .unwrap();
    let from_reported = number(&b, ws, "learned-value");
    assert!((from_true - 10.0).abs() < 0.01, "{from_true}");
    assert!((from_reported - 15.0).abs() < 0.01, "{from_reported}");
    assert_eq!(
        number(&b, ws, "ecp-payoff-gap ecp-payoff-record 10 15 \"true\""),
        5.0
    );
    b.shutdown().unwrap();
}

#[test]
#[ignore = "needs NetLogo 7.0.4 and the bridge jar"]
fn netlogo_a_failure_propagates_up_a_credit_chain_as_battiston_et_al_describe() {
    let b = bridge();
    let (_dir, ws) = open_host(&b);
    // Firm 0 (level 1) supplies firm 1 (level 2), which supplies firm 2 (level 3) selling to final demand.
    // With the section 4.1 parameters (c-s = c-r = 0.35, b = 0.2) and a price of 1 everyone is profitable.
    let chain = |price2: &str| {
        format!(
            "ecp-bat-chain [1 1 1] [1 1 {price2}] [[[1 1]] [[2 1]] [[-1 1]]] [1 2 3] [0.35 0.35 0.35] (ecp-bat-parameter \"c-s\") (ecp-bat-parameter \"b\")"
        )
    };
    assert_eq!(
        number(&b, ws, &format!("ecp-bat-failures {}", chain("1"))),
        0.0
    );
    // A retailer paid a price of 0.3 fails (profit -0.4 on net worth 1 is below -b = -0.2)...
    assert_eq!(
        number(&b, ws, &format!("ecp-bat-failures {}", chain("0.3"))),
        3.0
    );
    // ...and because it pays nothing, its supplier is paid for nothing and fails, and so on up.
    let r = numbers(&b, ws, &format!("flat {}", chain("0.3")));
    // [paid revenue cost profit bankrupt] per firm.
    assert_eq!(r.len(), 15);
    assert!((r[3] + 0.35).abs() < 1e-12, "firm 0 profit {}", r[3]);
    assert!((r[8] + 0.7).abs() < 1e-12, "firm 1 profit {}", r[8]);
    assert!((r[13] + 0.4).abs() < 1e-12, "retailer profit {}", r[13]);
    // The critical price: bankrupt exactly where the price is below u*.
    let ustar = number(&b, ws, "ecp-bat-critical-price 1 0.7 1 0.2");
    assert!((ustar - 0.5).abs() < 1e-12);
    assert!(
        number(
            &b,
            ws,
            "ifelse-value ecp-bat-bankrupt? (0.49 * 1 - 0.7) 1 0.2 [ 1 ] [ 0 ]"
        ) == 1.0
    );
    assert!(
        number(
            &b,
            ws,
            "ifelse-value ecp-bat-bankrupt? (0.51 * 1 - 0.7) 1 0.2 [ 1 ] [ 0 ]"
        ) == 0.0
    );
    // Eq. 29: with the section 4.1 values the adaptive critical price is 0.5, and its probability is (0.5 - 0.8) / 0.4 clamped to 0.
    let adaptive = number(&b, ws, "ecp-bat-critical-price-adaptive 0.35 0.35 0.2 1");
    assert!((adaptive - 0.5).abs() < 1e-12);
    assert_eq!(
        number(&b, ws, "ecp-bat-bankruptcy-probability 0.5 0.2"),
        0.0
    );
    assert!((number(&b, ws, "ecp-bat-bankruptcy-probability 1 0.2") - 0.5).abs() < 1e-12);
    b.shutdown().unwrap();
}

#[test]
#[ignore = "needs NetLogo 7.0.4 and the bridge jar"]
fn netlogo_the_collateral_constraint_and_the_dynamic_multiplier_are_the_papers_relations() {
    let b = bridge();
    let (_dir, ws) = open_host(&b);
    // Eq. 3: R b <= q' k, binding at the limit; a haircut tightens it.
    assert_eq!(
        number(&b, ws, "ecp-km-limit 1.2 10 1.05 0"),
        1.2 * 10.0 / 1.05
    );
    assert_eq!(
        number(
            &b,
            ws,
            "ifelse-value ecp-km-allows? (ecp-km-limit 1.2 10 1.05 0) 1.05 1.2 10 0 [ 1 ] [ 0 ]"
        ),
        1.0
    );
    assert_eq!(
        number(
            &b,
            ws,
            "ifelse-value ecp-km-allows? (1.1 * ecp-km-limit 1.2 10 1.05 0) 1.05 1.2 10 0 [ 1 ] [ 0 ]"
        ),
        0.0
    );
    assert!(
        number(&b, ws, "ecp-km-limit 1.2 10 1.05 0.1")
            < number(&b, ws, "ecp-km-limit 1.2 10 1.05 0")
    );
    // Eq. 13a: (R - 1) / R q* = u*.
    let q = number(&b, ws, "ecp-km-price-capitalized 0.1 1.05");
    assert!(((1.05 - 1.0) / 1.05 * q - 0.1).abs() < 1e-12);
    // Eqs. 16 to 18 are consistent: q-hat from eq. 16 with eq. 18's K-hat is delta / eta (eq. 17).
    let (delta, eta, r) = (0.01, 2.0, 1.05);
    let k_hat = number(&b, ws, &format!("ecp-km-response {delta} {eta} {r}"));
    let pers = number(&b, ws, &format!("ecp-km-persistence {eta} {r}"));
    let q_hat = (1.0 / eta) * ((r - 1.0) / r) * pers * k_hat;
    assert!((q_hat - delta / eta).abs() < 1e-12, "{q_hat}");
    // The leverage factor R / (R - 1) makes the response exceed the shock.
    assert!(k_hat > delta);
    // Arslan et al.: capacity = capital / 0.12 - loans.
    assert!(
        (number(
            &b,
            ws,
            "ecp-car-capacity 12 50 (ecp-arslan-parameter \"car-star\")"
        ) - 50.0)
            .abs()
            < 1e-9
    );
    // A pool shared pro rata is exhausted and nobody gets more than asked.
    let shares = numbers(&b, ws, "ecp-pro-rata [10 20 30] 30");
    assert_eq!(shares, vec![5.0, 10.0, 15.0]);
    assert_eq!(
        numbers(&b, ws, "ecp-pro-rata [10 20] 100"),
        vec![10.0, 20.0]
    );
    b.shutdown().unwrap();
}

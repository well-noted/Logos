//! The noise-color library (`noise_color.*`): the capabilities on a copy of AA4 and, in NetLogo
//! 7.0.4, that the generated code compiles and gives DFA's published exponents, exactly the
//! numbers of an independent Rust version of the method, and the same numbers from the same seed.
//!
//! The NetLogo tests are ignored by default because they need NetLogo 7.0.4 and the bridge jar
//! (`LOGOS_BRIDGE_JAR`, or `bridge/build/libs/logos-bridge-0.0.0.jar` in the repository):
//!
//! ```text
//! cargo test -p logos-capabilities --test noise_color -- --ignored --test-threads=1
//! ```

use std::path::{Path, PathBuf};

use logos_capabilities::noise_color::*;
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

#[test]
fn the_catalog_cites_its_sources_and_names_only_reporters_the_file_has() {
    let c = catalog();
    assert_eq!(c.file, "noise-color.nls");
    let refs = c.references.join("\n");
    for needle in [
        "Peng",
        "1994",
        "Physical Review E",
        "Kantelhardt",
        "Physica A",
        "Voss",
        "Gilden",
        "Science",
        "Theiler",
        "Hosking",
    ] {
        assert!(refs.contains(needle), "no {needle} in the references");
    }
    assert_eq!(c.colors.len(), 3);
    assert_eq!(c.colors[1].alpha, 1.0);
    let nls = generate_nls();
    for r in &c.reporters {
        assert!(
            nls.contains(&format!("to-report {} [", r.name)),
            "{} is not in noise-color.nls",
            r.name
        );
    }
    // Every name the file defines starts `dfa-`, so none can clash with a model's own.
    for line in nls.lines().filter(|l| l.starts_with("to-report ")) {
        let name = line["to-report ".len()..]
            .split_whitespace()
            .next()
            .unwrap();
        assert!(name.starts_with("dfa-"), "{name}");
    }
    // The file declares no variables or breeds: applying changes only the include.
    for kw in ["globals", "-own", "breed ["] {
        assert!(
            !nls.lines().any(|l| l.trim_start().starts_with(kw)),
            "the file has {kw}"
        );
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
    let listed = call(&layer, s, "noise_color.list", json!({}));
    assert_eq!(listed["id"], "noise-color");
    let before = call(&layer, s, "noise_color.read", json!({}));
    assert_eq!(before["present"], false);
    assert_eq!(before["included"], false);

    let applied = call(&layer, s, "noise_color.apply", json!({}));
    assert_eq!(applied["change"]["unchanged"], false);
    assert!(dir.path().join(NLS_FILE).is_file());
    let code = Nlogox::parse(std::fs::read_to_string(dir.path().join(MODEL)).unwrap())
        .unwrap()
        .code()
        .unwrap();
    assert!(code.contains("\"noise-color.nls\""));
    let after = call(&layer, s, "noise_color.read", json!({}));
    assert_eq!(after["present"], true);
    assert_eq!(after["included"], true);

    let again = call(&layer, s, "noise_color.apply", json!({}));
    assert_eq!(again["change"]["unchanged"], true);
    let nls = std::fs::read_to_string(dir.path().join(NLS_FILE)).unwrap();
    assert_eq!(nls, generate_nls());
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
    let path = dir.path().join("Noise-Test.nlogox");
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

/// The method of the file's header, written again here: F(n) at every box size, then alpha.
fn reference(series: &[f64]) -> (Vec<(usize, f64)>, f64) {
    let n = series.len();
    let mut total = 0.0;
    for &v in series {
        total += v;
    }
    let m = total / n as f64;
    let mut y = 0.0;
    let mut ys = Vec::new();
    for &v in series {
        y += v - m;
        ys.push(y);
    }
    let mut sizes = Vec::new();
    let mut b = 4usize;
    while b as f64 <= n as f64 / 4.0 {
        for s in [
            b as f64,
            b as f64 * 5.0 / 4.0,
            b as f64 * 6.0 / 4.0,
            b as f64 * 7.0 / 4.0,
        ] {
            if s <= n as f64 / 4.0 {
                sizes.push(s as usize);
            }
        }
        b *= 2;
    }
    let box_var = |bx: &[f64]| {
        let n = bx.len() as f64;
        let sx = n * (n + 1.0) / 2.0;
        let sxx = n * (n + 1.0) * (2.0 * n + 1.0) / 6.0;
        let (mut sy, mut sxy) = (0.0, 0.0);
        for (i, &v) in bx.iter().enumerate() {
            sy += v;
            sxy += (i + 1) as f64 * v;
        }
        let slope = (n * sxy - sx * sy) / (n * sxx - sx * sx);
        let icpt = (sy - slope * sx) / n;
        let mut ss = 0.0;
        for (i, &v) in bx.iter().enumerate() {
            let r = v - (icpt + slope * (i + 1) as f64);
            ss += r * r;
        }
        ss / n
    };
    let mut pairs = Vec::new();
    for &s in &sizes {
        let boxes = n / s;
        let mut t = 0.0;
        for k in 0..boxes {
            t += box_var(&ys[k * s..k * s + s]);
        }
        for k in 1..=boxes {
            t += box_var(&ys[n - k * s..n - k * s + s]);
        }
        pairs.push((s, (t / (2.0 * boxes as f64)).sqrt()));
    }
    let (mut m_, mut sx, mut sy, mut sxx, mut sxy) = (0.0, 0.0, 0.0, 0.0, 0.0);
    for &(s, f) in &pairs {
        let (x, yv) = ((s as f64).ln(), f.ln());
        m_ += 1.0;
        sx += x;
        sy += yv;
        sxx += x * x;
        sxy += x * yv;
    }
    (pairs, (m_ * sxy - sx * sy) / (m_ * sxx - sx * sx))
}

#[test]
#[ignore = "needs NetLogo 7.0.4 and the bridge jar"]
fn netlogo_matches_an_independent_version_of_the_method() {
    let b = bridge();
    let (_dir, ws) = open_host(&b);
    b.command(ws, "random-seed 42 set s dfa-white-noise 1024")
        .unwrap();
    let series = list(&b, ws, "s");
    assert_eq!(series.len(), 1024);
    let (pairs, alpha) = reference(&series);
    let fl = list(&b, ws, "map [ p -> item 1 p ] dfa-fluctuations s");
    let sizes = list(&b, ws, "dfa-box-sizes length s");
    assert_eq!(sizes.len(), pairs.len());
    for (i, &(s, f)) in pairs.iter().enumerate() {
        assert_eq!(sizes[i] as usize, s);
        // sqrt is exactly rounded, so F(n) is the same double.
        assert_eq!(fl[i], f, "F({s})");
    }
    let got = number(&b, ws, "dfa-alpha s");
    assert!((got - alpha).abs() < 1e-12, "alpha {got} vs {alpha}");
    b.shutdown().unwrap();
}

#[test]
#[ignore = "needs NetLogo 7.0.4 and the bridge jar"]
fn netlogo_gives_the_published_exponents_of_white_red_and_fractional_noise() {
    let b = bridge();
    let (_dir, ws) = open_host(&b);
    b.command(ws, "random-seed 7 set s dfa-white-noise 4096")
        .unwrap();
    let white = number(&b, ws, "dfa-alpha s");
    b.command(ws, "random-seed 7 set s dfa-random-walk 4096")
        .unwrap();
    let red = number(&b, ws, "dfa-alpha s");
    b.command(ws, "random-seed 7 set s dfa-fgn 1024 0.8")
        .unwrap();
    let fgn = number(&b, ws, "dfa-alpha s");
    eprintln!("alpha: white {white:.4}, random walk {red:.4}, fgn(0.8) {fgn:.4}");
    assert!((white - 0.5).abs() < 0.08, "white {white}");
    assert!((red - 1.5).abs() < 0.12, "red {red}");
    assert!((fgn - 0.8).abs() < 0.12, "fgn {fgn}");
    b.shutdown().unwrap();
}

#[test]
#[ignore = "needs NetLogo 7.0.4 and the bridge jar"]
fn netlogo_same_seed_same_numbers_and_the_shuffle_leaves_the_callers_generator_alone() {
    let b = bridge();
    let (_dir, ws) = open_host(&b);
    let run = "random-seed 11 set s dfa-fgn 512 0.9";
    b.command(ws, run).unwrap();
    let a1 = number(&b, ws, "dfa-alpha s");
    let sh1 = list(&b, ws, "dfa-shuffle-alphas s 5 99");
    b.command(ws, run).unwrap();
    assert_eq!(a1, number(&b, ws, "dfa-alpha s"));
    assert_eq!(sh1, list(&b, ws, "dfa-shuffle-alphas s 5 99"));
    // The shuffles ran in local randomness: the next draw is the same with or without them.
    b.command(ws, "random-seed 5 let x dfa-shuffle-alphas s 3 1")
        .unwrap();
    let with = number(&b, ws, "random 1000000");
    b.command(ws, "random-seed 5").unwrap();
    let without = number(&b, ws, "random 1000000");
    assert_eq!(with, without);
    // Persistent noise scores well above its shuffles; shuffled white noise does not.
    let score = number(&b, ws, "dfa-shuffle-score s 20 3");
    assert!(score > 3.0, "score {score}");
    b.shutdown().unwrap();
}

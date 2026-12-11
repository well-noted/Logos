//! The memetics library (`memetics.*`): the capabilities on a copy of AA4 and, in NetLogo 7.0.4,
//! that the generated code compiles in a host model, that every rule with a fixed random-draw
//! script (and every ensemble) gives the numbers of the independent Python version in
//! `tests/memetics_fixtures/memetics_ref.py` bit for bit, that each rule leaves the generator at
//! the position the reference says (so it took the documented number of draws), that the same
//! seed gives the same lists, and that each rule's ensemble agrees with its analytic or
//! published target within a stated tolerance.
//!
//! The fixtures (`cases.json`, with `SHA256SUMS`) are made by `memetics_ref.py`, which ports
//! NetLogo's generator, so they hold the numbers of a NetLogo run without needing one. The NetLogo
//! tests are ignored by default because they need NetLogo 7.0.4 and the bridge jar
//! (`LOGOS_BRIDGE_JAR`):
//!
//! ```text
//! cargo test -p logos-capabilities --test memetics -- --ignored --test-threads=1
//! ```

use std::path::{Path, PathBuf};

use logos_capabilities::memetics::*;
use logos_capabilities::{Actor, Channel, Layer, Mode, Permissions};
use logos_nlogox::Nlogox;
use serde_json::{Value, json};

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

/// The code of the file with its comment lines taken out.
fn code_only() -> String {
    generate_nls()
        .lines()
        .filter(|l| !l.trim_start().starts_with(";;"))
        .collect::<Vec<_>>()
        .join("\n")
}

/// The names the file defines (procedures and reporters).
fn defined_names() -> Vec<String> {
    generate_nls()
        .lines()
        .filter(|l| l.starts_with("to ") || l.starts_with("to-report "))
        .map(|l| l.split_whitespace().nth(1).unwrap().to_owned())
        .collect()
}

#[test]
fn the_catalog_cites_its_sources_with_their_status_and_names_only_what_the_file_has() {
    let c = catalog();
    assert_eq!(c.id, "memetics");
    assert_eq!(c.file, "memetics.nls");
    let refs: String = c
        .references
        .iter()
        .map(|r| format!("{} {}", r.citation, r.doi.clone().unwrap_or_default()))
        .collect::<Vec<_>>()
        .join("\n");
    for needle in [
        "Bentley, R. A., Hahn",
        "10.1098/rspb.2004.2746",
        "Eerkens",
        "Boyd, R., & Richerson",
        "Henrich, J., & Boyd",
        "10.1016/S1090-5138(98)00018-X",
        "Acerbi",
        "Axelrod, R. (1997)",
        "10.1177/0022002797041002001",
        "Klemm",
        "Nguyen",
        "10.18564/jasss.4633",
        "Baronchelli",
        "10.1103/PhysRevE.73.015102",
        "Deffuant",
        "10.1142/S0219525900000078",
        "Hegselmann",
        "Meadows",
        "Ewens",
        "Moran",
    ] {
        assert!(refs.contains(needle), "no {needle} in the references");
    }
    // Every reference says how far it was checked; both marks are used.
    let status: Vec<&str> = c.references.iter().map(|r| r.status.as_str()).collect();
    for r in &c.references {
        assert!([DOI_CHECKED, IN_SURVEY, FROM_MEMORY].contains(&r.status.as_str()));
        if r.status == DOI_CHECKED {
            assert!(r.doi.is_some(), "{}", r.citation);
        }
    }
    assert!(status.contains(&DOI_CHECKED) && status.contains(&FROM_MEMORY));

    // Reporters: the catalog and the file name exactly the same things.
    let defined = defined_names();
    for r in &c.reporters {
        assert!(
            defined.contains(&r.name),
            "{} is not in memetics.nls",
            r.name
        );
    }
    for d in &defined {
        assert!(
            c.reporters.iter().any(|r| &r.name == d),
            "{d} is in memetics.nls but not in the catalog"
        );
        // Every name the file defines starts `meme-`, so none can clash with a model's own.
        assert!(d.starts_with("meme-"), "{d}");
    }
    // Five rule groups, each with its rules, its draws and a target.
    let ids: Vec<&str> = c.groups.iter().map(|g| g.id.as_str()).collect();
    assert_eq!(ids, ["a", "b", "c", "d", "e"]);
    for g in &c.groups {
        assert!(!g.rules.is_empty() && !g.draws.is_empty() && !g.targets.is_empty());
        assert!(!g.source.is_empty());
        assert!(
            c.reporters.iter().any(|r| r.group == g.id),
            "group {} has no reporters",
            g.id
        );
        for t in &g.targets {
            assert!(["analytic", "published", "from-memory"].contains(&t.kind.as_str()));
            assert!(!t.tested.is_empty());
        }
    }
    // The bounded-confidence group names the behavior library's separate paradigm.
    let e = c.groups.iter().find(|g| g.id == "e").unwrap();
    assert!(e.rules.join(" ").contains("behavior library"));
    // draws_random_numbers is honest in the other direction: a reporter that says it draws
    // contains a draw (directly or through another meme- reporter).
    let nls = generate_nls();
    for r in c.reporters.iter().filter(|r| !r.draws_random_numbers) {
        let lines: Vec<&str> = nls.lines().collect();
        let first = lines
            .iter()
            .position(|l| {
                l.starts_with("to-report ") && l.split_whitespace().nth(1) == Some(&r.name)
            })
            .unwrap_or_else(|| panic!("{}", r.name));
        let len = lines[first..].iter().position(|l| *l == "end").unwrap();
        let body = lines[first..first + len].join(
            "
",
        );
        assert!(!body.contains("random-"), "{} draws", r.name);
    }
}

#[test]
fn the_doc_page_describes_every_reporter_and_the_file_has_no_variables_or_forbidden_functions() {
    let doc = std::fs::read_to_string(repo().join("docs/memetics-library.md")).unwrap();
    for n in defined_names() {
        assert!(
            doc.contains(&n),
            "docs/memetics-library.md does not mention {n}"
        );
    }
    for needle in ["from memory", "memetic algorithms", "GPL"] {
        assert!(doc.contains(needle), "the doc has no {needle}");
    }
    let nls = generate_nls();
    // The file declares no variables or breeds: applying changes only the include.
    for kw in ["globals", "-own", "breed [", "extensions"] {
        assert!(
            !nls.lines().any(|l| l.trim_start().starts_with(kw)),
            "the file has {kw}"
        );
    }
    let code = code_only();
    assert!(!code.contains(" ^ "), "NetLogo's ^ is not used");
    assert!(!code.contains("with-local-randomness"));
    // No logarithm, exponential, trigonometry or the order-free aggregates.
    for token in code.split(|c: char| c.is_whitespace() || "()[]".contains(c)) {
        assert!(
            ![
                "ln", "log", "exp", "sin", "cos", "tan", "atan", "sum", "mean", "variance",
                "random"
            ]
            .contains(&token),
            "forbidden token {token}"
        );
        // Only random-float 1 and random-normal 0 1 draw.
        assert!(
            !token.starts_with("random") || token == "random-float" || token == "random-normal",
            "{token}"
        );
    }
    for (i, l) in code.lines().enumerate() {
        for (pos, _) in l.match_indices("random-float") {
            assert!(
                l[pos..].starts_with("random-float 1)")
                    || l[pos..].starts_with("random-float 1 ")
                    || l[pos..].trim_end() == "random-float 1",
                "line {i}: {l}"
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
    let listed = call(&layer, s, "memetics.list", json!({}));
    assert_eq!(listed["id"], "memetics");
    assert_eq!(listed["groups"].as_array().unwrap().len(), 5);
    let before = call(&layer, s, "memetics.read", json!({}));
    assert_eq!(before["present"], false);
    assert_eq!(before["included"], false);

    let applied = call(&layer, s, "memetics.apply", json!({}));
    assert_eq!(applied["change"]["unchanged"], false);
    assert!(dir.path().join(NLS_FILE).is_file());
    let code = Nlogox::parse(std::fs::read_to_string(dir.path().join(MODEL)).unwrap())
        .unwrap()
        .code()
        .unwrap();
    assert!(code.contains("\"memetics.nls\""));
    let after = call(&layer, s, "memetics.read", json!({}));
    assert_eq!(after["present"], true);
    assert_eq!(after["included"], true);

    let again = call(&layer, s, "memetics.apply", json!({}));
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

/// A host model. Its procedures are the helpers the fixture cases use (neighbor lists, agents
/// for the agent-level Axelrod step) and the ensembles; each ensemble is also written in
/// `memetics_ref.py`, with the same sums in the same order.
const HOST: &str = r#"<?xml version="1.0" encoding="utf-8"?>
<model version="NetLogo 7.0.4" snapToGrid="true">
  <code><![CDATA[globals [ res ]
turtles-own [ culture nbrs ]

to setup
  clear-all
  reset-ticks
end

to go
  tick
end

to-report grid-nbrs [w h]
  let out []
  foreach range h [ y ->
    foreach range w [ x ->
      let ns []
      foreach [[0 1] [1 0] [0 -1] [-1 0]] [ d ->
        let nx x + (item 0 d)
        let ny y + (item 1 d)
        if nx >= 0 and nx < w and ny >= 0 and ny < h [ set ns lput ((ny * w) + nx) ns ]
      ]
      set out lput ns out
    ]
  ]
  report out
end

to-report ring-nbrs [n]
  report n-values n [ i -> (list ((i + 1) mod n) ((i + n - 1) mod n)) ]
end

to make-agents [w h f q]
  clear-turtles
  let ix grid-nbrs w h
  let cs n-values (w * h) [ n-values f [ meme-pick-index q ] ]
  with-local-randomness [ create-ordered-turtles (w * h) ]
  (foreach sort turtles cs [ [t c] -> ask t [ set culture c ] ])
  ;; `ask` of a whole agentset draws random numbers (it shuffles), so one agent at a time
  foreach sort turtles [ t -> ask t [ set nbrs map [ j -> turtle j ] (item who ix) ] ]
end

to-report ens-fixation [s0 reps n p0]
  let wins 0
  foreach range reps [ r ->
    random-seed (s0 + r)
    let v (sentence (n-values p0 [ 0 ]) (n-values (n - p0) [ 1 ]))
    let nx 2
    while [ (meme-richness v) > 1 ] [
      let w meme-wf-step v 0 nx
      set v item 0 w
      set nx item 1 w
    ]
    if (first v) = 0 [ set wins wins + 1 ]
  ]
  report wins / reps
end

to-report ens-diversity [s0 reps n mu burn gap samples]
  let hs 0
  let ks 0
  let cnt 0
  foreach range reps [ r ->
    random-seed (s0 + r)
    let w (list (n-values n [ i -> i ]) n)
    repeat burn [ set w meme-wf-step (item 0 w) mu (item 1 w) ]
    repeat samples [
      repeat gap [ set w meme-wf-step (item 0 w) mu (item 1 w) ]
      set hs hs + (meme-heterozygosity (item 0 w))
      set ks ks + (meme-richness (item 0 w))
      set cnt cnt + 1
    ]
  ]
  report (list (hs / cnt) (ks / cnt))
end

to-report ens-value-variance [s0 reps n sd burn gap samples]
  let tot 0
  let cnt 0
  foreach range reps [ r ->
    random-seed (s0 + r)
    let v n-values n [ 0 ]
    repeat burn [ set v meme-wf-step-values v sd 0 ]
    repeat samples [
      repeat gap [ set v meme-wf-step-values v sd 0 ]
      let mn (meme-in-order-sum v) / n
      let ss 0
      foreach v [ x -> set ss ss + ((x - mn) * (x - mn)) ]
      set tot tot + (ss / n)
      set cnt cnt + 1
    ]
  ]
  report tot / cnt
end

to-report ens-bias [seed bias p s trials]
  random-seed seed
  let hits 0
  repeat trials [
    let demos n-values 3 [ ifelse-value (random-float 1) < p [ 1 ] [ 0 ] ]
    let vals map [ d -> ifelse-value d = 1 [ 2 ] [ 1 ] ] demos
    if (meme-bias-choose bias demos vals s) = 1 [ set hits hits + 1 ]
  ]
  report hits / trials
end

to-report ens-content [seed n-ones n a s trials]
  random-seed seed
  let demos (sentence (n-values n-ones [ 1 ]) (n-values (n - n-ones) [ 0 ]))
  let vals map [ d -> ifelse-value d = 1 [ a ] [ 1 ] ] demos
  let hits 0
  repeat trials [
    if (meme-bias-choose "content" demos vals s) = 1 [ set hits hits + 1 ]
  ]
  report hits / trials
end

to-report ens-axelrod [s0 reps w f q]
  let m grid-nbrs w w
  let tot 0
  foreach range reps [ r ->
    random-seed (s0 + r)
    let c n-values (w * w) [ n-values f [ meme-pick-index q ] ]
    let steps 0
    while [ steps < 400000 and (meme-axelrod-active-links c m) > 0 ] [
      repeat 1000 [ set c meme-axelrod-step c m ]
      set steps steps + 1000
    ]
    set tot tot + (meme-axelrod-regions c m)
  ]
  report tot / reps
end

to-report ens-ng [s0 reps n]
  let tt 0
  let pk 0
  foreach range reps [ r ->
    random-seed (s0 + r)
    let w (list (n-values n [ i -> [] ]) 0 false)
    let t 0
    let peak 0
    let stride max (list 1 (floor (n / 10)))
    let done false
    while [ not done ] [
      set w meme-ng-step-mixed (item 0 w) (item 1 w)
      set t t + 1
      if (t mod stride) = 0 [ set peak max (list peak (meme-ng-total-words (item 0 w))) ]
      if (item 2 w) and (meme-ng-converged? (item 0 w)) [ set done true ]
    ]
    set tt tt + t
    set pk pk + peak
  ]
  report (list (tt / reps) (pk / reps))
end

to-report ens-deffuant [s0 reps n steps d mu minsize]
  let tot 0
  foreach range reps [ r ->
    random-seed (s0 + r)
    let xs n-values n [ random-float 1 ]
    repeat steps [ set xs meme-deffuant-step xs d mu ]
    set tot tot + (length filter [ s -> s >= minsize ] (meme-bc-cluster-sizes xs 0.02))
  ]
  report tot / reps
end

to-report ens-hk [n eps iters]
  let xs n-values n [ i -> (i + 0.5) / n ]
  repeat iters [ set xs meme-hk-update xs eps ]
  report meme-bc-clusters xs 0.000001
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
    let path = dir.path().join("Memetics-Test.nlogox");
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

fn value(b: &Bridge, ws: Ws, r: &str) -> NlValue {
    match b
        .observe(ws, &[r])
        .unwrap()
        .values
        .into_iter()
        .next()
        .unwrap()
    {
        Ok(v) => v,
        Err(e) => panic!("{r}: {e:?}"),
    }
}

fn number(b: &Bridge, ws: Ws, r: &str) -> f64 {
    match value(b, ws, r) {
        NlValue::Number(x) => x,
        other => panic!("{r}: {other:?}"),
    }
}

/// NetLogo's value against a fixture's: numbers are strings of repr(), parsed exactly.
fn same(got: &NlValue, want: &Value, at: &str) -> Result<(), String> {
    match (got, want) {
        (NlValue::Number(x), Value::String(s)) => {
            let w: f64 = s.parse().unwrap();
            if *x == w {
                Ok(())
            } else {
                Err(format!("{at}: NetLogo {x:?}, reference {w:?}"))
            }
        }
        (NlValue::Boolean(x), Value::Bool(w)) if x == w => Ok(()),
        (NlValue::List(xs), Value::Array(ws)) => {
            if xs.len() != ws.len() {
                return Err(format!("{at}: {} items, reference {}", xs.len(), ws.len()));
            }
            xs.iter()
                .zip(ws)
                .enumerate()
                .try_for_each(|(i, (x, w))| same(x, w, &format!("{at}[{i}]")))
        }
        (g, w) => Err(format!("{at}: NetLogo {g:?}, reference {w}")),
    }
}

fn fixtures() -> Value {
    let path = repo().join("crates/logos-capabilities/tests/memetics_fixtures/cases.json");
    serde_json::from_str(&std::fs::read_to_string(path).unwrap()).unwrap()
}

#[test]
#[ignore = "needs NetLogo 7.0.4 and the bridge jar"]
fn netlogo_gives_the_references_numbers_bit_for_bit_and_leaves_the_generator_where_it_says() {
    let b = bridge();
    let (_dir, ws) = open_host(&b);
    let fx = fixtures();
    let cases = fx["cases"].as_array().unwrap();
    assert!(cases.len() >= 25);
    let mut failures = Vec::new();
    for c in cases {
        let name = c["name"].as_str().unwrap();
        b.command(ws, c["command"].as_str().unwrap())
            .unwrap_or_else(|e| panic!("{name}: {e:?}"));
        let got = value(&b, ws, "res");
        if let Err(e) = same(&got, &c["expect"], name) {
            failures.push(e);
        }
        // How many draws it took: the next one is the one the reference gives.
        if let Some(next) = c["next"].as_str() {
            let n = number(&b, ws, "random-float 1");
            let w: f64 = next.parse().unwrap();
            if n != w {
                failures.push(format!("{name}: the next draw is {n:?}, reference {w:?}"));
            }
        }
    }
    b.shutdown().unwrap();
    assert!(failures.is_empty(), "{}", failures.join("\n"));
}

#[test]
#[ignore = "needs NetLogo 7.0.4 and the bridge jar"]
fn netlogo_same_seed_same_lists_and_the_rules_without_draws_leave_the_generator_alone() {
    let b = bridge();
    let (_dir, ws) = open_host(&b);
    let run = |seed: u32| {
        b.command(
            ws,
            &format!(
                "random-seed {seed} let w (list (n-values 20 [ i -> i mod 4 ]) 4) repeat 30 [ set w meme-bias-step \"conformist\" (item 0 w) [] 5 0.7 0.02 (item 1 w) ] set res w"
            ),
        )
        .unwrap();
        format!("{:?}", value(&b, ws, "res"))
    };
    let first = run(3);
    assert_eq!(first, run(3));
    assert_ne!(first, run(4));
    // A step that draws moves the generator; the rules that do not draw leave it.
    let after = |code: &str| {
        b.command(ws, &format!("random-seed 5 {code}")).unwrap();
        number(&b, ws, "random-float 1")
    };
    let plain = after("");
    for code in [
        "set res meme-hk-update [0.1 0.2 0.9] 0.3",
        "set res meme-deffuant-pair 0.2 0.5 0.4 0.3",
        "set res meme-bc-clusters [0.1 0.2 0.9] 0.2",
        "set res meme-axelrod-regions [[1 2] [1 2]] [[1] [0]]",
        "set res (meme-conformist-expected 0.3 0.5) + (meme-heterozygosity [1 2 2])",
        "set res meme-counts [1 2 2]",
        "set res meme-ng-converged? [[1] [1]]",
    ] {
        assert_eq!(plain, after(code), "{code} drew a number");
    }
    assert_ne!(plain, after("set res meme-wf-step [1 2 3] 0.5 3"));
    b.shutdown().unwrap();
}

#[test]
#[ignore = "needs NetLogo 7.0.4 and the bridge jar"]
fn netlogo_reports_misuse_as_errors() {
    let b = bridge();
    let (_dir, ws) = open_host(&b);
    for code in [
        "set res meme-bias-choose \"nonsense\" [1 2] [] 0.5",
        "set res meme-bias-choose \"conformist\" [] [] 0.5",
        "set res meme-bias-choose \"conformist\" [1 2] [] 1.5",
        "set res meme-bias-choose \"prestige\" [1 2] [3] 1",
        "set res meme-bias-choose \"content\" [1 2] [0 0] 1",
        "set res meme-wf-step [] 0.1 0",
        "set res meme-moran-step [] 0.1 0",
        "set res meme-ng-step-mixed [[]] 0",
        "set res meme-deffuant-step [0.5] 0.3 0.5",
        "set res meme-hk-update [0.1] (0 - 1)",
        "set res meme-axelrod-interact [1 2] [1]",
    ] {
        assert!(b.command(ws, code).is_err(), "{code} did not fail");
    }
    b.shutdown().unwrap();
}

/// Ordinary least squares slope of ln y on ln x.
fn log_slope(xs: &[f64], ys: &[f64]) -> f64 {
    let (lx, ly): (Vec<f64>, Vec<f64>) = xs.iter().zip(ys).map(|(x, y)| (x.ln(), y.ln())).unzip();
    let n = lx.len() as f64;
    let (mx, my) = (lx.iter().sum::<f64>() / n, ly.iter().sum::<f64>() / n);
    let num: f64 = lx.iter().zip(&ly).map(|(x, y)| (x - mx) * (y - my)).sum();
    let den: f64 = lx.iter().map(|x| (x - mx) * (x - mx)).sum();
    num / den
}

fn within(what: &str, got: f64, target: f64, tol: f64) {
    eprintln!("{what}: {got:.4} against {target:.4} (tolerance {tol})");
    assert!(
        (got - target).abs() <= tol,
        "{what}: {got} is not within {tol} of {target}"
    );
}

#[test]
#[ignore = "needs NetLogo 7.0.4 and the bridge jar"]
fn netlogo_ensembles_equal_the_reference_and_meet_their_targets() {
    let b = bridge();
    let (_dir, ws) = open_host(&b);
    let fx = fixtures();
    let mut got = std::collections::BTreeMap::new();
    for e in fx["ensembles"].as_array().unwrap() {
        let name = e["name"].as_str().unwrap().to_owned();
        b.command(ws, e["command"].as_str().unwrap())
            .unwrap_or_else(|er| panic!("{name}: {er:?}"));
        let v = value(&b, ws, "res");
        same(&v, &e["expect"], &name).unwrap_or_else(|m| panic!("{m}"));
        got.insert(name, v);
    }
    b.shutdown().unwrap();
    let num = |name: &str| match &got[name] {
        NlValue::Number(x) => *x,
        other => panic!("{name}: {other:?}"),
    };
    let nums = |name: &str| -> Vec<f64> {
        match &got[name] {
            NlValue::List(v) => v
                .iter()
                .map(|x| match x {
                    NlValue::Number(n) => *n,
                    other => panic!("{name}: {other:?}"),
                })
                .collect(),
            other => panic!("{name}: {other:?}"),
        }
    };

    // (a) Neutral copying. The targets are written again here from the formulas in the docs.
    within(
        "fixation of a variant at 0.3",
        num("fixation-n20-p0.3"),
        0.3,
        0.08,
    );
    let (n, mu) = (50.0_f64, 0.02_f64);
    let keep = (1.0 - mu) * (1.0 - mu);
    let same_id = (keep / n) / (1.0 - keep * (1.0 - 1.0 / n));
    let het = (1.0 - 1.0 / n) * (1.0 - same_id);
    let d = nums("diversity-n50-mu0.02");
    within(
        "heterozygosity (Wright-Fisher, infinite alleles)",
        d[0],
        het,
        0.03,
    );
    let theta = 2.0 * n * mu;
    let ewens: f64 = (0..50).map(|i| theta / (theta + i as f64)).sum();
    within("variants (Ewens)", d[1], ewens, 0.7);
    within(
        "variance of copied values",
        num("value-variance-n30"),
        29.0,
        7.0,
    );

    // (b) Biases, one learner at a time.
    let tol = 0.015;
    let conf = |p: f64, s: f64| p + s * p * (1.0 - p) * (2.0 * p - 1.0);
    let anti = |p: f64, s: f64| p - 2.0 * s * p * (1.0 - p) * (2.0 * p - 1.0);
    within(
        "conformist 0.3",
        num("bias-conformist-p0.3-s0.8"),
        conf(0.3, 0.8),
        tol,
    );
    within(
        "conformist 0.7",
        num("bias-conformist-p0.7-s0.8"),
        conf(0.7, 0.8),
        tol,
    );
    within(
        "anti-conformist 0.7",
        num("bias-anti-conformist-p0.7-s0.5"),
        anti(0.7, 0.5),
        tol,
    );
    within(
        "anti-conformist 0.3",
        num("bias-anti-conformist-p0.3-s0.5"),
        anti(0.3, 0.5),
        tol,
    );
    let prestige = 0.4 * 0.3 + 0.6 * (1.0 - 0.7_f64.powi(3));
    within("prestige", num("bias-prestige-p0.3-s0.6"), prestige, tol);
    let content = 0.1 * 0.25 + 0.9 * (0.25 * 3.0 / (0.25 * 3.0 + 0.75));
    within("content", num("content-p0.25-a3-s0.9"), content, tol);

    // (c) Axelrod: more traits per feature, more regions.
    let r: Vec<f64> = [2, 10, 30, 100]
        .iter()
        .map(|q| num(&format!("axelrod-6x6-f5-q{q}")))
        .collect();
    eprintln!("Axelrod regions (6 by 6, F = 5) at q = 2, 10, 30, 100: {r:?}");
    assert_eq!(r[0], 1.0, "a monoculture at q = 2");
    assert!(r[0] < r[1] && r[1] < r[2] && r[2] < r[3], "{r:?}");
    assert!(
        r[3] >= 28.0,
        "nearly every agent its own region at q = 100: {r:?}"
    );

    // (d) The naming game's scaling with the population size.
    let sizes = [50.0, 100.0, 200.0, 400.0];
    let (mut t, mut m) = (Vec::new(), Vec::new());
    for n in [50, 100, 200, 400] {
        let v = nums(&format!("naming-mixed-n{n}"));
        t.push(v[0]);
        m.push(v[1]);
    }
    let (st, sm) = (log_slope(&sizes, &t), log_slope(&sizes, &m));
    eprintln!(
        "naming game exponents: convergence time {st:.3}, peak memory {sm:.3} (published N^1.5)"
    );
    assert!((1.15..=1.65).contains(&st), "time exponent {st}");
    assert!((1.25..=1.65).contains(&sm), "memory exponent {sm}");

    // (e) Bounded confidence: clusters against the bound.
    within(
        "Deffuant clusters at d = 0.5",
        num("deffuant-n100-d0.5"),
        1.0,
        0.0,
    );
    within(
        "Deffuant clusters at d = 0.2",
        num("deffuant-n100-d0.2"),
        2.5,
        1.0,
    );
    within(
        "Deffuant clusters at d = 0.1",
        num("deffuant-n100-d0.1"),
        5.0,
        1.0,
    );
    let hk = nums("hk-n100");
    assert_eq!(&hk[..2], &[1.0, 2.0], "{hk:?}");
    for (c, eps) in hk[2..].iter().zip([0.15, 0.1, 0.05]) {
        within(
            &format!("Hegselmann-Krause clusters at eps = {eps}"),
            *c,
            1.0 / (2.0 * eps),
            2.0,
        );
    }
}

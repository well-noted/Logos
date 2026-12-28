//! `mean`, `sum`, `max`, `min`, `median`, `variance`, `standard-deviation` and `length` of a
//! list, of a `sublist` of one, of a `but-first` or `but-last` of one, against NetLogo 7.0.4:
//! which items count (non-numbers are passed over), the order the numbers are added in (list
//! order, to the last digit), the error for a list with no numbers, `sublist` with an index
//! outside the list, past the other, negative or not whole, and the order the inputs of
//! `sublist` are worked out and checked in (`bump` records each input as it is worked out in
//! `seen`, and a draw after the case shows that no draw was added or left out).
//!
//! The engine reads such a range of a list in place (`Machine::statistic_range`,
//! `closure.rs`) instead of making the sublist; this is what keeps it giving NetLogo's numbers
//! and errors. Each case runs as a reporter procedure (compiled to closures and machine code
//! when those are on) four times, and the answer of each round is recorded, so code compiled
//! after warming up is compared too. Run the replay with `LOGOS_NATIVE_CLOSURES=0`, `=1` and
//! `LOGOS_JIT=1` as well as with neither.
//!
//! To record again (needs NetLogo 7.0.4 and the bridge jar; `LOGOS_BRIDGE_JAR` names one):
//! `cargo test -p logos-native-bridge --test list_ranges -- --ignored record_netlogo_list_ranges`.

use std::path::{Path, PathBuf};
use std::time::Duration;

use logos_bridge_client::{Bridge, BridgeConfig};
use serde_json::{Value as Json, json};

/// What the reductions are given: a list, or the part of one.
const SHAPES: &[&str] = &[
    "xs",
    "fl",
    "mixed",
    "junk",
    "none",
    "one",
    "ov",
    "big",
    "bigf",
    "sublist xs 2 5",
    "sublist xs 0 10",
    "sublist xs 0 0",
    "sublist xs 3 3",
    "sublist xs 10 10",
    "sublist xs 5 2",
    "sublist xs (-1) 3",
    "sublist xs (-1) (-2)",
    "sublist xs 2 11",
    "sublist xs 11 12",
    "sublist xs 2.7 5.9",
    "sublist xs 1.5 1.5",
    "sublist xs 2.5 2.1",
    "sublist xs (-0.5) 2",
    "sublist xs (-1.5) 2",
    "sublist xs 0 1e10",
    "sublist xs 1e10 2",
    "sublist xs 3 1e10",
    "sublist xs (-1e10) 2",
    "sublist mixed 0 3",
    "sublist mixed 1 2",
    "sublist mixed 4 7",
    "sublist junk 0 2",
    "sublist ov 0 2",
    "sublist ov 1 3",
    "sublist fl 3 6",
    "sublist fl 0 10",
    "sublist fl 1 9",
    "sublist big 100 200",
    "sublist big 0 302",
    "sublist big 301 302",
    "sublist big 302 302",
    "sublist big 0 303",
    "sublist big 5 5",
    "sublist big 250 302",
    "sublist bigf 7 90",
    "sublist bigf 0 40",
    "sublist v5 1 2",
    "sublist vs 0 1",
    "sublist vn 0 1",
    "sublist xs va 3",
    "sublist xs 1 vb",
    "sublist xs va vb",
    "sublist xs vt 3",
    "sublist xs vl 3",
    "sublist xs 1 vn",
    "sublist xs (vz / vz) 3",
    "sublist xs 1 (1 / vz)",
    "sublist v5 va vb",
    "sublist xs (-1) vb",
    "sublist xs va 99",
    "sublist xs 3 vb",
    "but-first xs",
    "but-last xs",
    "but-first one",
    "but-last one",
    "but-first none",
    "but-last none",
    "but-first big",
    "but-last big",
    "but-first bigf",
    "but-last fl",
    "v5",
    "vs",
    "vn",
    "vt",
    "vset",
];

const REDUCTIONS: &[&str] = &[
    "mean",
    "sum",
    "max",
    "min",
    "median",
    "variance",
    "standard-deviation",
    "length",
];

/// Cases whose inputs say what was worked out, and when.
const ORDER: &[&str] = &[
    "sublist blist (bump 1) (bump 3)",
    "sublist (bump v5) (bump 1) (bump 3)",
    "sublist (bump \"x\") (bump \"y\") (bump \"z\")",
    "sublist blist (bump va) (bump 3)",
    "sublist blist (bump 1) (bump vb)",
    "sublist blist (bump va) (bump vb)",
    "sublist blist (bump 9) (bump 3)",
    "sublist blist (bump (-1)) (bump 99)",
    "sublist blist (bump (-1)) (bump (-5))",
    "sublist blist (bump 4) (bump 2)",
    "sublist blist (bump 4) (bump 99)",
    "sublist blist (bump 99) (bump 98)",
    "sublist blist (bump 1) (bump 99)",
    "sublist blist (bump 1) (bump (1 / vz))",
    "sublist blist (bump (1 / vz)) (bump 2)",
    "sublist blist (bump va) (bump (1 / vz))",
    "sublist blist (bump 2.9) (bump 4.1)",
    "sublist blist (bump (-0.9)) (bump 0.9)",
    "sublist blist (random 3) (3 + random 4)",
    "sublist blist (random 3) (30 + random 4)",
    "sublist blist (random 30) (random 3)",
    "sublist (n-values 20 [ i -> random 10 ]) (random 3) (3 + random 4)",
    "sublist (bump-big) (bump 10) (bump 200)",
    "but-first (bump-list)",
    "but-last (bump-list)",
    "but-first (bump v5)",
];

const ORDER_REDUCTIONS: &[&str] = &["mean", "sum", "max", "length"];

fn expressions() -> Vec<String> {
    let mut all = Vec::new();
    for r in REDUCTIONS {
        for s in SHAPES {
            all.push(format!("{r} {}", paren(s)));
        }
    }
    for r in ORDER_REDUCTIONS {
        for s in ORDER {
            all.push(format!("{r} ({s})"));
        }
    }
    // Reductions given what other primitives make, and several in one reporter, so the
    // order the reductions are worked out in is seen too.
    for e in [
        "mean (list 1 2 3)",
        "mean (list 1 \"a\" 3)",
        "max (list (bump 1) (bump va) (bump 3))",
        "min (list (bump 4) (bump 2))",
        "sum (map [ x -> x * 2 ] sublist xs 1 4)",
        "mean (sentence (sublist xs 0 2) (sublist xs 7 9))",
        "(mean sublist xs 0 3) + (sum sublist xs 3 6) * (max sublist xs 4 8)",
        "(mean sublist xs 0 3) / (length sublist xs 3 3)",
        "mean (sublist xs 0 (length xs - 2))",
        "mean sublist big (length big - 100) length big",
        "mean sublist bigf (length bigf - 100) length bigf",
        "sum sublist bigf 0 length bigf",
        "(sum sublist bigf 10 150) - (sum sublist bigf 10 149)",
        "mean (sublist xs 1 (random 8 + 2))",
        "precision mean sublist fl 2 9 6",
        "mean (sublist xs 1 3) = mean (sublist xs 1 3)",
        "sum n-values 50 [ i -> 1 / (i + 1) ]",
        "sublist blist (bump va) (bump 3)",
        "sublist blist (bump 1) (bump vb)",
        "sublist blist (bump va) (bump (1 / vz))",
        "sublist blist (bump 4) (bump 2)",
        "sublist blist (bump (-1)) (bump 99)",
        "length but-first blist",
        "mean but-last (bump-list)",
        "mean sublist n-values 50 [ i -> 1 / (i + 1) ] 3 40",
        "mean sublist (list 1 2 3 4 5 6 7 8 9 10 11 12 13 14 15 16 17 18 19 20 21 22 23 24 25 26 27 28 29 30 31 32 33 34 35 36 37 38 39 40) 2 38",
    ] {
        all.push(e.to_owned());
    }
    all
}

/// An input of a reduction: `5` and `nobody` as they are, a `sublist ...` between parentheses.
fn paren(s: &str) -> String {
    if s.contains(' ') && !s.starts_with('(') && !s.starts_with('"') {
        format!("({s})")
    } else {
        s.to_owned()
    }
}

/// The model's code: the lists the cases read, `bump` and one reporter and one command
/// procedure for each case. A command procedure runs a case four times, each with the same
/// seed, and records the value or the error text, what `seen` holds, and a draw after it.
fn code() -> String {
    let mut c = String::from(
        "globals [ xs fl mixed junk none one ov big bigf seen res out rounds va vb vt vl vn v5 vs vset vz ]
to-report bump [ x ] set seen lput x seen report x end
to-report blist set seen lput \"L\" seen report xs end
to-report bump-list set seen lput \"L\" seen report xs end
to-report bump-big set seen lput \"B\" seen report big end
to setup
  clear-all
  set xs [ 1 2 3 4 5 6 7 8 9 10 ]
  set fl [ 0.1 0.2 0.3 1e16 -1e16 0.7 0.1 0.2 0.3 0.4 ]
  set mixed [ 1 \"a\" 2 true 3 [ 4 ] 5 ]
  set junk [ \"a\" \"b\" true ]
  set none []
  set one [ 7 ]
  set ov [ 1e308 1e308 1e308 ]
  set big n-values 300 [ i -> (i * 0.37) mod 7.1 + 1e-7 ]
  set big lput 0.5 fput 0.25 big
  set bigf n-values 300 [ i -> 1 / (i + 1) + (i mod 7) * 1e-9 ]
  set bigf lput 1e16 fput 0.1 bigf
  set va \"a\" set vb \"b\" set vt true set vl [ 1 ] set vn nobody set v5 5 set vs \"abc\" set vset turtles set vz 0
  set out []
end
",
    );
    for (i, e) in expressions().iter().enumerate() {
        c.push_str(&format!(
            "to-report r{i} report {e} end
to go{i}
  set rounds []
  repeat 4 [
    set seen []
    random-seed 5
    carefully [ set res r{i} ] [ set res (word \"error: \" error-message) ]
    set rounds lput (list res seen random 1000000) rounds
  ]
  set out lput rounds out
end
"
        ));
    }
    c.push_str("to run-all\n");
    for i in 0..expressions().len() {
        c.push_str(&format!("  go{i}\n"));
    }
    c.push_str("end\n");
    c
}

fn model() -> String {
    format!(
        r#"<?xml version="1.0" encoding="utf-8"?>
<model version="NetLogo 7.0.4" snapToGrid="true">
  <code><![CDATA[{}]]></code>
  <widgets>
    <view x="210" wrappingAllowedX="true" y="10" frameRate="30.0" minPycor="-16" height="439" showTickCounter="true" patchSize="13.0" fontSize="10" wrappingAllowedY="true" width="439" tickCounterLabel="ticks" maxPycor="16" updateMode="1" maxPxcor="16" minPxcor="-16"></view>
  </widgets>
  <info></info>
  <turtleShapes></turtleShapes>
  <linkShapes></linkShapes>
</model>
"#,
        code()
    )
}

fn data_file() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/data/list_ranges.json")
}

/// Each expression's four rounds: value or error text, `seen`, and a draw.
fn answers(bridge: &Bridge) -> Vec<Json> {
    let opened = bridge.open_string(&model()).expect("open");
    if !opened.compiled {
        let text = code();
        let bad: Vec<String> = opened
            .errors
            .iter()
            .map(|e| {
                let at = e.span.start as usize;
                format!(
                    "{} in: {}",
                    e.message,
                    &text[at.saturating_sub(120)..(at + 60).min(text.len())]
                )
            })
            .collect();
        panic!(
            "the model does not compile: {}",
            bad.join(
                "
"
            )
        );
    }
    let ws = opened.workspace;
    bridge
        .command_with_timeout(ws, "setup run-all", Duration::from_secs(120))
        .expect("the cases run");
    let n = expressions().len();
    let reporters: Vec<String> = (0..n).map(|i| format!("item {i} out")).collect();
    let observed = bridge
        .call(
            "workspace.observe",
            json!({ "workspace": ws, "reporters": reporters }),
            Duration::from_secs(120),
        )
        .expect("observe");
    let values: Vec<Json> = observed["values"]
        .as_array()
        .unwrap()
        .iter()
        .map(|v| match v.get("error") {
            Some(e) => json!({ "error": e["message"] }),
            None => v.clone(),
        })
        .collect();
    let _ = bridge.dispose(ws);
    values
}

#[test]
#[ignore = "needs NetLogo 7.0.4 and the bridge jar; writes tests/data/list_ranges.json"]
fn record_netlogo_list_ranges() {
    let home = logos_bridge_client::find_netlogo_home("7.0.4").expect("NetLogo 7.0.4");
    let jar = std::env::var_os("LOGOS_BRIDGE_JAR")
        .map(PathBuf::from)
        .unwrap_or_else(|| {
            Path::new(env!("CARGO_MANIFEST_DIR"))
                .join("../../bridge/build/libs/logos-bridge-0.0.0.jar")
        });
    let bridge = Bridge::spawn(&BridgeConfig::new(home, "7.0.4", jar)).expect("the bridge");
    let recorded = answers(&bridge);
    std::fs::write(
        data_file(),
        serde_json::to_string_pretty(&recorded).unwrap() + "\n",
    )
    .unwrap();
    let _ = bridge.shutdown();
}

/// The cases whose answers differ from NetLogo's, with the reason; checked to still differ,
/// so a fix shows. (Filled from the recording; empty when the engine matches.)
const KNOWN: &[(&str, &str)] = &[
    (
        "median (sublist ov 0 2)",
        "the median of two numbers of 1e308: NetLogo's is 1e308, the native engine adds them (which overflows) and halves the sum",
    ),
    (
        "median (sublist ov 1 3)",
        "the median of two numbers of 1e308: NetLogo's is 1e308, the native engine adds them (which overflows) and halves the sum",
    ),
];

#[test]
fn list_ranges_match_netlogo() {
    if !data_file().is_file() {
        eprintln!(
            "skipped: list_ranges_match_netlogo: NetLogo's answers (tests/data/list_ranges.json) \
             aren't in this tree; the file is never published"
        );
        return;
    }
    let want: Vec<Json> =
        serde_json::from_str(&std::fs::read_to_string(data_file()).expect("the recording"))
            .unwrap();
    let all = expressions();
    assert_eq!(want.len(), all.len(), "the recording is of other cases");
    let bridge = logos_native_bridge::start().expect("the native bridge");
    let got = answers(&bridge);
    let mut differ = Vec::new();
    for (i, e) in all.iter().enumerate() {
        let known = KNOWN.iter().any(|(n, _)| n == e);
        let same = got[i] == want[i];
        if same == !known {
            continue;
        }
        if known {
            differ.push(format!("{e}: now matches NetLogo; take it out of KNOWN"));
        } else {
            differ.push(format!(
                "{e}\n  NetLogo: {}\n  native:  {}",
                want[i], got[i]
            ));
        }
    }
    assert!(differ.is_empty(), "{}", differ.join("\n"));
}

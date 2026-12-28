//! The Learn ABM models (examples/learn-abm/unit-2 to unit-6) through the real bridge on NetLogo 7.0.4:
//! each opens (which compiles it), runs setup and a few ticks of go, and the unit-specific numbers
//! the walkthroughs rely on come out right. Ignored by default:
//!
//! ```text
//! cd bridge && ./gradlew jar && cd ..
//! cargo test -p logos-bridge-client --test learn_abm_models -- --ignored --test-threads=1
//! ```

use std::path::PathBuf;

use logos_bridge_client::protocol::NlValue;
use logos_bridge_client::{Bridge, BridgeConfig, find_netlogo_home};

const NETLOGO_VERSION: &str = "7.0.4";

fn repo() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .ancestors()
        .nth(2)
        .unwrap()
        .to_path_buf()
}

fn spawn() -> Bridge {
    let home = find_netlogo_home(NETLOGO_VERSION).expect("NetLogo 7.0.4; set LOGOS_NETLOGO_HOME");
    let jar = repo().join("bridge/build/libs/logos-bridge-0.0.0.jar");
    Bridge::spawn(&BridgeConfig::new(home, NETLOGO_VERSION, jar)).expect("bridge")
}

fn model(unit: u32, file: &str) -> PathBuf {
    repo()
        .join("examples/learn-abm")
        .join(format!("unit-{unit}"))
        .join(format!("{file}.nlogox"))
}

/// (unit, file) of every model a unit ships.
const MODELS: &[(u32, &str)] = &[
    (2, "neighbors"),
    (2, "neighbors-starter"),
    (3, "footpaths"),
    (3, "footpaths-starter"),
    (4, "give-and-take-starter"),
    (5, "shifting-fields"),
    (5, "shifting-fields-starter"),
    (6, "rewire-and-spread"),
    (6, "rewire-and-spread-starter"),
];

fn number(v: &Result<NlValue, logos_bridge_client::protocol::RpcError>) -> f64 {
    match v {
        Ok(NlValue::Number(n)) => *n,
        other => panic!("expected a number, got {other:?}"),
    }
}

/// Every model compiles in NetLogo's own compiler, sets up and runs 20 ticks.
#[test]
#[ignore = "needs NetLogo 7.0.4 and the bridge jar"]
fn every_learn_abm_model_opens_and_runs() {
    let bridge = spawn();
    for (unit, file) in MODELS {
        let path = model(*unit, file);
        let ws = bridge
            .open(&path)
            .unwrap_or_else(|e| panic!("{file}: {e}"))
            .workspace;
        bridge
            .command(ws, "random-seed 1 setup")
            .unwrap_or_else(|e| panic!("{file}: setup: {e}"));
        bridge
            .command(ws, "repeat 20 [ go ]")
            .unwrap_or_else(|e| panic!("{file}: go: {e}"));
        let r = bridge.observe(ws, &["ticks"]).unwrap();
        assert!(number(&r.values[0]) >= 1.0, "{file}: ticks");
    }
    bridge.shutdown().unwrap();
}

/// Unit 6: the rewiring leaves the number of links alone and replaces the share the slider says;
/// the two nw measures return numbers.
#[test]
#[ignore = "needs NetLogo 7.0.4 and the bridge jar"]
fn unit_6_rewiring_counts_and_measures() {
    let bridge = spawn();
    let ws = bridge
        .open(model(6, "rewire-and-spread"))
        .unwrap()
        .workspace;
    bridge
        .command(
            ws,
            "set network-type \"small world\" set rewire-percent 20 random-seed 3 setup",
        )
        .unwrap();
    let r = bridge
        .observe(
            ws,
            &[
                "count links",
                "rewired",
                "average-path-length",
                "average-clustering",
            ],
        )
        .unwrap();
    assert_eq!(number(&r.values[0]), 200.0);
    assert_eq!(number(&r.values[1]), 40.0);
    assert!(number(&r.values[2]) > 0.0);
    assert!(number(&r.values[3]) > 0.0);
    bridge.shutdown().unwrap();
}

/// Unit 3: the houses match the slider and nobody stands in the pond.
#[test]
#[ignore = "needs NetLogo 7.0.4 and the bridge jar"]
fn unit_3_houses_match_the_slider_and_nobody_walks_on_water() {
    let bridge = spawn();
    let ws = bridge.open(model(3, "footpaths")).unwrap().workspace;
    for n in [3, 6, 10] {
        bridge
            .command(
                ws,
                &format!("set number-of-houses {n} set pond? true random-seed {n} setup"),
            )
            .unwrap();
        for _ in 0..30 {
            bridge.command(ws, "repeat 5 [ go ]").unwrap();
            let r = bridge
                .observe(
                    ws,
                    &[
                        "count houses",
                        "count walkers with [ [ water? ] of patch-here ]",
                    ],
                )
                .unwrap();
            assert_eq!(number(&r.values[0]), n as f64);
            assert_eq!(number(&r.values[1]), 0.0);
        }
    }
    bridge.shutdown().unwrap();
}

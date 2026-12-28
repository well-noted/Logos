//! Primitives whose finer rules were measured from NetLogo 7.0.4 as a black box: small models
//! (`tests/data/measured/*.nlogox`) whose `setup` collects many answers of a primitive in the
//! global `out`, and NetLogo's answers beside them (`*.txt`, one item of `out` a line, then the
//! next random number, which shows that as many were drawn). The native engine's must be the
//! same, character for character. By the start of the models' names:
//!
//! - `face`: `facexy`, `towardsxy` and `distancexy` to points whole worlds away
//! - `steps`, `ahead`: `dx`, `dy`, the moves and the patches ahead at headings a hair off the
//!   axes, where NetLogo takes tiny parts as 0 for some of them
//! - `radius`, `cone`: the order and the members of `in-radius` and `in-cone` in small worlds,
//!   near edges, and with radii longer than the world
//! - `hill`: `uphill` and `downhill` with no better neighbor, ties, tied turtles and odd values
//! - `places`: `setxy`, `move-to`, `home` and their kin across a wrapping edge, with the pen
//!   down or up and with tied turtles
//! - `circle`, `spring`, `tutte`: the layouts with tied turtles and past the edges.
//!   (`layout-radial` with tied turtles isn't here: NetLogo gives other places on each run)
//! - `compare`: `<` and its kin on every kind of value, dead agents too
//! - `link-errors`: links that can't be made, and what was drawn before the error
//! - `breeds`: breed variables when a turtle or a link changes breed
//! - `plot`: plots' code and its random numbers
//! - `nw`: PageRank and closeness, to the last digit
//!
//! To record again (needs NetLogo 7.0.4 and the bridge jar; `LOGOS_BRIDGE_JAR` names one):
//! `cargo test --release -p logos-native-bridge --test measured -- --ignored record`.

use std::path::{Path, PathBuf};
use std::time::Duration;

use logos_bridge_client::{Bridge, BridgeConfig};
use serde_json::{Value as Json, json};

fn folder() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/data/measured")
}

/// The models, by name.
fn models() -> Vec<PathBuf> {
    let mut models: Vec<PathBuf> = std::fs::read_dir(folder())
        .expect("the models' folder")
        .map(|entry| entry.unwrap().path())
        .filter(|path| path.extension().is_some_and(|e| e == "nlogox"))
        .collect();
    models.sort();
    models
}

/// The items of `out` after `setup`, each as `word` writes it, then the next random number.
fn answers(bridge: &Bridge, model: &Path) -> Vec<String> {
    let text = std::fs::read_to_string(model).expect("the model");
    let opened = bridge.open_string(&text).expect("open");
    assert!(opened.compiled, "{}: {:?}", model.display(), opened.errors);
    let ws = opened.workspace;
    bridge
        .command_with_timeout(ws, "random-seed 42 setup", Duration::from_secs(120))
        .expect("setup");
    let observed = bridge
        .call(
            "workspace.observe",
            json!({
                "workspace": ws,
                "reporters": ["map [ item-of-out -> (word item-of-out) ] out", "(word random-float 1)"],
            }),
            Duration::from_secs(120),
        )
        .expect("observe");
    let _ = bridge.dispose(ws);
    let text = |v: &Json| v.as_str().expect("a string").to_owned();
    let mut lines: Vec<String> = observed["values"][0]["ok"]
        .as_array()
        .unwrap_or_else(|| panic!("{}: {}", model.display(), observed["values"][0]))
        .iter()
        .map(text)
        .collect();
    lines.push(text(&observed["values"][1]["ok"]));
    lines
}

#[test]
#[ignore = "needs NetLogo 7.0.4 and the bridge jar; writes tests/data/measured/*.txt"]
fn record() {
    let home = logos_bridge_client::find_netlogo_home("7.0.4").expect("NetLogo 7.0.4");
    let jar = std::env::var_os("LOGOS_BRIDGE_JAR")
        .map(PathBuf::from)
        .unwrap_or_else(|| {
            Path::new(env!("CARGO_MANIFEST_DIR"))
                .join("../../bridge/build/libs/logos-bridge-0.0.0.jar")
        });
    let bridge = Bridge::spawn(&BridgeConfig::new(home, "7.0.4", jar)).expect("the bridge");
    for model in models() {
        let lines = answers(&bridge, &model);
        std::fs::write(model.with_extension("txt"), lines.join("\n") + "\n").unwrap();
    }
    let _ = bridge.shutdown();
}

#[test]
fn the_measured_rules_match_netlogo() {
    let bridge = logos_native_bridge::start().expect("the native bridge");
    let mut differ = Vec::new();
    let models = models();
    assert!(!models.is_empty());
    for model in &models {
        let name = model.file_stem().unwrap().to_string_lossy().into_owned();
        let recorded = std::fs::read_to_string(model.with_extension("txt")).expect("a recording");
        let want: Vec<&str> = recorded.lines().collect();
        let got = answers(&bridge, model);
        if want.len() != got.len() {
            differ.push(format!(
                "{name}: {} answers, NetLogo has {}",
                got.len(),
                want.len()
            ));
        }
        let wrong: Vec<usize> = (0..want.len().min(got.len()))
            .filter(|&i| want[i] != got[i])
            .collect();
        if let Some(&i) = wrong.first() {
            differ.push(format!(
                "{name}: {} of {} answers differ, first number {i}\n  NetLogo: {}\n  native:  {}",
                wrong.len(),
                want.len(),
                want[i],
                got[i]
            ));
        }
    }
    assert!(differ.is_empty(), "{}", differ.join("\n"));
}

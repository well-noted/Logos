//! The `resource` extension on the native engine, against NetLogo 7.0.4: the resources a model
//! file bundles, their names and their data as NetLogo reads them from the file (text with
//! entities, whitespace around it, Base64), and the error for a name it doesn't have.
//! NetLogo's answers are in `tests/data/resource.json`.
//!
//! To record again (needs NetLogo 7.0.4 and the bridge jar; `LOGOS_BRIDGE_JAR` names one):
//! `cargo test -p logos-native-bridge --test resource -- --ignored record`.

use std::path::{Path, PathBuf};
use std::time::Duration;

use logos_bridge_client::{Bridge, BridgeConfig};
use serde_json::{Value as Json, json};

const REPORTERS: &[&str] = &[
    "resource:list",
    "resource:get \"notes\"",
    "resource:get \"padded\"",
    "resource:get \"pic\"",
    "resource:get \"blank\"",
    "length resource:get \"pic\"",
    "resource:get \"NOTES\"",
    "resource:get \"missing\"",
    "resource:get \"\"",
];

fn model() -> String {
    r#"<?xml version="1.0" encoding="utf-8"?>
<model version="NetLogo 7.0.4" snapToGrid="true">
  <code><![CDATA[extensions [ resource ]]]></code>
  <widgets>
    <view x="210" wrappingAllowedX="true" y="10" frameRate="30.0" minPycor="-16" height="439" showTickCounter="true" patchSize="13.0" fontSize="10" wrappingAllowedY="true" width="439" tickCounterLabel="ticks" maxPycor="16" updateMode="1" maxPxcor="16" minPxcor="-16"></view>
  </widgets>
  <info></info>
  <turtleShapes></turtleShapes>
  <linkShapes></linkShapes>
  <resources>
    <resource name="notes" extension="txt">one,two &amp; three
&lt;four&gt; "five"</resource>
    <resource name="padded" extension="csv">
  a,b
  1,2
</resource>
    <resource name="pic" extension="png">iVBORw0KGgoAAAANSUhEUgAAAAIAAAABCAIAAAB7QOjdAAAAEElEQVR4nGP4z8DwnwEIABfqAv7Vt6RgAAAAAElFTkSuQmCC</resource>
    <resource name="blank" extension="txt"></resource>
  </resources>
</model>
"#
    .to_owned()
}

fn data_file() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/data/resource.json")
}

/// The answers on a bridge: each reporter's value or error.
fn answers(bridge: &Bridge) -> Json {
    let opened = bridge.open_string(&model()).expect("open");
    assert!(
        opened.compiled,
        "the model doesn't compile: {:?}",
        opened.errors
    );
    let observed = bridge
        .call(
            "workspace.observe",
            json!({ "workspace": opened.workspace, "reporters": REPORTERS }),
            Duration::from_secs(120),
        )
        .expect("observe");
    let _ = bridge.dispose(opened.workspace);
    Json::Array(
        observed["values"]
            .as_array()
            .unwrap()
            .iter()
            .map(|v| match v.get("error") {
                Some(e) => json!({ "error": e["message"] }),
                None => v.clone(),
            })
            .collect(),
    )
}

#[test]
#[ignore = "needs NetLogo 7.0.4 and the bridge jar; writes tests/data/resource.json"]
fn record() {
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

#[test]
fn resource_matches_netlogo() {
    let want: Json =
        serde_json::from_str(&std::fs::read_to_string(data_file()).expect("the recording"))
            .unwrap();
    let bridge = logos_native_bridge::start().expect("the native bridge");
    let got = answers(&bridge);
    let mut differ = Vec::new();
    for (i, r) in REPORTERS.iter().enumerate() {
        if want.get(i) != got.get(i) {
            differ.push(format!(
                "{r}\n  NetLogo: {}\n  native:  {}",
                want.get(i).unwrap_or(&Json::Null),
                got.get(i).unwrap_or(&Json::Null)
            ));
        }
    }
    assert!(differ.is_empty(), "{}", differ.join("\n"));
}

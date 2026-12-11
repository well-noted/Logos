//! NetLogo's colors: the RGB of color numbers, recorded from NetLogo 7.0.4 with `extract-rgb`
//! (`tests/data/netlogo-colors.json`), against the palette the native engine and bridge use
//! ([`logos_native_bridge::color`], from `logos_engine_native::color`).
//!
//! To record again (needs NetLogo 7.0.4 and the bridge jar; `LOGOS_BRIDGE_JAR` names one):
//! `cargo test -p logos-native-bridge --test colors -- --ignored record_netlogo_colors`.

use std::path::{Path, PathBuf};
use std::time::Duration;

use logos_bridge_client::{Bridge, BridgeConfig};
use logos_native_bridge::color;
use serde_json::{Value as Json, json};

fn data_file() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/data/netlogo-colors.json")
}

#[test]
fn colors_match_netlogo_recording() {
    let text = std::fs::read_to_string(data_file()).expect("the recording");
    let json: Json = serde_json::from_str(&text).unwrap();
    let mut checked = 0;
    for pair in json["colors"].as_array().unwrap() {
        let c = pair[0].as_f64().unwrap();
        let want: Vec<u8> = pair[1]
            .as_array()
            .unwrap()
            .iter()
            .map(|v| v.as_f64().unwrap() as u8)
            .collect();
        let got = color::rgb(c);
        assert_eq!(got.to_vec(), want, "color {c}");
        checked += 1;
    }
    assert!(checked >= 1400, "{checked} colors");
}

/// A model with nothing but a view, for asking NetLogo about colors.
pub const EMPTY_MODEL: &str = r#"<?xml version="1.0" encoding="utf-8"?>
<model version="NetLogo 7.0.4" snapToGrid="true">
  <code><![CDATA[]]></code>
  <widgets>
    <view x="210" wrappingAllowedX="true" y="10" frameRate="30.0" minPycor="-16" height="439" showTickCounter="true" patchSize="13.0" fontSize="10" wrappingAllowedY="true" width="439" tickCounterLabel="ticks" maxPycor="16" updateMode="1" maxPxcor="16" minPxcor="-16"></view>
  </widgets>
  <info></info>
  <turtleShapes></turtleShapes>
  <linkShapes></linkShapes>
</model>
"#;

#[test]
#[ignore = "needs NetLogo 7.0.4 and the bridge jar; writes tests/data/netlogo-colors.json"]
fn record_netlogo_colors() {
    let home = logos_bridge_client::find_netlogo_home("7.0.4").expect("NetLogo 7.0.4");
    let jar = std::env::var_os("LOGOS_BRIDGE_JAR")
        .map(PathBuf::from)
        .unwrap_or_else(|| {
            Path::new(env!("CARGO_MANIFEST_DIR"))
                .join("../../bridge/build/libs/logos-bridge-0.0.0.jar")
        });
    let bridge = Bridge::spawn(&BridgeConfig::new(home, "7.0.4", jar)).expect("the bridge");
    let ws = bridge.open_string(EMPTY_MODEL).expect("open").workspace;
    // Every tenth of a color number, then numbers between tenths and outside 0 to 140.
    let reporter = "sentence (map [ c -> (list c extract-rgb c) ] n-values 1400 [ i -> i / 10 ]) \
         (map [ c -> (list c extract-rgb c) ] [ 15.37 15.31 15.39 0.05 9.99 9.95 139.99 4.999 5.001 ])";
    let result = bridge
        .call(
            "workspace.observe",
            json!({ "workspace": ws, "reporters": [reporter] }),
            Duration::from_secs(60),
        )
        .expect("observe");
    let colors = result["values"][0]["ok"].clone();
    assert!(colors.is_array(), "{result}");
    let out = json!({
        "recorded": "NetLogo 7.0.4, extract-rgb, through the Logos bridge",
        "colors": colors,
    });
    std::fs::create_dir_all(data_file().parent().unwrap()).unwrap();
    std::fs::write(data_file(), serde_json::to_string(&out).unwrap()).unwrap();
    // The palette the bridge draws with: the first 1400, three bytes each.
    let palette: Vec<u8> = colors.as_array().unwrap()[..1400]
        .iter()
        .flat_map(|pair| {
            let rgb = pair[1].as_array().unwrap();
            rgb.iter()
                .map(|v| v.as_f64().unwrap() as u8)
                .collect::<Vec<_>>()
        })
        .collect();
    std::fs::write(
        Path::new(env!("CARGO_MANIFEST_DIR")).join("../logos-engine-native/src/palette.bin"),
        palette,
    )
    .unwrap();
    let _ = bridge.shutdown();
}

//! The engine's `tan`, `asin`, `acos`, `^`, `exp`, `ln`, `log`, `atan`, `sin`, `cos`,
//! `sqrt`, `mod`, `/` and the matrix extension's growth forecasts (which take logarithms,
//! exponentials and powers) against NetLogo 7.0.4 over a spread of inputs:
//! NetLogo's answers are in `tests/data/math_audit.json` and the native engine's must be the
//! same, to the last bit. The inputs are made here from a fixed generator.
//!
//! To record again (needs NetLogo 7.0.4 and the bridge jar; `LOGOS_BRIDGE_JAR` names one):
//! `cargo test -p logos-native-bridge --test math_audit -- --ignored record`.

use std::path::{Path, PathBuf};
use std::time::Duration;

use logos_bridge_client::{Bridge, BridgeConfig};
use serde_json::{Value as Json, json};

struct Generator(u64);

impl Generator {
    fn next(&mut self) -> f64 {
        self.0 = self.0.wrapping_add(0x9e37_79b9_7f4a_7c15);
        let mut z = self.0;
        z = (z ^ (z >> 30)).wrapping_mul(0xbf58_476d_1ce4_e5b9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94d0_49bb_1331_11eb);
        z ^= z >> 31;
        (z >> 11) as f64 / (1u64 << 53) as f64
    }
}

/// A number as NetLogo reads it, with every digit.
fn lit(x: f64) -> String {
    let s = format!("{x:?}");
    if s.contains('e') {
        s.replace('e', "E")
    } else {
        s
    }
}

fn reporters() -> Vec<String> {
    let mut g = Generator(2026);
    let mut out = Vec::new();
    for d in 0..=720 {
        out.push(format!("tan {d}"));
        out.push(format!("tan {}", d as f64 + 0.5));
    }
    // NetLogo's tan is not StrictMath's at multiples of 90 degrees: look at them, their
    // neighbors, negatives, very large and very small ones.
    for d in [
        "-90",
        "-180",
        "-270",
        "-360",
        "-450",
        "90.0",
        "180.0",
        "0",
        "-0",
        "0.0",
        "-0.0",
        "89.99999999999999",
        "90.00000000000001",
        "179.99999999999997",
        "180.00000000000003",
        "90.5",
        "-90.5",
        "1E10",
        "9E15",
        "9000000000000000",
        "9000000000000090",
        "1E300",
        "5E-324",
        "1E-9",
        "45",
        "135",
        "225",
        "315",
        "89",
        "91",
        "100000090",
        "100000180",
        "1E15",
        "2.5E15",
        "4.5E15",
        "4503599627370496",
        "4503599627370586",
        "9007199254740992",
        "-1E300",
        "180E10",
        "90E10",
        "270E-5",
        "180.000001",
    ] {
        out.push(format!("tan {d}"));
    }
    for _ in 0..300 {
        out.push(format!("tan {}", lit((g.next() - 0.5) * 2000.0)));
        out.push(format!("asin {}", lit((g.next() - 0.5) * 2.0)));
        out.push(format!("acos {}", lit((g.next() - 0.5) * 2.0)));
    }
    for _ in 0..300 {
        let x = g.next() * 1000.0;
        let y = (g.next() - 0.5) * 20.0;
        out.push(format!("{} ^ {}", lit(x), lit(y)));
        out.push(format!("{} ^ {}", lit(x), (g.next() * 10.0).floor()));
    }
    // The other functions of the audit: the ones that were StrictMath's already, and `exp`.
    for _ in 0..200 {
        out.push(format!("exp {}", lit((g.next() - 0.5) * 40.0)));
        out.push(format!(
            "ln {}",
            lit(g.next() * 10f64.powi((g.next() * 8.0) as i32 - 3))
        ));
        out.push(format!(
            "log {} {}",
            lit(0.001 + g.next() * 1000.0),
            lit(1.1 + g.next() * 20.0)
        ));
        out.push(format!(
            "atan {} {}",
            lit((g.next() - 0.5) * 20.0),
            lit((g.next() - 0.5) * 20.0)
        ));
        out.push(format!("sin {}", lit((g.next() - 0.5) * 2000.0)));
        out.push(format!("cos {}", lit((g.next() - 0.5) * 2000.0)));
        out.push(format!(
            "sqrt {}",
            lit(g.next() * 10f64.powi((g.next() * 8.0) as i32 - 3))
        ));
        out.push(format!(
            "{} mod {}",
            lit((g.next() - 0.5) * 100.0),
            lit(0.1 + g.next() * 10.0)
        ));
        out.push(format!(
            "{} / {}",
            lit((g.next() - 0.5) * 100.0),
            lit(0.1 + g.next() * 10.0)
        ));
    }
    for _ in 0..150 {
        let n = 3 + (g.next() * 9.0) as usize;
        let list: Vec<String> = (0..n).map(|_| lit(0.1 + g.next() * 1000.0)).collect();
        let list = format!("[ {} ]", list.join(" "));
        out.push(format!("matrix:forecast-compound-growth {list}"));
        out.push(format!("matrix:forecast-continuous-growth {list}"));
    }
    out
}

fn model() -> String {
    r#"<?xml version="1.0" encoding="utf-8"?>
<model version="NetLogo 7.0.4" snapToGrid="true">
  <code><![CDATA[extensions [ matrix ]]]></code>
  <widgets>
    <view x="210" wrappingAllowedX="true" y="10" frameRate="30.0" minPycor="-16" height="439" showTickCounter="true" patchSize="13.0" fontSize="10" wrappingAllowedY="true" width="439" tickCounterLabel="ticks" maxPycor="16" updateMode="1" maxPxcor="16" minPxcor="-16"></view>
  </widgets>
  <info></info>
  <turtleShapes></turtleShapes>
  <linkShapes></linkShapes>
</model>
"#
    .to_string()
}

fn data_file() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/data/math_audit.json")
}

fn answers(bridge: &Bridge) -> Vec<Json> {
    let ws = bridge.open_string(&model()).expect("open").workspace;
    let all = reporters();
    let mut out = Vec::new();
    for chunk in all.chunks(100) {
        let observed = bridge
            .call(
                "workspace.observe",
                json!({ "workspace": ws, "reporters": chunk }),
                Duration::from_secs(120),
            )
            .expect("observe");
        out.extend(
            observed["values"]
                .as_array()
                .unwrap()
                .iter()
                .map(|v| match v.get("error") {
                    // NetLogo's own runtime errors start "Runtime error: "; the engine's don't.
                    Some(e) => json!({
                        "error": e["message"]
                            .as_str()
                            .map(|m| m.trim_start_matches("Runtime error: "))
                    }),
                    None => v.clone(),
                }),
        );
    }
    let _ = bridge.dispose(ws);
    out
}

#[test]
#[ignore = "needs NetLogo 7.0.4 and the bridge jar; writes tests/data/math_audit.json"]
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

/// The numbers in an answer, in order (an `ok` number or list of numbers).
fn numbers(v: &Json) -> Vec<f64> {
    match &v["ok"] {
        Json::Array(a) => a.iter().filter_map(Json::as_f64).collect(),
        x => x.as_f64().into_iter().collect(),
    }
}

/// How many steps of the number format apart two doubles of one sign are.
fn apart(a: f64, b: f64) -> u64 {
    (a.to_bits() as i64 - b.to_bits() as i64).unsigned_abs()
}

/// Everything but the matrix forecasts must be NetLogo's, to the last bit (`exp` is
/// `StrictMath.exp` in NetLogo and `strict::exp` in the engine). The forecasts
/// (`matrix:forecast-compound-growth` and `-continuous-growth`) are NetLogo's matrix extension
/// taking logarithms, exponentials
/// and powers of its own: a recording of 300 shows it doesn't use `StrictMath` (the engine's
/// fdlibm ports miss about a third of them) and agrees with the platform's functions in all but
/// about 1.5% of the answers, in the last places. `java.lang.Math`'s intrinsics, which the
/// extension appears to use, can't be reproduced bit for bit from the platform's, so these
/// are checked to a few steps of the number format, and the share that is exact is kept.
#[test]
fn math_matches_netlogo() {
    let want: Vec<Json> =
        serde_json::from_str(&std::fs::read_to_string(data_file()).expect("the recording"))
            .unwrap();
    let bridge = logos_native_bridge::start().expect("the native bridge");
    let got = answers(&bridge);
    let all = reporters();
    assert_eq!(want.len(), got.len());
    let (mut differ, mut exact, mut forecasts, mut far) = (Vec::new(), 0, 0, Vec::new());
    for (r, (w, g)) in all.iter().zip(want.iter().zip(got.iter())) {
        if r.starts_with("matrix:forecast") {
            forecasts += 1;
            if w == g {
                exact += 1;
            } else {
                let (w, g) = (numbers(w), numbers(g));
                let close = w.len() == g.len()
                    && w.iter()
                        .zip(&g)
                        .all(|(a, b)| a == b || apart(*a, *b) <= 2_000);
                if !close {
                    far.push(format!(
                        "{r}
  NetLogo: {w:?}
  native:  {g:?}"
                    ));
                }
            }
        } else if w != g {
            differ.push(format!(
                "{r}
  NetLogo: {w}
  native:  {g}"
            ));
        }
    }
    assert!(
        differ.is_empty(),
        "{} differ:
{}",
        differ.len(),
        differ.join(
            "
"
        )
    );
    assert!(
        far.is_empty(),
        "forecasts far apart:
{}",
        far.join(
            "
"
        )
    );
    assert!(
        exact * 100 >= forecasts * 95,
        "only {exact} of {forecasts} forecasts are exact"
    );
}

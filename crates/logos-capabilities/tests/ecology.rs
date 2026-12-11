//! The ecological process library (`ecology.*`): the capabilities on a copy of AA4, the names
//! the generated code uses, and, in NetLogo 7.0.4, that the generated code compiles and gives
//! each model's published relationships.
//!
//! The NetLogo tests are ignored by default because they need NetLogo 7.0.4 and the bridge jar
//! (`LOGOS_BRIDGE_JAR`, or `bridge/build/libs/logos-bridge-0.0.0.jar` in the repository):
//!
//! ```text
//! cargo test -p logos-capabilities --test ecology -- --ignored --test-threads=1
//! ```

use std::path::{Path, PathBuf};

use logos_capabilities::ecology::*;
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
fn lists_applies_and_sets_up_a_tournament() {
    let dir = aa4();
    let (layer, s) = editing(dir.path());

    let catalog = call(&layer, s, "ecology.list_models", json!({}));
    let kinds = catalog["kinds"].as_array().unwrap();
    assert_eq!(kinds.len(), 2);
    assert_eq!(kinds[0]["kind"], "wind-erosion");
    assert_eq!(kinds[0]["models"].as_array().unwrap().len(), 6);
    assert_eq!(kinds[1]["models"].as_array().unwrap().len(), 3);
    assert!(
        kinds[0]["models"][1]["reference"]
            .as_str()
            .unwrap()
            .contains("Bagnold")
    );

    let before = call(&layer, s, "ecology.read", json!({}));
    assert_eq!(before["present"], false);
    assert_eq!(before["included"], false);

    let applied = call(
        &layer,
        s,
        "ecology.apply",
        json!({
            "process": "wind-erosion",
            "config": {
                "model": "owen-1964",
                "models": ["owen-1964", "bagnold-1941"],
                "inputs": { "wind-speed": "6", "vegetation-cover": "0.2" },
            },
        }),
    );
    assert!(dir.path().join(SETTINGS_FILE).is_file());
    assert!(dir.path().join(NLS_FILE).is_file());
    assert_eq!(applied["change"]["unchanged"], false);
    assert_eq!(applied["state"]["included"], true);
    let unmapped = applied["state"]["unmappedInputs"]["wind-erosion"]
        .as_array()
        .unwrap();
    assert!(unmapped.contains(&json!("grain-diameter")), "{unmapped:?}");
    assert!(!unmapped.contains(&json!("wind-speed")), "{unmapped:?}");

    let nls = std::fs::read_to_string(dir.path().join(NLS_FILE)).unwrap();
    let parsed = logos_syntax::parse(&nls);
    assert!(parsed.errors.is_empty(), "{:?}", parsed.errors);
    let text = std::fs::read_to_string(dir.path().join(MODEL)).unwrap();
    let model = Nlogox::parse(&text).unwrap();
    let code = model.code().unwrap();
    assert!(code.contains("\"ecology.nls\""));
    assert!(code.contains("wind-erosion-loss"));
    let widgets = model.typed_widgets();
    for v in [
        "wind-erosion-model",
        "wind-bins",
        "wind-weibull-k",
        "bagnold-c",
        "shao-lu-an",
    ] {
        assert!(
            widgets.iter().any(|w| w.data.variable() == Some(v)),
            "no widget for {v}"
        );
    }

    // Applying the same settings again changes nothing in the model.
    let again = call(&layer, s, "ecology.apply", json!({}));
    assert_eq!(again["change"]["unchanged"], true);

    // An input the kind doesn't have is refused.
    let refused = layer.call(
        s,
        "ecology.apply",
        json!({ "process": "wind-erosion", "config": { "inputs": { "wind": "5" } } }),
    );
    assert!(refused.is_err());

    let t = call(
        &layer,
        s,
        "ecology.tournament",
        json!({
            "process": "wind-erosion",
            "models": ["bagnold-1941", "owen-1964", "white-1979"],
            "repetitions": 4,
            "time_limit": 24,
        }),
    );
    assert_eq!(t["experiment"], "wind-erosion-model-tournament");
    assert_eq!(t["variable"], "wind-erosion-model");
    assert_eq!(t["metrics"][0], "wind-erosion-cumulative-loss");
    let text = std::fs::read_to_string(dir.path().join(MODEL)).unwrap();
    let exps = logos_experiment::behaviorspace::parse_experiments(&text).unwrap();
    let e = exps
        .iter()
        .find(|e| e.name == "wind-erosion-model-tournament")
        .unwrap();
    assert!(
        e.setup
            .starts_with("random-seed (1000 + ecology-replicate)"),
        "{}",
        e.setup
    );
    assert_eq!(e.runs().len(), 3 * 4);
    // The tournament's models are compiled in, and the chooser offers them.
    let settings = EcologySettings::load(dir.path()).unwrap().unwrap();
    assert_eq!(
        settings.processes["wind-erosion"].active_models(),
        [
            ProcessModel::Bagnold1941,
            ProcessModel::Owen1964,
            ProcessModel::White1979
        ]
    );
    // The host's mapping survives the tournament.
    assert_eq!(settings.processes["wind-erosion"].inputs["wind-speed"], "6");
    let companion = dir.path().join("AA4-Combined.experiments.toml");
    let doc: toml::Value = toml::from_str(&std::fs::read_to_string(companion).unwrap()).unwrap();
    let items = doc["experiments"]["wind-erosion-model-tournament"]["analysis"]["items"]
        .as_array()
        .unwrap();
    assert_eq!(
        items[0]["kind"].as_str(),
        Some("paradigm_tournament_comparison")
    );
    // The models' metrics over time get one line for each model.
    assert_eq!(items[1]["kind"].as_str(), Some("line_over_ticks"));
    assert_eq!(
        items[1]["bindings"]["group_param"].as_str(),
        Some("wind-erosion-model")
    );
    // And how many replicates are enough.
    assert_eq!(items[2]["kind"].as_str(), Some("replicates_needed_cv"));
    assert_eq!(
        items[2]["bindings"]["replicate_param"].as_str(),
        Some("ecology-replicate")
    );
}

/// Every name of the library's the generated code uses is declared: a procedure of the file, a
/// global of the file, a slider, a model chooser or a patch variable. NetLogo refuses a file
/// that uses a name no one declares.
#[test]
fn generated_code_declares_every_name_it_uses() {
    let mut cases: Vec<EcologySettings> = ProcessModel::all()
        .iter()
        .map(|&m| EcologySettings::starter(m.kind().as_str(), m))
        .collect();
    let mut all = EcologySettings::default();
    for &k in ProcessKind::all() {
        let models: Vec<ProcessModel> = ProcessModel::all()
            .iter()
            .copied()
            .filter(|m| m.kind() == k)
            .collect();
        let mut cfg = ProcessConfig::starter(models[0]);
        cfg.models = models;
        all.processes.insert(k.as_str().into(), cfg);
    }
    cases.push(all);
    for settings in cases {
        let nls = generate_nls(&settings);
        let mut declared: Vec<String> = Vec::new();
        for line in nls.lines() {
            let mut words = line.split_whitespace();
            match words.next() {
                Some("to" | "to-report") => declared.extend(words.next().map(str::to_owned)),
                Some("globals") => declared.extend(
                    line.split(|c: char| c.is_whitespace() || "[]".contains(c))
                        .skip(1)
                        .filter(|w| !w.is_empty())
                        .map(str::to_owned),
                ),
                _ => {}
            }
        }
        declared.extend(settings.required_sliders().into_iter().map(|s| s.name));
        declared.extend(settings.patch_vars());
        for (p, cfg) in &settings.processes {
            if cfg.is_multi_model() {
                declared.push(settings.chooser(p));
            }
        }
        let ours: Vec<String> = settings
            .name_map()
            .pairs()
            .iter()
            .map(|(_, n)| n.clone())
            .collect();
        let mut missing = Vec::new();
        for line in nls.lines() {
            let code: String = line.split(';').next().unwrap_or("").to_owned();
            let code: String = code.split('"').step_by(2).collect::<Vec<_>>().join(" ");
            for t in code.split(|c: char| c.is_whitespace() || "[]()".contains(c)) {
                if ours.iter().any(|o| o == t) && !declared.iter().any(|d| d == t) {
                    missing.push(t.to_owned());
                }
            }
        }
        assert!(
            missing.is_empty(),
            "{:?}: undeclared {missing:?}",
            settings.processes.keys().collect::<Vec<_>>()
        );
    }
}

// ============================================================================
// NetLogo 7.0.4
// ============================================================================

use logos_bridge_client::protocol::NlValue;
use logos_bridge_client::{Bridge, BridgeConfig, find_netlogo_home};

const NETLOGO_VERSION: &str = "7.0.4";

/// A host model whose inputs are globals the tests set.
const HOST: &str = r#"<?xml version="1.0" encoding="utf-8"?>
<model version="NetLogo 7.0.4" snapToGrid="true">
  <code><![CDATA[globals [ t-wind t-days t-cover t-moist t-clay t-d t-z0 t-lambda t-length t-ei t-pe t-precip t-temp t-r t-cap t-use
  t-raind t-solar t-snow t-sand t-silt t-om t-caco3 t-rh t-rs t-angle t-crr t-flat t-sa t-k ]
patches-own [ topsoil ]

to setup
  clear-all
  set t-wind 8 set t-days 1 set t-cover 0 set t-moist 0 set t-clay 10 set t-d 250 set t-z0 0.001
  set t-lambda 0 set t-length 400 set t-ei 86 set t-pe 29 set t-precip 20 set t-temp 20
  set t-r 50 set t-cap 100 set t-use 0
  set t-raind 0 set t-solar 20 set t-snow 0 set t-sand 30 set t-silt 50 set t-om 1.5 set t-caco3 0
  set t-rh 0 set t-rs 100 set t-angle 0 set t-crr 0 set t-flat 0 set t-sa 0 set t-k 1
  ask patches [ set topsoil 1 ]
  reset-ticks
end

to go
  ask patches [ wind-erosion-step ]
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

fn host_settings() -> EcologySettings {
    let mut s = EcologySettings::default();
    let wind_models = vec![
        ProcessModel::Chepil1962,
        ProcessModel::Bagnold1941,
        ProcessModel::Owen1964,
        ProcessModel::Kawamura1951,
        ProcessModel::White1979,
        ProcessModel::Rweq1998,
    ];
    let mut wind = ProcessConfig::starter(ProcessModel::Owen1964);
    wind.models = wind_models;
    for (k, v) in [
        ("wind-speed", "t-wind"),
        ("step-days", "t-days"),
        ("vegetation-cover", "t-cover"),
        ("soil-moisture", "t-moist"),
        ("clay", "t-clay"),
        ("grain-diameter", "t-d"),
        ("roughness-length", "t-z0"),
        ("frontal-area-index", "t-lambda"),
        ("field-length", "t-length"),
        ("erodibility-index", "t-ei"),
        ("pe-index", "t-pe"),
        ("ridge-roughness-factor", "t-k"),
        ("precipitation-mm", "t-precip"),
        ("temperature-c", "t-temp"),
        ("rain-days", "t-raind"),
        ("solar-radiation", "t-solar"),
        ("snow-cover", "t-snow"),
        ("sand", "t-sand"),
        ("silt", "t-silt"),
        ("organic-matter", "t-om"),
        ("caco3", "t-caco3"),
        ("ridge-height", "t-rh"),
        ("ridge-spacing", "t-rs"),
        ("wind-angle", "t-angle"),
        ("random-roughness", "t-crr"),
        ("flat-residue-cover", "t-flat"),
        ("silhouette-area", "t-sa"),
    ] {
        wind.inputs.insert(k.into(), v.into());
    }
    wind.output = Some(OutputMapping {
        variable: "topsoil".into(),
        scale: "1 / 390".into(),
        min: Some(0.0),
        max: None,
    });
    s.processes.insert("wind-erosion".into(), wind);
    let mut soil = ProcessConfig::starter(ProcessModel::Janssen2010Hysteresis);
    soil.models = vec![
        ProcessModel::Janssen2010Reversible,
        ProcessModel::Janssen2010Irreversible,
    ];
    for (k, v) in [("resource", "t-r"), ("capacity", "t-cap"), ("use", "t-use")] {
        soil.inputs.insert(k.into(), v.into());
    }
    s.processes.insert("soil-quality".into(), soil);
    s
}

/// Writes the host model with the generated code into a new folder, opens it in NetLogo and
/// runs `setup`.
fn open_host(
    b: &Bridge,
) -> (
    tempfile::TempDir,
    logos_bridge_client::protocol::WorkspaceId,
) {
    let dir = tempfile::tempdir().unwrap();
    let settings = host_settings();
    let mut n = Nlogox::parse(HOST).unwrap();
    apply_to_nlogox(&mut n, &settings, true).unwrap();
    write_files(dir.path(), &settings).unwrap();
    let path = dir.path().join("Erosion-Test.nlogox");
    std::fs::write(&path, n.text()).unwrap();
    let opened = b.open(&path).unwrap();
    assert!(
        opened.compiled && opened.errors.is_empty(),
        "NetLogo 7.0.4 did not compile the generated code: {:?}",
        opened.errors
    );
    b.command(opened.workspace, "setup").unwrap();
    (dir, opened.workspace)
}

fn value(b: &Bridge, ws: logos_bridge_client::protocol::WorkspaceId, setup: &str, r: &str) -> f64 {
    if !setup.trim().is_empty() {
        b.command(ws, setup).unwrap();
    }
    let res = b.observe(ws, &[r]).unwrap();
    match &res.values[0] {
        Ok(NlValue::Number(x)) => *x,
        other => panic!("{r} after {setup:?}: {other:?}"),
    }
}

fn rate(
    b: &Bridge,
    ws: logos_bridge_client::protocol::WorkspaceId,
    setup: &str,
    model: &str,
) -> f64 {
    value(
        b,
        ws,
        setup,
        &format!("[ wind-erosion-rate-{model} ] of patch 0 0"),
    )
}

fn close(a: f64, b: f64, rel: f64) -> bool {
    (a - b).abs() <= rel * a.abs().max(b.abs()).max(1e-300)
}

// The published formulas, written again here from the papers, to check the NetLogo code.
const RHO_A: f64 = 1.225;
const RHO_P: f64 = 2650.0;
const G: f64 = 9.81;

fn ustar(u10: f64, z0: f64) -> f64 {
    0.4 * u10 / (10.0 / z0).ln()
}

/// Shao and Lu (2000), Fecan and others (1999), Raupach and others (1993) with their defaults.
fn threshold(d_um: f64, w: f64, clay: f64, lambda: f64) -> f64 {
    let d = d_um * 1e-6;
    let dry = (0.0123 * (RHO_P / RHO_A * G * d + 3e-4 / (RHO_A * d))).sqrt();
    let w0 = 0.0014 * clay * clay + 0.17 * clay;
    let fw = if w > w0 {
        (1.0 + 1.21 * (w - w0).powf(0.68)).sqrt()
    } else {
        1.0
    };
    let fr = ((1.0 - 0.5 * lambda) * (1.0 + 0.5 * 90.0 * lambda)).sqrt();
    dry * fw * fr
}

fn fall_velocity(d_um: f64) -> f64 {
    let d = d_um * 1e-6;
    let r = RHO_P / RHO_A - 1.0;
    r * G * d * d / (18.0 * 1.46e-5 + (0.75 * r * G * d.powi(3)).sqrt())
}

/// Field loss (kg/m^2) over `days` from a flux q (kg/m/s) on a field of `length` m.
fn field_loss(q: f64, days: f64, length: f64, cover: f64) -> f64 {
    q * days * 86400.0 / length * (1.0 - cover)
}

#[test]
#[ignore = "needs NetLogo 7.0.4 and the bridge jar"]
fn netlogo_flux_laws_give_their_closed_forms_at_steady_wind() {
    let b = bridge();
    let (_dir, ws) = open_host(&b);
    let steady = "set wind-bins 1 set t-wind 12 set t-moist 0 set t-cover 0";
    let us = ustar(12.0, 0.001);
    let ut = threshold(250.0, 0.0, 10.0, 0.0);
    assert!(us > ut, "u* {us} below u*t {ut}");
    let k = RHO_A / G;
    let expect = [
        ("bagnold-1941", 1.8 * k * us.powi(3)),
        (
            "owen-1964",
            (0.25 + fall_velocity(250.0) / (3.0 * us)) * k * us.powi(3) * (1.0 - (ut / us).powi(2)),
        ),
        ("kawamura-1951", 2.78 * k * (us - ut) * (us + ut).powi(2)),
        ("white-1979", 2.61 * k * (us - ut) * (us + ut).powi(2)),
    ];
    for (m, q) in expect {
        let got = rate(&b, ws, steady, m);
        let want = field_loss(q, 1.0, 400.0, 0.0);
        assert!(close(got, want, 1e-9), "{m}: NetLogo {got}, formula {want}");
        eprintln!("{m}: {got:.6} kg/m^2 in a day of steady 12 m/s wind");
    }
    // White's constant against Kawamura's.
    let w = rate(&b, ws, steady, "white-1979");
    let kw = rate(&b, ws, steady, "kawamura-1951");
    assert!(close(w / kw, 2.61 / 2.78, 1e-9));
    b.shutdown().unwrap();
}

#[test]
#[ignore = "needs NetLogo 7.0.4 and the bridge jar"]
fn netlogo_loss_rises_with_the_cube_of_wind_speed() {
    let b = bridge();
    let (_dir, ws) = open_host(&b);
    // Bagnold above the threshold, and Chepil's factor, go exactly with u^3.
    for m in ["bagnold-1941", "chepil-1962"] {
        let a = rate(&b, ws, "set wind-bins 1 set t-wind 10", m);
        let c = rate(&b, ws, "set wind-bins 1 set t-wind 20", m);
        assert!(
            close(c / a, 8.0, 1e-9),
            "{m}: doubling the wind gave x{}",
            c / a
        );
    }
    // Kawamura's form goes with u*^3 far above the threshold: doubling the wind multiplies the
    // flux by far more than 8 near the threshold, where (u* - u*t) grows fastest, and by about
    // 8 (1 - u*t / (2 u*)) far above it. (Owen's
    // c = 0.25 + w/(3 u*) falls as u* rises, so his flux grows more slowly than u*^3; the
    // closed-form test checks it.)
    for m in ["kawamura-1951", "white-1979"] {
        let x = |lo: f64| {
            let set = |u: f64| format!("set wind-bins 1 set t-wind {u}");
            rate(&b, ws, &set(2.0 * lo), m) / rate(&b, ws, &set(lo), m)
        };
        let (near, far) = (x(10.0), x(80.0));
        assert!(
            near > 8.0 && (far - 8.0).abs() < 0.3,
            "{m}: x{near}, x{far}"
        );
    }
    // Below the threshold no flux law moves soil.
    for m in ["bagnold-1941", "owen-1964", "kawamura-1951", "white-1979"] {
        let r = rate(&b, ws, "set wind-bins 1 set t-wind 2", m);
        assert_eq!(r, 0.0, "{m}");
    }
    b.shutdown().unwrap();
}

#[test]
#[ignore = "needs NetLogo 7.0.4 and the bridge jar"]
fn netlogo_wind_bins_match_the_weibull_mean_cube() {
    let b = bridge();
    let (_dir, ws) = open_host(&b);
    for (k, cube) in [
        (2.0, 6.0 / std::f64::consts::PI),
        (1.5, 2.718_531_050_444),
        (3.0, 1.404_350_509_688),
    ] {
        let set = format!("set wind-bins 20 set wind-weibull-k {k}");
        let m3 = value(&b, ws, &set, "mean map [ x -> x ^ 3 ] erosion-wind-bins 1");
        assert!(
            close(m3, cube, 1e-6),
            "k {k}: mean cube {m3}, Weibull {cube}"
        );
        let m1 = value(&b, ws, &set, "mean erosion-wind-bins 1");
        assert!(m1 > 1.0 && m1 < 1.03, "k {k}: mean {m1}");
    }
    // Zero-threshold Bagnold would be linear in u^3; with gusts above a threshold the mean
    // loss is higher than at steady wind of the same mean.
    let gusty = rate(
        &b,
        ws,
        "set wind-bins 20 set wind-weibull-k 2 set t-wind 6",
        "owen-1964",
    );
    let steady = rate(&b, ws, "set wind-bins 1 set t-wind 6", "owen-1964");
    assert!(gusty > steady, "gusty {gusty}, steady {steady}");
    b.shutdown().unwrap();
}

#[test]
#[ignore = "needs NetLogo 7.0.4 and the bridge jar"]
fn netlogo_moisture_cover_and_roughness_reduce_the_loss() {
    let b = bridge();
    let (_dir, ws) = open_host(&b);
    let base = "set wind-bins 1 set t-wind 12 set t-moist 0 set t-cover 0 set t-lambda 0";
    let dry = rate(&b, ws, base, "owen-1964");
    let half = rate(&b, ws, &format!("{base} set t-cover 0.5"), "owen-1964");
    assert!(close(half, dry / 2.0, 1e-9));
    // Moisture below what clay holds (w' = 1.84% at 10% clay) doesn't matter; above, it raises
    // the threshold by Fecan's factor.
    let damp = rate(&b, ws, &format!("{base} set t-moist 1.5"), "owen-1964");
    assert!(close(damp, dry, 1e-12));
    let wet = rate(&b, ws, &format!("{base} set t-moist 4"), "owen-1964");
    let us = ustar(12.0, 0.001);
    let ut = threshold(250.0, 4.0, 10.0, 0.0);
    assert!(ut < us);
    let q = (0.25 + fall_velocity(250.0) / (3.0 * us)) * RHO_A / G
        * us.powi(3)
        * (1.0 - (ut / us).powi(2));
    assert!(close(wet, field_loss(q, 1.0, 400.0, 0.0), 1e-9), "{wet}");
    assert!(wet < dry);
    let rough = rate(&b, ws, &format!("{base} set t-lambda 0.02"), "owen-1964");
    assert!(rough < dry);
    // Wet enough, the threshold passes u* and nothing moves.
    let soaked = rate(&b, ws, &format!("{base} set t-moist 8"), "owen-1964");
    assert_eq!(soaked, 0.0);
    // Chepil's factor falls with the square of the annual P-E.
    let a = rate(&b, ws, "set t-wind 6 set t-pe 29", "chepil-1962");
    let c = rate(&b, ws, "set t-wind 6 set t-pe 58", "chepil-1962");
    assert!(close(c / a, 0.25, 1e-9), "x{}", c / a);
    b.shutdown().unwrap();
}

#[test]
#[ignore = "needs NetLogo 7.0.4 and the bridge jar"]
fn netlogo_chepil_matches_its_formula() {
    let b = bridge();
    let (_dir, ws) = open_host(&b);
    // Garden City, Kansas: V = 13.5 mph and P-E = 29 give C of about 100% (Chepil and others
    // 1962; 34.483 = 100 / 2.9, and 13.5^3 / 29^2 = 2.93).
    let garden_city = value(
        &b,
        ws,
        "",
        &format!("erosion-climatic-factor {} 29", 13.5 / 2.23694),
    );
    assert!((garden_city - 100.0).abs() < 1.5, "{garden_city}");
    // A 30-day month of 6 m/s wind with an annual P-E of 40, I = 86 t/ac/yr, bare.
    let got = rate(
        &b,
        ws,
        "set t-wind 6 set t-pe 40 set t-days 30 set t-ei 86 set t-cover 0",
        "chepil-1962",
    );
    let c = 34.483 * (6.0 * 2.23694f64).powi(3) / (40.0 * 40.0);
    let want = 86.0 * c / 100.0 * 30.0 / 365.25 * 0.22417;
    assert!(close(got, want, 1e-9), "NetLogo {got}, formula {want}");
    eprintln!("chepil-1962: C = {c:.1}% of Garden City, {got:.4} kg/m^2 in the month");
    // Thornthwaite's annual P-E from twelve months, as Woodruff and Siddoway (1965) give it.
    let rain = [
        10.0, 15.0, 30.0, 50.0, 80.0, 90.0, 70.0, 60.0, 40.0, 30.0, 15.0, 5.0,
    ];
    let temp = [
        -2.0, 1.0, 6.0, 12.0, 18.0, 24.0, 27.0, 26.0, 21.0, 14.0, 6.0, 0.0,
    ];
    let list = |xs: &[f64]| {
        let v: Vec<String> = xs.iter().map(|x| x.to_string()).collect();
        format!("[ {} ]", v.join(" "))
    };
    let pe = value(
        &b,
        ws,
        "",
        &format!("erosion-thornthwaite-pe {} {}", list(&rain), list(&temp)),
    );
    let want_pe: f64 = rain
        .iter()
        .zip(temp)
        .map(|(p, t)| {
            let p_in = (p / 25.4f64).max(0.5);
            let t_f = (t * 1.8 + 32.0f64).max(28.4);
            115.0 * (p_in / (t_f - 10.0)).powf(10.0 / 9.0)
        })
        .sum();
    assert!(close(pe, want_pe, 1e-9), "NetLogo {pe}, formula {want_pe}");
    // Woodruff and Siddoway's Table 1: 25% of fractions over 0.84 mm is I = 86 (their example).
    for (pct, want) in [
        (25.0, 86.0),
        (24.5, 87.0),
        (50.0, 38.0),
        (5.0, 180.0),
        (90.0, 2.0),
    ] {
        let i = value(&b, ws, "", &format!("erosion-weq-erodibility {pct}"));
        assert!(close(i, want, 1e-9), "{pct}%: {i}");
    }
    // Skidmore's (1983) Table 1 for the ridge roughness factor K' (height, spacing in inches).
    for (h, s, want) in [
        (0.0, 16.0, 1.0),
        (1.0, 1.0, 0.5),
        (4.0, 16.0, 0.5),
        (3.0, 40.0, 0.7),
        (2.0, 48.0, 0.9),
        (9.0, 34.0, 0.7),
        (1.0, 33.0, 1.0),
        (20.0, 8.0, 0.8),
    ] {
        let k = value(&b, ws, "", &format!("erosion-weq-ridge-factor {h} {s}"));
        assert!(close(k, want, 1e-12), "{h} in high, {s} in apart: {k}");
    }
    // K' scales the WEQ's E3.
    let smooth = rate(&b, ws, "set t-wind 6 set t-pe 40 set t-k 1", "chepil-1962");
    let ridged = rate(&b, ws, "set t-k 0.5", "chepil-1962");
    assert!(close(ridged, smooth / 2.0, 1e-12), "{ridged} {smooth}");
    // Skidmore's (1983) equation 3 for V, against Woodruff and Siddoway's (1965) worked
    // examples read from their chart: 800 lb/acre of flat stubble is V = 2,500, and 1,200 lb/acre
    // is V = 4,500.
    let v = |fsg: f64| value(&b, ws, "", &format!("erosion-weq-vegetative-cover {fsg}"));
    let poly = |f: f64| 1000.0 * (-0.0967 + 1.9119 * f + 1.8240 * f * f - 0.2865 * f.powi(3));
    assert!(close(v(800.0), poly(0.8), 1e-12));
    assert!((v(800.0) / 2500.0 - 1.0).abs() < 0.05, "{}", v(800.0));
    assert!((v(1200.0) / 4500.0 - 1.0).abs() < 0.05, "{}", v(1200.0));
    assert_eq!(v(0.0), 0.0);
    assert!(close(v(5000.0), poly(3.0), 1e-12));
    b.shutdown().unwrap();
}

/// RWEQ's equations as Fryrear, Chen and Lester (2001) give them, for one period of `nd` days
/// at a steady 10 m wind, to check the NetLogo code.
#[allow(clippy::too_many_arguments)]
fn rweq(
    u10: f64,
    z0: f64,
    nd: f64,
    rain: f64,
    rain_days: f64,
    temp: f64,
    solar_mj_day: f64,
    (sand, silt, clay, om, caco3): (f64, f64, f64, f64, f64),
    (rh, rs, angle, crr): (f64, f64, f64, f64),
    (flat, sa, cc): (f64, f64, f64),
    length: f64,
) -> f64 {
    let u2 = u10 * (2.0 / z0).ln() / (10.0 / z0).ln();
    let w = if u2 > 5.0 {
        u2 * (u2 - 5.0).powi(2)
    } else {
        0.0
    };
    let wf = w * nd;
    let sw = if rain <= 0.0 {
        1.0
    } else {
        let et = 0.00162 * (solar_mj_day * nd / 0.04184 / 58.5) * (temp + 17.8);
        ((et - rain * rain_days / nd) / et).clamp(0.0, 1.0)
    };
    let weather = wf * RHO_A / G * sw;
    let ef = ((29.09 + 0.31 * sand + 0.17 * silt + 0.33 * sand / clay - 2.59 * om - 0.95 * caco3)
        / 100.0)
        .clamp(0.0, 1.0);
    let scf = 1.0 / (1.0 + 0.0066 * clay * clay + 0.021 * om * om);
    let kr = 4.0 * rh * rh / rs;
    let rc = 1.0 - 0.00032 * angle - 0.000349 * angle.powi(2) + 0.00000258 * angle.powi(3);
    let krm = rc * kr;
    let k = (1.86 * krm - 2.41 * krm.powf(0.934) - 0.124 * crr).exp();
    let cog = (-0.0438 * flat).exp()
        * (-0.0344 * sa.powf(0.6413)).exp()
        * (-5.614 * cc.powf(0.7366)).exp();
    let x = weather * ef * scf * k * cog;
    let qmax = 109.8 * x;
    let s = 150.71 * x.powf(-0.3711);
    qmax * (1.0 - (-(length / s).powi(2)).exp()) / length
}

#[test]
#[ignore = "needs NetLogo 7.0.4 and the bridge jar"]
fn netlogo_rweq_matches_its_equations() {
    let b = bridge();
    let (_dir, ws) = open_host(&b);
    let base = "set wind-bins 1 set t-wind 10 set t-z0 0.001 set t-days 15 set t-precip 12 \
                set t-raind 3 set t-temp 18 set t-solar 22 set t-snow 0 set t-sand 40 set t-silt 40 \
                set t-clay 20 set t-om 1.2 set t-caco3 1 set t-rh 5 set t-rs 50 set t-angle 30 \
                set t-crr 1 set t-flat 10 set t-sa 50 set t-cover 0.1 set t-length 400";
    let soil = (40.0, 40.0, 20.0, 1.2, 1.0);
    let rough = (5.0, 50.0, 30.0, 1.0);
    let crop = (10.0, 50.0, 0.1);
    let got = rate(&b, ws, base, "rweq-1998");
    let want = rweq(
        10.0, 0.001, 15.0, 12.0, 3.0, 18.0, 22.0, soil, rough, crop, 400.0,
    );
    assert!(want > 0.0);
    assert!(close(got, want, 1e-9), "NetLogo {got}, equations {want}");
    eprintln!("rweq-1998: {got:.4} kg/m^2 in 15 days of steady 10 m/s wind");
    // A 30-day step is two 15-day periods with the weather spread evenly.
    let month = rate(
        &b,
        ws,
        &format!("{base} set t-days 30 set t-precip 24 set t-raind 6"),
        "rweq-1998",
    );
    assert!(close(month, 2.0 * got, 1e-9), "{month} {got}");
    // No erosion below the threshold, under snow, or with more rain than can evaporate.
    for (extra, why) in [
        ("set t-wind 5", "below the threshold"),
        ("set t-snow 1", "under snow"),
        ("set t-precip 200 set t-raind 15", "wet soil"),
    ] {
        let r = rate(&b, ws, &format!("{base} {extra}"), "rweq-1998");
        assert_eq!(r, 0.0, "{why}");
    }
    // Far beyond the critical field length the mean loss is Qmax / L: twice the field, half the
    // loss.
    let long = rate(&b, ws, &format!("{base} set t-length 20000"), "rweq-1998");
    let longer = rate(&b, ws, &format!("{base} set t-length 40000"), "rweq-1998");
    assert!(close(longer / long, 0.5, 1e-6), "x{}", longer / long);
    // Qmax is proportional to the weather factor, which goes with U2 (U2 - Ut)^2.
    let w = |u10: f64| {
        let u2 = u10 * (2.0f64 / 0.001).ln() / (10.0f64 / 0.001).ln();
        u2 * (u2 - 5.0).powi(2)
    };
    let fast = rate(
        &b,
        ws,
        &format!("{base} set t-length 20000 set t-wind 16"),
        "rweq-1998",
    );
    assert!(
        close(fast / long, w(16.0) / w(10.0), 1e-6),
        "x{}",
        fast / long
    );
    // Cover, flat residue and ridges reduce it.
    for extra in [
        "set t-cover 0.5",
        "set t-flat 40",
        "set t-rh 10 set t-rs 40 set t-angle 0",
    ] {
        let r = rate(&b, ws, &format!("{base} {extra}"), "rweq-1998");
        assert!(r < got, "{extra}: {r} vs {got}");
    }
    b.shutdown().unwrap();
}

#[test]
#[ignore = "needs NetLogo 7.0.4 and the bridge jar"]
fn netlogo_janssen_regrowth_peaks_where_the_paper_says() {
    let b = bridge();
    let (_dir, ws) = open_host(&b);
    let r = |setup: &str, m: &str| {
        value(
            &b,
            ws,
            setup,
            &format!("[ soil-quality-rate-janssen-2010-{m} ] of patch 0 0"),
        )
    };
    // Figure 3: each case's largest yearly regrowth is about 1.25 at C = 100, at half, two
    // thirds and three quarters of the capacity.
    for (m, at) in [
        ("reversible", 50.0),
        ("hysteresis", 200.0 / 3.0),
        ("irreversible", 75.0),
    ] {
        let peak = r(&format!("set t-cap 100 set t-use 0 set t-r {at}"), m);
        assert!((peak - 1.25).abs() < 0.005, "{m}: {peak} at {at}");
        let lower = r(&format!("set t-r {}", at - 5.0), m);
        let higher = r(&format!("set t-r {}", at + 5.0), m);
        assert!(lower < peak && higher < peak, "{m}");
    }
    // Depleted soil regrows more slowly the larger gamma.
    let low = [
        r("set t-r 20", "reversible"),
        r("set t-r 20", "hysteresis"),
        r("set t-r 20", "irreversible"),
    ];
    assert!(low[0] > low[1] && low[1] > low[2], "{low:?}");
    // Use takes eta = 0.5 a year per household, in percent of the capacity.
    let used = r("set t-r 100 set t-use 4", "hysteresis");
    assert!(close(used, -2.0, 1e-9), "{used}");
    let scaled = r("set t-cap 1 set t-r 1 set t-use 4", "hysteresis");
    assert!(close(scaled, -0.02, 1e-9), "{scaled}");
    b.shutdown().unwrap();
}

#[test]
#[ignore = "needs NetLogo 7.0.4 and the bridge jar"]
fn netlogo_a_run_takes_topsoil_as_mapped() {
    let b = bridge();
    let (_dir, ws) = open_host(&b);
    b.command(
        ws,
        "set wind-erosion-model \"white-1979\" set t-wind 7 set t-days 1 repeat 6 [ go ]",
    )
    .unwrap();
    let res = b
        .observe(
            ws,
            &[
                "wind-erosion-cumulative-loss",
                "mean [ topsoil ] of patches",
                "wind-erosion-mean-loss",
            ],
        )
        .unwrap();
    let n = |i: usize| match &res.values[i] {
        Ok(NlValue::Number(x)) => *x,
        other => panic!("{other:?}"),
    };
    let (cum, topsoil, last) = (n(0), n(1), n(2));
    assert!(cum > 0.0 && last > 0.0);
    assert!(close(1.0 - topsoil, cum / 390.0, 1e-9), "{topsoil} {cum}");
    eprintln!("six days of 7 m/s mean wind (White): {cum:.2} kg/m^2, topsoil {topsoil:.4}");
    b.shutdown().unwrap();
}

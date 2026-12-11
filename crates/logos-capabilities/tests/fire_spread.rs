//! The fire-spread library (`fire_spread.*`): the capabilities on a copy of AA4 and, in NetLogo
//! 7.0.4, that the generated code compiles, reproduces the 18 arrival-time grids of the
//! specification's fixtures bit for bit, gives the surface rates of GLC-X-10's published test
//! cases, and gives the same numbers every time.
//!
//! The fixtures are in `tests/fire_spread_fixtures/` (made by `fire_spread_ref.py` there, a plain
//! Python version of the method); `SHA256SUMS` lists their hashes. The NetLogo tests are ignored
//! by default because they need NetLogo 7.0.4 and the bridge jar (`LOGOS_BRIDGE_JAR`):
//!
//! ```text
//! cargo test -p logos-capabilities --test fire_spread -- --ignored --test-threads=1
//! ```

use std::path::{Path, PathBuf};

use logos_capabilities::fire_spread::*;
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
fn the_catalog_cites_its_sources_and_names_only_what_the_file_has() {
    let c = catalog();
    let refs = c.references.join("\n");
    for needle in [
        "ST-X-3",
        "GLC-X-10",
        "Wotton",
        "Van Wagner",
        "Finney",
        "Canadian Journal of Forest Research",
        "Richards",
        "Horn",
    ] {
        assert!(refs.contains(needle), "no {needle} in the references");
    }
    let nls = generate_nls();
    for e in c.inputs.iter().chain(&c.commands).chain(&c.outputs) {
        let defined = nls.contains(&format!("to {} ", e.name))
            || nls.contains(&format!("to {}\n", e.name))
            || nls.contains(&format!("to-report {} ", e.name))
            || nls.contains(&format!("to-report {}\n", e.name))
            || (e.kind == "patch variable" && nls.contains(&format!("  {} ", e.name)));
        assert!(defined, "{} is not in fire-spread.nls", e.name);
    }
    // Every fuel the catalog lists is in the file's table.
    for f in &c.fuels {
        assert!(nls.contains(&format!("[\"{}\"", f.code)), "{}", f.code);
    }
    // Every name the file defines starts `fire-spread-`.
    for line in nls
        .lines()
        .filter(|l| l.starts_with("to ") || l.starts_with("to-report "))
    {
        let name = line.split_whitespace().nth(1).unwrap();
        assert!(name.starts_with("fire-spread-"), "{name}");
    }
}

#[test]
fn the_file_has_the_three_move_tables_and_parses_without_errors() {
    let nls = generate_nls();
    for n in [8, 16, 32] {
        assert!(nls.contains(&format!("to-report fire-spread-moves-{n}")));
    }
    assert!(!nls.contains("@moves"));
    let parsed = logos_syntax::parse(&nls);
    assert!(parsed.errors.is_empty(), "{:?}", parsed.errors);
    // The numbers are written so that NetLogo reads the doubles back exactly.
    assert!(nls.contains("(fire-spread-cell-size * 1.4142135623730951)"));
}

#[test]
fn no_power_operator_and_no_trigonometry_in_the_method() {
    let nls = generate_nls();
    let code: String = nls
        .lines()
        .filter(|l| !l.trim_start().starts_with(";;"))
        .collect::<Vec<_>>()
        .join("\n");
    assert!(!code.contains(" ^ "), "NetLogo's ^ is not used");
    for f in ["sin ", "cos ", "atan"] {
        assert!(!code.contains(f), "{f} found");
    }
    // No random-number primitive (with-local-randomness is how the library keeps the generator).
    assert!(!code.replace("with-local-randomness", "").contains("random"));
}

#[test]
fn applies_once_and_again_changes_nothing() {
    let dir = aa4();
    let (layer, s) = editing(dir.path());
    let listed = call(&layer, s, "fire_spread.list", json!({}));
    assert_eq!(listed["id"], "fire-spread");
    assert_eq!(
        call(&layer, s, "fire_spread.read", json!({}))["present"],
        false
    );
    let applied = call(&layer, s, "fire_spread.apply", json!({}));
    assert_eq!(applied["change"]["unchanged"], false);
    assert!(dir.path().join(NLS_FILE).is_file());
    let code = Nlogox::parse(std::fs::read_to_string(dir.path().join(MODEL)).unwrap())
        .unwrap()
        .code()
        .unwrap();
    assert!(code.contains("\"fire-spread.nls\""));
    let after = call(&layer, s, "fire_spread.read", json!({}));
    assert_eq!(after["present"], true);
    assert_eq!(after["included"], true);
    let again = call(&layer, s, "fire_spread.apply", json!({}));
    assert_eq!(again["change"]["unchanged"], true);
}

// ============================================================================
// NetLogo 7.0.4
// ============================================================================

use logos_bridge_client::protocol::NlValue;
use logos_bridge_client::{Bridge, BridgeConfig, find_netlogo_home};

const NETLOGO_VERSION: &str = "7.0.4";

/// A host model: its world does not wrap, and its procedures set a fixture's terrain, fuel and
/// weather (the specification's section 9.1) or one of GLC-X-10's cases, then call the library.
const HOST: &str = r#"<?xml version="1.0" encoding="utf-8"?>
<model version="NetLogo 7.0.4" snapToGrid="true">
  <code><![CDATA[globals [ out ]

to setup
  clear-all
  reset-ticks
end

to run-case [ case n ]
  clear-all
  resize-world 0 20 0 20
  ask patches [
    set fire-spread-elevation ifelse-value member? case ["S2" "S3"] [ 30 * pycor ] [ 0 ]
    set fire-spread-fuel "C-7"
  ]
  if case = "S4" [ ask patches with [ pxcor = 13 and pycor <= 18 ] [ set fire-spread-fuel "non-fuel" ] ]
  let east member? case ["S1" "S3" "S4" "S5"]
  ifelse case = "S5"
    [ fire-spread-set-weather [[0 90 80 15 0] [60 90 80 0 15]] ]
    [ fire-spread-set-weather (list (list 0 90 80 ifelse-value east [ 15 ] [ 0 ] 0)) ]
  fire-spread-setup n 100
  fire-spread-ignite patch 10 10 0
  fire-spread-solve
  set out map [ p -> [fire-spread-arrival] of p ] sort-on [fire-spread-index] patches
end

;; the same case in two runs of one session: stepping in pieces (run-until) gives the same grid
to run-case-in-pieces [ case n ]
  clear-all
  resize-world 0 20 0 20
  ask patches [
    set fire-spread-elevation ifelse-value member? case ["S2" "S3"] [ 30 * pycor ] [ 0 ]
    set fire-spread-fuel "C-7"
  ]
  fire-spread-set-weather (list (list 0 90 80 15 0))
  fire-spread-setup n 100
  fire-spread-ignite patch 10 10 0
  foreach (range 60 100000 60) [ h -> fire-spread-run-until h ]
  fire-spread-solve
  set out map [ p -> [fire-spread-arrival] of p ] sort-on [fire-spread-index] patches
end

;; the library's own commands again, on the terrain and weather the last run-case set
to again [ n ]
  fire-spread-setup n 100
  fire-spread-ignite patch 10 10 0
  fire-spread-solve
end

to grab
  set out map [ p -> [fire-spread-arrival] of p ] sort-on [fire-spread-index] patches
end

to-report glc-case [ code ffmc bui u v gx gy pc c ]
  clear-all
  resize-world 0 0 0 0
  ask patches [ set fire-spread-fuel code set fire-spread-conifer pc ]
  if c >= 0 [ fire-spread-set-curing c ]
  fire-spread-set-weather (list (list 0 ffmc bui u v))
  fire-spread-setup 8 100
  let res 0
  ask patch 0 0 [
    set fire-spread-zx gx set fire-spread-zy gy
    fire-spread-rates-in 0
    set res (list fire-spread-wind-speed (fire-spread-be-of fire-spread-q fire-spread-bui0 bui) fire-spread-head-rate)
  ]
  report res
end

to-report rng-probe
  report (list random-float 1 random-float 1 random 1000000)
end

to go
  tick
end]]></code>
  <widgets>
    <view x="0" wrappingAllowedX="false" y="0" frameRate="30.0" minPycor="0" height="54" showTickCounter="true" patchSize="10.0" fontSize="10" wrappingAllowedY="false" width="54" tickCounterLabel="ticks" maxPycor="20" updateMode="1" maxPxcor="20" minPxcor="0"></view>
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
    let path = dir.path().join("Fire-Test.nlogox");
    std::fs::write(&path, n.text()).unwrap();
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

fn numbers(b: &Bridge, ws: Ws, r: &str) -> Vec<f64> {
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

fn fixture(name: &str) -> Vec<f64> {
    let text = std::fs::read_to_string(
        repo()
            .join("crates/logos-capabilities/tests/fire_spread_fixtures")
            .join(name),
    )
    .unwrap();
    let mut out = Vec::new();
    for line in text.lines() {
        for v in line.split(',') {
            out.push(if v.is_empty() {
                -1.0
            } else {
                v.parse().unwrap()
            });
        }
    }
    out
}

const CASES: [(&str, &str); 6] = [
    ("S0", "S0-flat-calm"),
    ("S1", "S1-flat-wind"),
    ("S2", "S2-slope-calm"),
    ("S3", "S3-slope-wind"),
    ("S4", "S4-flat-wind-break"),
    ("S5", "S5-flat-wind-turns"),
];

#[test]
#[ignore = "needs NetLogo 7.0.4 and the bridge jar"]
fn netlogo_reproduces_the_eighteen_fixture_grids_bit_for_bit() {
    let b = bridge();
    let (_dir, ws) = open_host(&b);
    let mut checked = 0;
    for (short, long) in CASES {
        for n in [8, 16, 32] {
            b.command(ws, &format!("run-case \"{short}\" {n}")).unwrap();
            let got = numbers(&b, ws, "out");
            let want = fixture(&format!("{long}-n{n}.csv"));
            assert_eq!(got.len(), 441);
            let diff = got.iter().zip(&want).filter(|(a, w)| a != w).count();
            assert_eq!(diff, 0, "{long} with {n} moves: {diff} of 441 cells differ");
            checked += 1;
        }
    }
    assert_eq!(checked, 18);
    b.shutdown().unwrap();
}

#[test]
#[ignore = "needs NetLogo 7.0.4 and the bridge jar"]
fn netlogo_stepping_in_pieces_gives_the_same_grid_as_one_solve() {
    let b = bridge();
    let (_dir, ws) = open_host(&b);
    b.command(ws, "run-case \"S1\" 16").unwrap();
    let whole = numbers(&b, ws, "out");
    b.command(ws, "run-case-in-pieces \"S1\" 16").unwrap();
    assert_eq!(whole, numbers(&b, ws, "out"));
    b.shutdown().unwrap();
}

#[test]
#[ignore = "needs NetLogo 7.0.4 and the bridge jar"]
fn netlogo_draws_no_random_numbers_and_gives_the_same_numbers_again() {
    let b = bridge();
    let (_dir, ws) = open_host(&b);
    b.command(ws, "run-case \"S3\" 16").unwrap();
    let first = numbers(&b, ws, "out");
    // The library's setup, ignition and solve leave the generator where it was (the host's own
    // `ask patches` would not, so the probe compares the library alone).
    b.command(ws, "random-seed 31").unwrap();
    let before = numbers(&b, ws, "rng-probe");
    b.command(ws, "random-seed 31 again 16").unwrap();
    let after = numbers(&b, ws, "rng-probe");
    assert_eq!(before, after, "the library moved the generator");
    b.command(ws, "grab").unwrap();
    assert_eq!(first, numbers(&b, ws, "out"));
    b.shutdown().unwrap();
}

#[test]
#[ignore = "needs NetLogo 7.0.4 and the bridge jar"]
fn netlogo_refuses_what_it_cannot_do() {
    let b = bridge();
    let (_dir, ws) = open_host(&b);
    let setup = "clear-all resize-world 0 2 0 2 ask patches [ set fire-spread-fuel \"C-7\" ] \
                 fire-spread-set-weather [[0 90 80 0 0]]";
    for (extra, needle) in [
        (
            "ask patch 1 1 [ set fire-spread-fuel \"C-6\" ] fire-spread-setup 16 100",
            "unknown fuel type",
        ),
        ("fire-spread-setup 10 100", "n-moves must be"),
        (
            "fire-spread-setup 16 100 ask patch 0 0 [ set fire-spread-burns? false ] fire-spread-ignite patch 0 0 0",
            "cannot burn",
        ),
        (
            "ask patch 1 1 [ set fire-spread-fuel \"O-1a\" ] fire-spread-setup 16 100",
            "fire-spread-set-curing",
        ),
    ] {
        let err = b
            .command(ws, &format!("{setup} {extra}"))
            .unwrap_err()
            .to_string();
        assert!(err.contains(needle), "{extra}: {err}");
    }
    b.shutdown().unwrap();
}

// GLC-X-10 Table 4 (inputs, p. 25) and Table 5 (WSV, BE, RSS, p. 26), by hand from the report.
// (case, fuel, FFMC, BUI, WS, WDIR from, GS, SAZ, PC, C, [WSV, BE, RSS as printed])
type Glc = (
    u8,
    &'static str,
    f64,
    f64,
    f64,
    Option<f64>,
    f64,
    Option<f64>,
    Option<f64>,
    Option<f64>,
    [&'static str; 3],
);

/// A number as NetLogo reads it back exactly: Rust's shortest form, with an exponent as `1.0E-15`.
fn nl(x: f64) -> String {
    let s = format!("{x:?}");
    match s.split_once('e') {
        Some((m, e)) => format!("{}{}E{e}", m, if m.contains('.') { "" } else { ".0" }),
        None => s,
    }
}

const GLC: [Glc; 15] = [
    (
        1,
        "C-1",
        90.0,
        130.0,
        20.0,
        Some(0.0),
        15.0,
        Some(90.0),
        None,
        None,
        ["20.086", "1.033", "5.569"],
    ),
    (
        2,
        "C-2",
        97.0,
        119.0,
        20.4,
        Some(0.0),
        75.0,
        Some(135.0),
        None,
        None,
        ["127.689", "1.137", "121.104"],
    ),
    (
        3,
        "C-3",
        95.0,
        30.0,
        50.0,
        Some(0.0),
        0.0,
        Some(0.0),
        None,
        None,
        ["50", "0.781", "80.517"],
    ),
    (
        4,
        "C-4",
        85.0,
        82.0,
        0.0,
        None,
        75.0,
        Some(135.0),
        None,
        None,
        ["32.997", "1.034", "16.657"],
    ),
    (
        5,
        "C-5",
        88.0,
        56.0,
        3.4,
        Some(0.0),
        23.0,
        Some(0.0),
        None,
        None,
        ["0.004", "1", "0.049"],
    ),
    (
        7,
        "C-7",
        88.8,
        15.0,
        22.1,
        Some(270.0),
        15.0,
        Some(180.0),
        None,
        None,
        ["22.429", "0.628", "2.358"],
    ),
    (
        8,
        "D-1",
        98.0,
        100.0,
        50.0,
        Some(270.0),
        35.0,
        Some(180.0),
        None,
        None,
        ["52.425", "1.118", "31.212"],
    ),
    (
        9,
        "M-1",
        90.0,
        40.0,
        15.5,
        Some(180.0),
        25.0,
        Some(0.0),
        Some(55.0),
        None,
        ["24.753", "0.946", "13.307"],
    ),
    (
        10,
        "M-2",
        97.0,
        150.0,
        41.0,
        Some(180.0),
        50.0,
        Some(20.0),
        Some(10.0),
        None,
        ["65.616", "1.16", "18.057"],
    ),
    (
        13,
        "O-1a",
        95.0,
        20.0,
        35.0,
        Some(180.0),
        50.0,
        Some(90.0),
        None,
        Some(90.0),
        ["46.175", "1", "134.693"],
    ),
    (
        14,
        "O-1b",
        85.0,
        40.0,
        0.5,
        Some(180.0),
        0.0,
        None,
        None,
        Some(55.0),
        ["0.5", "1", "0.402"],
    ),
    (
        15,
        "O-1b",
        95.0,
        40.0,
        35.0,
        Some(180.0),
        10.0,
        Some(90.0),
        None,
        Some(45.0),
        ["35.135", "1", "13.299"],
    ),
    (
        16,
        "S-1",
        95.0,
        130.0,
        15.0,
        Some(180.0),
        20.0,
        Some(45.0),
        None,
        None,
        ["22.511", "1.307", "45.111"],
    ),
    (
        17,
        "S-2",
        87.0,
        63.0,
        0.0,
        Some(0.0),
        0.0,
        Some(0.0),
        None,
        None,
        ["0", "1", "1.012"],
    ),
    (
        18,
        "S-3",
        89.0,
        20.0,
        0.0,
        Some(0.0),
        30.0,
        Some(90.0),
        None,
        None,
        ["6.224", "0.775", "1.399"],
    ),
];

#[test]
#[ignore = "needs NetLogo 7.0.4 and the bridge jar"]
fn netlogo_gives_the_surface_rates_of_glc_x_10s_fifteen_test_cases() {
    let b = bridge();
    let (_dir, ws) = open_host(&b);
    let mut bad = Vec::new();
    for (case, fuel, ffmc, bui, wsp, wdir, gs, saz, pc, cc, printed) in GLC {
        let (mut u, mut v) = (0.0_f64, 0.0_f64);
        if let (true, Some(d)) = (wsp != 0.0, wdir) {
            let waz = ((d + 180.0) % 360.0).to_radians();
            u = wsp * waz.sin();
            v = wsp * waz.cos();
        }
        let (mut zx, mut zy) = (0.0_f64, 0.0_f64);
        if let (true, Some(a)) = (gs != 0.0, saz) {
            let g = gs / 100.0;
            zx = g * a.to_radians().sin();
            zy = g * a.to_radians().cos();
        }
        let expr = format!(
            "glc-case \"{fuel}\" {ffmc} {bui} {} {} {} {} {} {}",
            nl(u),
            nl(v),
            nl(zx),
            nl(zy),
            pc.unwrap_or(-1.0),
            cc.unwrap_or(-1.0)
        );
        let got = numbers(&b, ws, &expr);
        for (i, (label, p)) in ["WSV", "BE", "RSS"].iter().zip(printed).enumerate() {
            let want: f64 = p.parse().unwrap();
            let decimals = p.split('.').nth(1).map_or(1, str::len);
            let tol = if *label == "WSV" && want < 1.0 {
                0.0005
            } else {
                0.5 * 10f64.powi(-(decimals.max(2) as i32))
            };
            if (got[i] - want).abs() > tol + 1e-12 {
                bad.push(format!(
                    "case {case} {fuel} {label}: {} vs printed {p}",
                    got[i]
                ));
            }
        }
    }
    assert!(bad.is_empty(), "{bad:#?}");
    b.shutdown().unwrap();
}

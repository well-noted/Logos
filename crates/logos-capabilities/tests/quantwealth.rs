//! The QuantWealth library (`quantwealth.*`): the capabilities on a copy of AA4 and, in NetLogo
//! 7.0.4, that the generated code compiles, gives the shared definition's fixture numbers bit for
//! bit (section 5.4 of the index definition, from the reference script `qw_reference.py`), that
//! NetLogo's `ln` is fdlibm's log on 2645 probe values, and that random tables give exactly the
//! numbers of an independent Rust version of the definition.
//!
//! The fixtures are in `tests/quantwealth_fixtures/` (see `SHA256SUMS`; `make_fixtures.py` makes
//! `fixture-expected.csv` and `ln-probe.csv` from `qw_reference.py`, and checks the reference's
//! output against the block copied from the definition).
//!
//! The NetLogo tests are ignored by default because they need NetLogo 7.0.4 and the bridge jar
//! (`LOGOS_BRIDGE_JAR`, or `bridge/build/libs/logos-bridge-0.0.0.jar` in the repository):
//!
//! ```text
//! cargo test -p logos-capabilities --test quantwealth -- --ignored --test-threads=1
//! ```

use std::path::{Path, PathBuf};

use logos_capabilities::quantwealth::*;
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
    assert_eq!(c.id, "quantwealth");
    assert_eq!(c.file, "quantwealth.nls");
    let refs = c.references.join("\n");
    for needle in [
        "Nørtoft",
        "2025",
        "10.31235/osf.io/wzcqy_v1",
        "10.5334/jcaa.86",
        "Journal of Computer Applications in Archaeology",
        "Rohrlach",
        "Journal of Neolithic Archaeology",
        "10.12766/jna.2026.7",
        "10.5281/zenodo.23882268",
        "Bandyopadhyay",
        "10.1016/j.econlet.2017.07.012",
        "Oka",
    ] {
        assert!(refs.contains(needle), "no {needle} in the references");
    }
    let nls = generate_nls();
    for r in &c.reporters {
        assert!(
            nls.lines().any(|l| {
                l.strip_prefix("to-report ")
                    .is_some_and(|rest| rest.split([' ', '[']).next() == Some(r.name.as_str()))
            }),
            "{} is not in quantwealth.nls",
            r.name
        );
        assert!(!r.draws_random_numbers, "{}", r.name);
    }
    // Every name the file defines starts `qw-`, so none can clash with a model's own.
    let mut defined = 0;
    for line in nls.lines().filter(|l| l.starts_with("to-report ")) {
        let name = line["to-report ".len()..].split([' ', '[']).next().unwrap();
        assert!(name.starts_with("qw-"), "{name}");
        defined += 1;
    }
    assert!(defined >= c.reporters.len());
    // The file declares no variables or breeds: applying changes only the include. Its one
    // declaration is the csv extension.
    for kw in ["globals", "-own", "breed ["] {
        assert!(
            !nls.lines().any(|l| l.trim_start().starts_with(kw)),
            "the file has {kw}"
        );
    }
    let decls: Vec<&str> = nls
        .lines()
        .filter(|l| l.starts_with("extensions"))
        .collect();
    assert_eq!(decls, ["extensions [ csv ]"]);
    // No `^`, `sum`, `mean` or random numbers in the code (comments excluded).
    for line in nls.lines().filter(|l| !l.trim_start().starts_with(';')) {
        for bad in [
            " ^ ", "(sum ", "[sum ", " sum ", "mean ", "random", "variance",
        ] {
            assert!(!line.contains(bad), "{bad:?} in {line:?}");
        }
    }
}

#[test]
fn the_file_parses_without_errors() {
    let parsed = logos_syntax::parse(&generate_nls());
    assert!(parsed.errors.is_empty(), "{:?}", parsed.errors);
}

#[test]
fn the_fixture_files_match_their_checksums() {
    use std::io::Read;
    let dir = fixtures();
    let sums = std::fs::read_to_string(dir.join("SHA256SUMS")).unwrap();
    let mut n = 0;
    for line in sums.lines().filter(|l| !l.trim().is_empty()) {
        let (hash, file) = line.split_once(" *").unwrap();
        let mut bytes = Vec::new();
        std::fs::File::open(dir.join(file))
            .unwrap()
            .read_to_end(&mut bytes)
            .unwrap();
        assert_eq!(sha256_hex(&bytes), hash, "{file}");
        n += 1;
    }
    assert_eq!(n, 9);
}

/// SHA-256, so the check needs no new dependency.
#[allow(clippy::needless_range_loop)]
fn sha256_hex(data: &[u8]) -> String {
    const K: [u32; 64] = [
        0x428a2f98, 0x71374491, 0xb5c0fbcf, 0xe9b5dba5, 0x3956c25b, 0x59f111f1, 0x923f82a4,
        0xab1c5ed5, 0xd807aa98, 0x12835b01, 0x243185be, 0x550c7dc3, 0x72be5d74, 0x80deb1fe,
        0x9bdc06a7, 0xc19bf174, 0xe49b69c1, 0xefbe4786, 0x0fc19dc6, 0x240ca1cc, 0x2de92c6f,
        0x4a7484aa, 0x5cb0a9dc, 0x76f988da, 0x983e5152, 0xa831c66d, 0xb00327c8, 0xbf597fc7,
        0xc6e00bf3, 0xd5a79147, 0x06ca6351, 0x14292967, 0x27b70a85, 0x2e1b2138, 0x4d2c6dfc,
        0x53380d13, 0x650a7354, 0x766a0abb, 0x81c2c92e, 0x92722c85, 0xa2bfe8a1, 0xa81a664b,
        0xc24b8b70, 0xc76c51a3, 0xd192e819, 0xd6990624, 0xf40e3585, 0x106aa070, 0x19a4c116,
        0x1e376c08, 0x2748774c, 0x34b0bcb5, 0x391c0cb3, 0x4ed8aa4a, 0x5b9cca4f, 0x682e6ff3,
        0x748f82ee, 0x78a5636f, 0x84c87814, 0x8cc70208, 0x90befffa, 0xa4506ceb, 0xbef9a3f7,
        0xc67178f2,
    ];
    let mut h: [u32; 8] = [
        0x6a09e667, 0xbb67ae85, 0x3c6ef372, 0xa54ff53a, 0x510e527f, 0x9b05688c, 0x1f83d9ab,
        0x5be0cd19,
    ];
    let mut msg = data.to_vec();
    msg.push(0x80);
    while msg.len() % 64 != 56 {
        msg.push(0);
    }
    msg.extend_from_slice(&((data.len() as u64) * 8).to_be_bytes());
    for chunk in msg.chunks(64) {
        let mut w = [0u32; 64];
        for i in 0..16 {
            w[i] = u32::from_be_bytes(chunk[i * 4..i * 4 + 4].try_into().unwrap());
        }
        for i in 16..64 {
            let s0 = w[i - 15].rotate_right(7) ^ w[i - 15].rotate_right(18) ^ (w[i - 15] >> 3);
            let s1 = w[i - 2].rotate_right(17) ^ w[i - 2].rotate_right(19) ^ (w[i - 2] >> 10);
            w[i] = w[i - 16]
                .wrapping_add(s0)
                .wrapping_add(w[i - 7])
                .wrapping_add(s1);
        }
        let mut v = h;
        for i in 0..64 {
            let s1 = v[4].rotate_right(6) ^ v[4].rotate_right(11) ^ v[4].rotate_right(25);
            let ch = (v[4] & v[5]) ^ (!v[4] & v[6]);
            let t1 = v[7]
                .wrapping_add(s1)
                .wrapping_add(ch)
                .wrapping_add(K[i])
                .wrapping_add(w[i]);
            let s0 = v[0].rotate_right(2) ^ v[0].rotate_right(13) ^ v[0].rotate_right(22);
            let maj = (v[0] & v[1]) ^ (v[0] & v[2]) ^ (v[1] & v[2]);
            let t2 = s0.wrapping_add(maj);
            v = [
                t1.wrapping_add(t2),
                v[0],
                v[1],
                v[2],
                v[3].wrapping_add(t1),
                v[4],
                v[5],
                v[6],
            ];
        }
        for i in 0..8 {
            h[i] = h[i].wrapping_add(v[i]);
        }
    }
    h.iter().map(|x| format!("{x:08x}")).collect()
}

#[test]
fn applies_once_and_again_changes_nothing() {
    let dir = aa4();
    let (layer, s) = editing(dir.path());
    let listed = call(&layer, s, "quantwealth.list", json!({}));
    assert_eq!(listed["id"], "quantwealth");
    let before = call(&layer, s, "quantwealth.read", json!({}));
    assert_eq!(before["present"], false);
    assert_eq!(before["included"], false);

    let applied = call(&layer, s, "quantwealth.apply", json!({}));
    assert_eq!(applied["change"]["unchanged"], false);
    assert!(dir.path().join(NLS_FILE).is_file());
    let code = Nlogox::parse(std::fs::read_to_string(dir.path().join(MODEL)).unwrap())
        .unwrap()
        .code()
        .unwrap();
    assert!(code.contains("\"quantwealth.nls\""));
    let after = call(&layer, s, "quantwealth.read", json!({}));
    assert_eq!(after["present"], true);
    assert_eq!(after["included"], true);

    let again = call(&layer, s, "quantwealth.apply", json!({}));
    assert_eq!(again["change"]["unchanged"], true);
    let nls = std::fs::read_to_string(dir.path().join(NLS_FILE)).unwrap();
    // AA4 has no global that a local of the file could clash with except what the renamer
    // handles; the file is the generated one, or the generated one with locals renamed.
    assert!(nls.contains("to-report qw-level-a ["));
}

#[test]
fn the_export_carries_the_file_as_a_feature() {
    let f = logos_capabilities::features::feature(
        logos_capabilities::features::Target::NetLogo,
        "quantwealth-library",
    )
    .expect("quantwealth-library feature");
    assert_eq!(f.files, ["quantwealth.nls"]);
    assert_eq!(f.capabilities, ["quantwealth.apply"]);
}

// ============================================================================
// Fixtures and an independent version of the definition
// ============================================================================

fn fixtures() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/quantwealth_fixtures")
}

/// The expected numbers: (kind, id, field) to the value `qw_reference.py` printed.
fn expected() -> Vec<(String, String, String, String)> {
    let text = std::fs::read_to_string(fixtures().join("fixture-expected.csv")).unwrap();
    text.lines()
        .skip(1)
        .map(|l| {
            let f: Vec<&str> = l.split(',').collect();
            assert_eq!(f.len(), 4, "{l}");
            (f[0].into(), f[1].into(), f[2].into(), f[3].into())
        })
        .collect()
}

fn want(kind: &str, id: &str, field: &str) -> f64 {
    expected()
        .into_iter()
        .find(|(k, i, f, _)| k == kind && i == id && f == field)
        .unwrap_or_else(|| panic!("no expected {kind} {id} {field}"))
        .3
        .parse()
        .unwrap()
}

/// The definition, again, for a table of graves: Level A and Level B with every sum a running total
/// in the stated order and `ln` as the engine's port of fdlibm.
#[derive(Clone)]
struct RefGrave {
    phase: String,
    na: u32,
    nn: u32,
    depth: Option<f64>,
    meat: f64,
    counts: Vec<u32>,
}

struct RefTypes {
    skill: Vec<f64>,
    travel: Vec<f64>,
}

impl RefGrave {
    fn adult(&self) -> bool {
        self.na > 0
    }
    fn tot1(&self) -> f64 {
        1.0 + self.counts.iter().filter(|&&c| c > 0).count() as f64
    }
    fn divisor(&self) -> f64 {
        f64::from(if self.na > 0 { self.na } else { self.nn })
    }
}

fn ref_weights(gs: &[RefGrave]) -> Vec<f64> {
    let nt = gs[0].counts.len();
    (0..nt)
        .map(|j| {
            let (mut acc, mut n) = (0.0, 0.0);
            for g in gs.iter().filter(|g| g.adult() && g.counts[j] > 0) {
                acc += g.tot1();
                n += 1.0;
            }
            if n == 0.0 {
                for g in gs.iter().filter(|g| !g.adult() && g.counts[j] > 0) {
                    acc += g.tot1();
                    n += 1.0;
                }
            }
            if n > 0.0 { acc / n } else { 0.0 }
        })
        .collect()
}

/// [tot1_s, prestige_total, count_bonus, combined_total] per grave.
fn ref_level_a(gs: &[RefGrave]) -> Vec<[f64; 4]> {
    let w = ref_weights(gs);
    gs.iter()
        .map(|g| {
            let (mut pt, mut cb) = (1.0, 0.0);
            for (j, &c) in g.counts.iter().enumerate() {
                if c > 0 {
                    pt += w[j];
                    cb += f64::from(c).sqrt() - 1.0;
                }
            }
            let d = g.divisor();
            [g.tot1() / d, pt / d, cb / d, (pt + cb) / d]
        })
        .collect()
}

fn ihs(x: f64) -> f64 {
    logos_engine_native::strict::log(x + (x * x + 1.0).sqrt())
}

/// [wealth6, material5] per grave.
#[allow(clippy::needless_range_loop)]
fn ref_level_b(gs: &[RefGrave], ty: &RefTypes) -> Vec<[f64; 2]> {
    let a = ref_level_a(gs);
    let n = gs.len() as f64;
    let nt = gs[0].counts.len();
    let nwith: Vec<f64> = (0..nt)
        .map(|j| gs.iter().filter(|g| g.counts[j] > 0).count() as f64)
        .collect();
    let mut known: Vec<f64> = gs.iter().filter_map(|g| g.depth).collect();
    known.sort_by(|x, y| x.partial_cmp(y).unwrap());
    let m = known.len();
    let med = if m == 0 {
        0.0
    } else if m % 2 == 1 {
        known[m / 2]
    } else {
        (known[m / 2 - 1] + known[m / 2]) / 2.0
    };
    let raw: Vec<[f64; 6]> = gs
        .iter()
        .zip(&a)
        .map(|(g, a)| {
            let (mut sk, mut tr, mut sc) = (0.0, 0.0, 0.0);
            for j in 0..nt {
                if g.counts[j] > 0 {
                    sk += f64::from(g.counts[j]) * ty.skill[j];
                    tr += f64::from(g.counts[j]) * ty.travel[j];
                    sc += n / nwith[j];
                }
            }
            [a[1], sk, sc, tr, g.meat, g.depth.unwrap_or(med)]
        })
        .collect();
    let mut norm = vec![[0.0f64; 6]; gs.len()];
    for k in 0..6 {
        let vals: Vec<f64> = raw
            .iter()
            .map(|r| if k < 5 { ihs(r[k]) } else { r[k] })
            .collect();
        let lo = vals.iter().copied().fold(f64::INFINITY, f64::min);
        let hi = vals.iter().copied().fold(f64::NEG_INFINITY, f64::max);
        for (i, v) in vals.iter().enumerate() {
            norm[i][k] = if hi > lo { (v - lo) / (hi - lo) } else { 0.0 };
        }
    }
    norm.iter()
        .map(|r| {
            let (mut acc, mut mat) = (0.0, 0.0);
            for (k, v) in r.iter().enumerate() {
                acc += v;
                if k == 4 {
                    mat = acc;
                }
            }
            [acc, mat]
        })
        .collect()
}

/// [n, gini, mean, absolute]; NaN for an undefined value.
fn ref_gini(xs: &[f64]) -> [f64; 4] {
    let mut x = xs.to_vec();
    x.sort_by(|a, b| a.partial_cmp(b).unwrap());
    let n = x.len();
    let (mut s, mut t) = (0.0, 0.0);
    for (i, v) in x.iter().enumerate() {
        s += (i + 1) as f64 * v;
        t += v;
    }
    let mean = if n > 0 { t / n as f64 } else { f64::NAN };
    if n < 2 || t <= 0.0 {
        return [n as f64, f64::NAN, mean, f64::NAN];
    }
    let g = (2.0 * s / t - (n + 1) as f64) / (n - 1) as f64;
    [n as f64, g, mean, g * mean]
}

// ============================================================================
// NetLogo 7.0.4
// ============================================================================

use logos_bridge_client::protocol::NlValue;
use logos_bridge_client::{Bridge, BridgeConfig, find_netlogo_home};

const NETLOGO_VERSION: &str = "7.0.4";

/// The host model. Its globals share names with locals of the file (`s`, `n`, `t`, `g`, `m`,
/// `acc`), so the file's locals must be renamed for it to compile. `extra` is a line before the
/// code (for the host declaring the csv extension itself).
fn host(extra: &str) -> String {
    format!(
        r#"<?xml version="1.0" encoding="utf-8"?>
<model version="NetLogo 7.0.4" snapToGrid="true">
  <code><![CDATA[{extra}globals [ s n t g m acc qg qt ]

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
</model>"#
    )
}

fn bridge() -> Bridge {
    let home = find_netlogo_home(NETLOGO_VERSION).expect("NetLogo 7.0.4; set LOGOS_NETLOGO_HOME");
    let jar = std::env::var_os("LOGOS_BRIDGE_JAR")
        .map(PathBuf::from)
        .unwrap_or_else(|| repo().join("bridge/build/libs/logos-bridge-0.0.0.jar"));
    Bridge::spawn(&BridgeConfig::new(home, NETLOGO_VERSION, jar)).expect("bridge")
}

type Ws = logos_bridge_client::protocol::WorkspaceId;

fn open_host_with(b: &Bridge, extra: &str) -> (tempfile::TempDir, Ws) {
    let dir = tempfile::tempdir().unwrap();
    let mut n = Nlogox::parse(host(extra)).unwrap();
    let code = n.code().unwrap();
    n.set_code(&include_in_code(&code)).unwrap();
    let path = dir.path().join("Qw-Test.nlogox");
    std::fs::write(&path, n.text()).unwrap();
    // After the model, so that the file's locals are renamed where they clash with its globals.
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

fn open_host(b: &Bridge) -> (tempfile::TempDir, Ws) {
    open_host_with(b, "")
}

/// A path as NetLogo wants it in a string: forward slashes.
fn nl_path(p: &Path) -> String {
    p.to_string_lossy().replace('\\', "/")
}

/// Sets the globals `qt` (types) and `qg` (graves) from a table and dictionary file.
fn load(b: &Bridge, ws: Ws, graves: &Path, types: &Path) {
    b.command(
        ws,
        &format!(
            "set qt qw-types (qw-read-table \"{}\") qw-default-type-mapping \
             set qg qw-graves (qw-read-table \"{}\") qw-default-mapping (qw-type-headers qt qw-default-prefix)",
            nl_path(types),
            nl_path(graves)
        ),
    )
    .unwrap();
}

fn load_fixture(b: &Bridge, ws: Ws) {
    load(
        b,
        ws,
        &fixtures().join("fixture-graves.csv"),
        &fixtures().join("fixture-types.csv"),
    );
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

/// A number; false (an undefined value) is NaN.
fn flat(v: &NlValue) -> f64 {
    match v {
        NlValue::Number(x) => *x,
        NlValue::Boolean(false) => f64::NAN,
        other => panic!("{other:?}"),
    }
}

fn numbers(b: &Bridge, ws: Ws, r: &str) -> Vec<f64> {
    match value(b, ws, r) {
        NlValue::List(v) => v.iter().map(flat).collect(),
        other => panic!("{r}: {other:?}"),
    }
}

fn rows(b: &Bridge, ws: Ws, r: &str) -> Vec<Vec<f64>> {
    match value(b, ws, r) {
        NlValue::List(v) => v
            .iter()
            .map(|row| match row {
                NlValue::List(c) => c.iter().map(flat).collect(),
                other => panic!("{r}: {other:?}"),
            })
            .collect(),
        other => panic!("{r}: {other:?}"),
    }
}

/// The text of a reporter that must fail.
fn error_of(b: &Bridge, ws: Ws, r: &str) -> String {
    match b.observe(ws, &[r]) {
        Err(e) => format!("{e:?}"),
        Ok(o) => match &o.values[0] {
            Err(e) => format!("{e:?}"),
            Ok(v) => panic!("{r} gave {v:?}"),
        },
    }
}

/// Equal as binary64, a NaN equal to a NaN.
fn same(a: f64, b: f64) -> bool {
    a.to_bits() == b.to_bits() || (a.is_nan() && b.is_nan())
}

fn assert_bits(got: f64, want: f64, what: &str) {
    assert!(
        same(got, want),
        "{what}: NetLogo {got:?} ({:#018x}) vs {want:?} ({:#018x})",
        got.to_bits(),
        want.to_bits()
    );
}

#[test]
#[ignore = "needs NetLogo 7.0.4 and the bridge jar"]
fn netlogo_compiles_the_file_with_and_without_the_host_declaring_csv() {
    let b = bridge();
    let (_d1, ws1) = open_host(&b);
    assert_eq!(numbers(&b, ws1, "(list 1 2)"), [1.0, 2.0]);
    let (_d2, ws2) = open_host_with(&b, "extensions [ csv ]\n");
    assert_eq!(numbers(&b, ws2, "(list 1 2)"), [1.0, 2.0]);
    b.shutdown().unwrap();
}

#[test]
#[ignore = "needs NetLogo 7.0.4 and the bridge jar"]
fn netlogo_gives_the_definitions_fixture_numbers_bit_for_bit() {
    let b = bridge();
    let (_dir, ws) = open_host(&b);
    load_fixture(&b, ws);
    let names = [
        "amphora",
        "beaker",
        "axe_hammer",
        "flint_blade",
        "shell_bead",
        "dog_tooth",
        "copper_ring",
        "clay_rattle",
    ];
    let mut checked = 0;
    // Type weights and the child-only flag.
    let w = numbers(&b, ws, "qw-type-weights qg");
    assert_eq!(w.len(), 8);
    for (t, got) in names.iter().zip(&w) {
        assert_bits(*got, want("weight", t, "weight"), t);
        checked += 1;
    }
    let flags = match value(&b, ws, "qw-childonly-flags qg") {
        NlValue::List(v) => v,
        other => panic!("{other:?}"),
    };
    for (t, got) in names.iter().zip(&flags) {
        let expect = expected()
            .into_iter()
            .find(|(k, i, f, _)| k == "weight" && i == t && f == "childonly")
            .unwrap()
            .3
            == "true";
        assert_eq!(*got, NlValue::Boolean(expect), "{t}");
    }
    // Level A and Level B for each grave.
    let ids: Vec<String> = (1..=16).map(|i| format!("F{i:02}")).collect();
    let a = rows(&b, ws, "qw-level-a qg");
    let lb = rows(&b, ws, "qw-level-b qg qt");
    assert_eq!((a.len(), lb.len()), (16, 16));
    for (i, id) in ids.iter().enumerate() {
        for (k, f) in ["tot1", "prestige_total", "count_bonus", "combined_total"]
            .iter()
            .enumerate()
        {
            assert_bits(a[i][k], want("grave", id, f), &format!("{id} {f}"));
            checked += 1;
        }
        for (k, f) in ["wealth6", "material5"].iter().enumerate() {
            assert_bits(lb[i][k], want("grave", id, f), &format!("{id} {f}"));
            checked += 1;
        }
    }
    // Ginis by group.
    let measures = [
        ("tot1_s", "map [ r -> item 0 r ] qw-level-a qg"),
        ("prestige_total", "map [ r -> item 1 r ] qw-level-a qg"),
        ("combined_total", "map [ r -> item 3 r ] qw-level-a qg"),
        ("wealth6", "map [ r -> item 0 r ] qw-level-b qg qt"),
        ("material5", "map [ r -> item 1 r ] qw-level-b qg qt"),
    ];
    for (name, vals) in measures {
        let r = rows(&b, ws, &format!("qw-group-ginis qg ({vals})"));
        assert_eq!(r.len(), 2);
        for (grp, row) in ["adults", "nonadults"].iter().zip(&r) {
            let id = format!("{grp}:{name}");
            for (k, f) in ["gini", "mean", "absolute"].iter().enumerate() {
                assert_bits(row[k + 1], want("group", &id, f), &format!("{id} {f}"));
                checked += 1;
            }
        }
    }
    // 8 weights + 16 x 6 grave values + 5 measures x 2 groups x 3.
    assert_eq!(checked, 8 + 96 + 30);
    eprintln!("{checked} fixture numbers equal the reference bit for bit");
    // The definition's hand check: amphora is 27/6.
    assert_eq!(w[0], 4.5);
    b.shutdown().unwrap();
}

#[test]
#[ignore = "needs NetLogo 7.0.4 and the bridge jar"]
fn netlogos_ln_is_fdlibms_log_on_every_probe_value() {
    let b = bridge();
    let (_dir, ws) = open_host(&b);
    let probe = fixtures().join("ln-probe.csv");
    let text = std::fs::read_to_string(&probe).unwrap();
    let xs: Vec<(f64, f64)> = text
        .lines()
        .skip(1)
        .map(|l| {
            let (x, y) = l.split_once(',').unwrap();
            (x.parse().unwrap(), y.parse().unwrap())
        })
        .collect();
    assert_eq!(xs.len(), 2645);
    // NetLogo reads the x column itself; the probe file is read by the library's reader.
    let got = numbers(
        &b,
        ws,
        &format!(
            "map [ r -> ln (item 0 r) ] (but-first qw-read-table \"{}\")",
            nl_path(&probe)
        ),
    );
    let read = numbers(
        &b,
        ws,
        &format!(
            "map [ r -> item 0 r ] (but-first qw-read-table \"{}\")",
            nl_path(&probe)
        ),
    );
    assert_eq!(got.len(), xs.len());
    let mut differ_from_std = 0;
    for (i, &(x, y)) in xs.iter().enumerate() {
        assert_bits(read[i], x, &format!("the x read for probe {i}"));
        assert_bits(got[i], y, &format!("ln({x:e}) (the reference's fdlibm)"));
        // The engine's port is the same function.
        assert_bits(
            logos_engine_native::strict::log(x),
            y,
            &format!("strict::log({x:e})"),
        );
        if x.ln().to_bits() != y.to_bits() {
            differ_from_std += 1;
        }
    }
    eprintln!(
        "ln: {} probe values equal fdlibm bit for bit; the platform's f64::ln differs on {differ_from_std}",
        xs.len()
    );
    b.shutdown().unwrap();
}

// ----------------------------------------------------------------------------
// Random tables against the independent version
// ----------------------------------------------------------------------------

struct Lcg(u64);

impl Lcg {
    fn next(&mut self) -> u64 {
        self.0 = self
            .0
            .wrapping_mul(6364136223846793005)
            .wrapping_add(1442695040888963407);
        self.0 >> 33
    }
    fn below(&mut self, n: u64) -> u64 {
        self.next() % n
    }
}

struct Table {
    graves: Vec<RefGrave>,
    types: RefTypes,
    graves_csv: String,
    types_csv: String,
}

/// A random table of `n` graves and 7 object types (the 7th in no grave, a child-only type
/// among the others), the grave file's columns in reverse order of the dictionary's, with a
/// column the library does not read, blank and `0` cells mixed.
fn random_table(seed: u64, n: usize, renamed: bool) -> Table {
    let nt = 7;
    let mut r = Lcg(seed);
    let phases = ["early", "middle", "late"];
    let mut graves = Vec::new();
    for _ in 0..n {
        let (na, nn) = match r.below(10) {
            0 | 1 => (0, 1 + r.below(2) as u32),
            2 | 3 => (2, r.below(2) as u32),
            4 => (1, 1),
            _ => (1, 0),
        };
        let adult = na > 0;
        let counts = (0..nt)
            .map(|j| {
                if j == 6 || (j == 5 && adult) {
                    return 0;
                }
                match r.below(10) {
                    0..=5 => 0,
                    6..=8 => 1 + r.below(4) as u32,
                    _ => 1 + r.below(30) as u32,
                }
            })
            .collect();
        let depth =
            (r.below(100) >= 15).then(|| 5.0 + r.below(86) as f64 + 0.5 * r.below(2) as f64);
        let meat = if r.below(5) == 0 {
            0.25 * (1 + r.below(60)) as f64
        } else {
            0.0
        };
        graves.push(RefGrave {
            phase: phases[r.below(3) as usize].into(),
            na,
            nn,
            depth,
            meat,
            counts,
        });
    }
    let types = RefTypes {
        skill: (0..nt).map(|_| 0.25 * r.below(400) as f64).collect(),
        travel: (0..nt)
            .map(|j| if j % 3 == 0 { 0.0 } else { r.below(120) as f64 })
            .collect(),
    };
    let (id_col, phase_col, na_col, nn_col, depth_col, meat_col, prefix) = if renamed {
        (
            "GraveNo", "Period", "Adults", "Children", "Depth", "Meat", "g_",
        )
    } else {
        (
            "grave_id",
            "phase",
            "n_adults",
            "n_nonadults",
            "grave_depth_cm",
            "meat_kg",
            "obj_",
        )
    };
    let mut head = vec![
        id_col.to_string(),
        "notes".to_string(),
        phase_col.to_string(),
        na_col.to_string(),
        nn_col.to_string(),
        depth_col.to_string(),
        meat_col.to_string(),
    ];
    for j in (0..nt).rev() {
        head.push(format!("{prefix}t{j}"));
    }
    let mut csv = head.join(",") + "\n";
    for (i, g) in graves.iter().enumerate() {
        let mut row = vec![
            format!("G{i:03}"),
            "x".into(),
            g.phase.clone(),
            g.na.to_string(),
            g.nn.to_string(),
            g.depth.map(|d| d.to_string()).unwrap_or_default(),
            if g.meat == 0.0 && i % 2 == 0 {
                String::new()
            } else {
                g.meat.to_string()
            },
        ];
        for j in (0..nt).rev() {
            let c = g.counts[j];
            row.push(if c == 0 && (i + j) % 2 == 0 {
                String::new()
            } else {
                c.to_string()
            });
        }
        csv += &(row.join(",") + "\n");
    }
    let mut tcsv = String::from("type,material,skill_hours,travel_hours\n");
    for j in 0..nt {
        tcsv += &format!("t{j},m,{},{}\n", types.skill[j], types.travel[j]);
    }
    Table {
        graves,
        types,
        graves_csv: csv,
        types_csv: tcsv,
    }
}

const RENAMED_MAPPING: &str = "[ [\"id\" \"GraveNo\"] [\"phase\" \"Period\"] [\"n-adults\" \"Adults\"] [\"n-nonadults\" \"Children\"] [\"depth\" \"Depth\"] [\"meat\" \"Meat\"] ]";

fn check_table(b: &Bridge, ws: Ws, dir: &Path, name: &str, t: &Table, renamed: bool) {
    let gp = dir.join(format!("{name}-graves.csv"));
    let tp = dir.join(format!("{name}-types.csv"));
    std::fs::write(&gp, &t.graves_csv).unwrap();
    std::fs::write(&tp, &t.types_csv).unwrap();
    let (mapping, prefix) = if renamed {
        (RENAMED_MAPPING, "\"g_\"")
    } else {
        ("qw-default-mapping", "qw-default-prefix")
    };
    b.command(
        ws,
        &format!(
            "set qt qw-types (qw-read-table \"{}\") qw-default-type-mapping \
             set qg qw-graves (qw-read-table \"{}\") {mapping} (qw-type-headers qt {prefix})",
            nl_path(&tp),
            nl_path(&gp)
        ),
    )
    .unwrap();
    // The whole table, then the graves of one phase (weights from that phase alone).
    for phase in [None, Some("middle")] {
        let (sel, graves): (String, Vec<RefGrave>) = match phase {
            None => ("qg".into(), t.graves.clone()),
            Some(p) => (
                format!("qw-where-phase qg \"{p}\""),
                t.graves.iter().filter(|g| g.phase == p).cloned().collect(),
            ),
        };
        let tag = format!("{name} {phase:?}");
        let a = rows(b, ws, &format!("qw-level-a ({sel})"));
        let ra = ref_level_a(&graves);
        assert_eq!(a.len(), ra.len(), "{tag}");
        for (i, (got, want)) in a.iter().zip(&ra).enumerate() {
            for k in 0..4 {
                assert_bits(got[k], want[k], &format!("{tag} grave {i} level A [{k}]"));
            }
        }
        let lb = rows(b, ws, &format!("qw-level-b ({sel}) qt"));
        let rb = ref_level_b(&graves, &t.types);
        for (i, (got, want)) in lb.iter().zip(&rb).enumerate() {
            for k in 0..2 {
                assert_bits(got[k], want[k], &format!("{tag} grave {i} level B [{k}]"));
            }
        }
        // Ginis, adults and the rest.
        let groups = [
            ("map [ r -> item 3 r ] qw-level-a (SEL)", 3usize, true),
            ("map [ r -> item 0 r ] qw-level-b (SEL) qt", 0, false),
            ("map [ r -> item 1 r ] qw-level-b (SEL) qt", 1, false),
        ];
        for (expr, k, is_a) in groups {
            let expr = expr.replace("SEL", &sel);
            let got = rows(b, ws, &format!("qw-group-ginis ({sel}) ({expr})"));
            let vals: Vec<f64> = if is_a {
                ra.iter().map(|r| r[k]).collect()
            } else {
                rb.iter().map(|r| r[k]).collect()
            };
            for (gi, adult) in [(0usize, true), (1, false)] {
                let xs: Vec<f64> = graves
                    .iter()
                    .zip(&vals)
                    .filter(|(g, _)| g.adult() == adult)
                    .map(|(_, v)| *v)
                    .collect();
                let want = ref_gini(&xs);
                for f in 0..4 {
                    assert_bits(
                        got[gi][f],
                        want[f],
                        &format!("{tag} gini {expr} {gi} [{f}]"),
                    );
                }
            }
        }
    }
    // The weights on the whole table, and which types are child-only.
    let w = numbers(b, ws, "qw-type-weights qg");
    let rw = ref_weights(&t.graves);
    for (j, (g, r)) in w.iter().zip(&rw).enumerate() {
        assert_bits(*g, *r, &format!("{name} weight t{j}"));
    }
    assert_eq!(w[6], 0.0, "a type no grave has weighs 0");
}

#[test]
#[ignore = "needs NetLogo 7.0.4 and the bridge jar"]
fn netlogo_matches_an_independent_version_on_random_tables() {
    let b = bridge();
    let (dir, ws) = open_host(&b);
    let mut graves_seen = 0;
    for (seed, n, renamed) in [(1u64, 40usize, false), (20, 75, true), (303, 120, false)] {
        let t = random_table(seed, n, renamed);
        // The table has adult graves, non-adult graves and a child-only type.
        assert!(t.graves.iter().any(|g| !g.adult()));
        assert!(t.graves.iter().any(|g| g.na > 1));
        assert!(t.graves.iter().any(|g| g.depth.is_none()));
        check_table(&b, ws, dir.path(), &format!("t{seed}"), &t, renamed);
        graves_seen += n;
    }
    eprintln!(
        "3 random tables, {graves_seen} graves: equal to the independent version bit for bit"
    );
    b.shutdown().unwrap();
}

#[test]
#[ignore = "needs NetLogo 7.0.4 and the bridge jar"]
fn netlogo_reads_by_prefix_refuses_bad_counts_and_writes_results() {
    let b = bridge();
    let (dir, ws) = open_host(&b);
    let fx = fixtures().join("fixture-graves.csv");
    // The object columns by prefix are the dictionary's types, in column order.
    let by_prefix = value(
        &b,
        ws,
        &format!(
            "qw-prefixed-headers (qw-read-table \"{}\") qw-default-prefix",
            nl_path(&fx)
        ),
    );
    let NlValue::List(h) = by_prefix else {
        panic!()
    };
    assert_eq!(h.len(), 8);
    assert_eq!(h[0], NlValue::String("obj_amphora".into()));
    assert_eq!(h[7], NlValue::String("obj_clay_rattle".into()));

    // Bad input is an error that names the grave, not a rounded number.
    let bad = |name: &str, row: &str| -> String {
        let p = dir.path().join(name);
        std::fs::write(
            &p,
            format!("grave_id,n_adults,n_nonadults,obj_a,obj_b\n{row}\n"),
        )
        .unwrap();
        error_of(
            &b,
            ws,
            &format!(
                "qw-graves (qw-read-table \"{}\") qw-default-mapping (list \"obj_a\" \"obj_b\")",
                nl_path(&p)
            ),
        )
    };
    let e = bad("neg.csv", "X1,1,0,-1,2");
    assert!(e.contains("quantwealth") && e.contains("X1"), "{e}");
    let e = bad("frac.csv", "X2,1,0,1.5,2");
    assert!(e.contains("quantwealth") && e.contains("X2"), "{e}");
    let e = bad("none.csv", "X3,0,0,1,2");
    assert!(e.contains("quantwealth") && e.contains("X3"), "{e}");
    let e = bad("text.csv", "X4,1,0,many,2");
    assert!(e.contains("quantwealth") && e.contains("X4"), "{e}");
    let e = error_of(
        &b,
        ws,
        &format!(
            "qw-graves (qw-read-table \"{}\") qw-default-mapping (list \"obj_missing\")",
            nl_path(&fx)
        ),
    );
    assert!(e.contains("obj_missing"), "{e}");

    // With neither adult column every grave is one adult; a table of one grave has no Gini.
    let p = dir.path().join("plain.csv");
    std::fs::write(&p, "grave_id,obj_a,obj_b\nA,1,0\nB,1,1\nC,0,0\n").unwrap();
    let mapping = "[ [\"id\" \"grave_id\"] ]";
    let ra = rows(
        &b,
        ws,
        &format!(
            "qw-level-a (qw-graves (qw-read-table \"{}\") {mapping} (list \"obj_a\" \"obj_b\"))",
            nl_path(&p)
        ),
    );
    // TOT1 = 2, 3, 1; weights a = (2+3)/2 = 2.5, b = 3; prestige 1 + 2.5 = 3.5, 1 + 2.5 + 3 = 6.5, 1.
    assert_eq!(
        ra,
        [
            [2.0, 3.5, 0.0, 3.5],
            [3.0, 6.5, 0.0, 6.5],
            [1.0, 1.0, 0.0, 1.0]
        ]
    );
    let g1 = numbers(&b, ws, "qw-gini (list 5)");
    assert_eq!(g1[0], 1.0);
    assert!(g1[1].is_nan() && g1[3].is_nan());
    assert_eq!(g1[2], 5.0);
    let g0 = numbers(&b, ws, "qw-gini (list 0 0 0)");
    assert!(g0[1].is_nan());
    assert_eq!(g0[2], 0.0);

    // The results go to a CSV file through csv:to-file.
    load_fixture(&b, ws);
    let out = dir.path().join("results.csv");
    b.command(
        ws,
        &format!("csv:to-file \"{}\" (qw-result-rows-a qg)", nl_path(&out)),
    )
    .unwrap();
    let text = std::fs::read_to_string(&out).unwrap();
    let lines: Vec<&str> = text.lines().collect();
    assert_eq!(lines.len(), 17);
    assert!(lines[0].contains("combined_total"), "{}", lines[0]);
    let f01: Vec<&str> = lines[1].split(',').collect();
    assert_eq!(f01[0].trim_matches('"'), "F01");
    assert_bits(
        f01[2].parse().unwrap(),
        want("grave", "F01", "prestige_total"),
        "F01 in the written file",
    );
    let out_b = dir.path().join("results-b.csv");
    b.command(
        ws,
        &format!(
            "csv:to-file \"{}\" (qw-result-rows-b qg qt)",
            nl_path(&out_b)
        ),
    )
    .unwrap();
    assert_eq!(std::fs::read_to_string(&out_b).unwrap().lines().count(), 17);
    b.shutdown().unwrap();
}

#[test]
#[ignore = "needs NetLogo 7.0.4 and the bridge jar"]
fn netlogo_the_library_draws_no_random_numbers() {
    let b = bridge();
    let (_dir, ws) = open_host(&b);
    load_fixture(&b, ws);
    b.command(ws, "random-seed 5").unwrap();
    let without = numbers(&b, ws, "(list random 1000000)");
    b.command(
        ws,
        "random-seed 5 \
         let x1 qw-level-a qg \
         let x2 qw-level-b qg qt \
         let x3 qw-group-ginis qg (map [ r -> item 1 r ] x1)",
    )
    .unwrap();
    let with = numbers(&b, ws, "(list random 1000000)");
    assert_eq!(with, without);
    b.shutdown().unwrap();
}

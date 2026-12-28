//! `analysis.*`: the statistics the docs describe, reached through the capability layer, with
//! the numbers the docs give, and a check that every command the docs name exists and every
//! analysis the layer has is in the docs.

use std::collections::BTreeSet;

use logos_capabilities::analysis::NAMES;
use logos_capabilities::{Actor, Channel, DiskHost, ErrorKind, Layer, NoEnvironment};
use serde_json::{Value, json};

mod common;
use common::repo;

fn layer() -> (Layer, u64) {
    let layer = Layer::new(Box::new(DiskHost::new(Box::new(NoEnvironment))));
    let s = layer.open_session(Actor::Client("test".into()), Channel::Api, None);
    (layer, s)
}

fn call(name: &str, params: Value) -> Value {
    let (layer, s) = layer();
    layer
        .call(s, &format!("analysis.{name}"), params)
        .unwrap_or_else(|e| panic!("{name}: {e:?}"))
}

fn refused(name: &str, params: Value) -> String {
    let (layer, s) = layer();
    let e = layer
        .call(s, &format!("analysis.{name}"), params)
        .unwrap_err();
    assert_eq!(e.kind, ErrorKind::InvalidParams, "{}", e.message);
    e.message
}

fn near(a: &Value, b: f64, tolerance: f64) {
    let a = a.as_f64().unwrap_or_else(|| panic!("{a} is not a number"));
    assert!(
        (a - b).abs() < tolerance,
        "{a} is not within {tolerance} of {b}"
    );
}

#[test]
fn morans_i_gives_the_values_of_its_doc() {
    // docs/morans-i.md: a 3 by 3 rook checkerboard is -1, 0..8 row by row is 1/2.
    let checker = call(
        "morans_i",
        json!({"width": 3, "height": 3, "values": [1, 0, 1, 0, 1, 0, 1, 0, 1]}),
    );
    near(&checker["i"], -1.0, 1e-12);
    assert_eq!(checker["patches"], 9);
    let ramp = call(
        "morans_i",
        json!({"width": 3, "height": 3, "values": [0, 1, 2, 3, 4, 5, 6, 7, 8], "neighborhood": "rook"}),
    );
    near(&ramp["i"], 0.5, 1e-12);
    // Queen neighbors and wrapping change it; a missing patch (null) is left out.
    let queen = call(
        "morans_i",
        json!({"width": 3, "height": 3, "values": [0, 1, 2, 3, 4, 5, 6, 7, 8], "neighborhood": "queen"}),
    );
    assert!(queen["i"] != ramp["i"]);
    let wrapped = call(
        "morans_i",
        json!({"width": 3, "height": 3, "values": [0, 1, 2, 3, 4, 5, 6, 7, 8],
               "wrap_x": true, "wrap_y": true}),
    );
    assert!(wrapped["i"] != ramp["i"]);
    let hole = call(
        "morans_i",
        json!({"width": 3, "height": 3, "values": [0, 1, 2, 3, null, 5, 6, 7, 8]}),
    );
    assert_eq!(hole["patches"], 8);
}

#[test]
fn morans_i_says_what_is_wrong() {
    let m = refused(
        "morans_i",
        json!({"width": 3, "height": 3, "values": [1, 2, 3]}),
    );
    assert!(m.contains("9"), "{m}");
    let m = refused(
        "morans_i",
        json!({"width": 2, "height": 2, "values": [4, 4, 4, 4]}),
    );
    assert!(m.to_lowercase().contains("constant"), "{m}");
}

#[test]
fn ripley_k_and_l_follow_their_definitions() {
    let r = call(
        "ripley",
        json!({"points": [[0, 0], [1, 0], [0, 1], [1, 1]],
               "window": {"min_x": 0, "max_x": 2, "min_y": 0, "max_y": 2},
               "radii": [0.5, 1.0]}),
    );
    let rows = r["rows"].as_array().unwrap();
    assert_eq!(rows.len(), 2);
    assert!(rows[1]["k"].as_f64().unwrap() > 0.0);
    for row in rows {
        let (k, l) = (row["k"].as_f64().unwrap(), row["l"].as_f64().unwrap());
        assert!((l - (k / std::f64::consts::PI).sqrt()).abs() < 1e-12);
    }
    // No pair within 0.5 of each other: K is 0 there.
    assert_eq!(rows[0]["k"], 0.0);
    let m = refused(
        "ripley",
        json!({"points": [[0, 0], [1, 1]],
               "window": {"min_x": 0, "max_x": 2, "min_y": 0, "max_y": 2},
               "radii": [5.0]}),
    );
    assert!(!m.is_empty());
}

#[test]
fn inequality_gives_the_decomposition_of_its_doc() {
    // docs/theil-index.md: T = 0.187445, T_B = 0.056633, T_W = 0.130812.
    let r = call(
        "inequality",
        json!({"values": [1, 3, 2, 6], "groups": [0, 0, 1, 1]}),
    );
    near(&r["theil"], 0.187445, 1e-6);
    near(&r["decomposition"]["between"], 0.056633, 1e-6);
    near(&r["decomposition"]["within"], 0.130812, 1e-6);
    let lorenz = r["lorenz"].as_array().unwrap();
    assert_eq!(lorenz.last().unwrap(), &json!([1.0, 1.0]));
    // Equal values: no inequality; no groups: no decomposition.
    let equal = call("inequality", json!({"values": [5, 5, 5, 5]}));
    near(&equal["gini"], 0.0, 1e-12);
    near(&equal["theil"], 0.0, 1e-12);
    assert!(equal["decomposition"].is_null());
    refused("inequality", json!({"values": [0, 0]}));
    refused("inequality", json!({"values": [1, 2], "groups": [0]}));
}

#[test]
fn aoristic_sums_match_the_doc() {
    // docs/aoristic-analysis.md.
    let r = call(
        "aoristic",
        json!({"ranges": [[0, 10], [2, 6]], "bins": [[0, 5], [5, 10]]}),
    );
    assert_eq!(r["sums"], json!([1.25, 0.75]));
    refused(
        "aoristic",
        json!({"ranges": [[0, 10]], "bins": [[5, 10], [0, 5]]}),
    );
}

#[test]
fn noise_colour_matches_the_library() {
    // A series with a clear period: its spectrum slope and DFA exponent are what the library
    // gives, and the points are the pairs the fit used.
    let series: Vec<f64> = (0..128)
        .map(|t| ((t * 37 % 101) as f64) + (t as f64 * 0.3).sin() * 5.0)
        .collect();
    let spec = call(
        "power_spectrum",
        json!({"series": series, "min_frequency": 2, "max_frequency": 30}),
    );
    let direct = logos_experiment::dfa::power_spectrum_slope(&series, 2, 30).unwrap();
    assert_eq!(spec["slope"].as_f64().unwrap(), direct.slope);
    assert_eq!(
        spec["points"].as_array().unwrap().len(),
        direct.points.len()
    );
    let dfa = call(
        "dfa",
        json!({"series": series, "min_box": 4, "max_box": 32, "n_boxes": 6}),
    );
    let direct = logos_experiment::dfa::dfa_alpha(&series, 4, 32, 6).unwrap();
    assert_eq!(dfa["alpha"].as_f64().unwrap(), direct.alpha);
    refused(
        "power_spectrum",
        json!({"series": [1, 1, 1, 1, 1, 1], "min_frequency": 1, "max_frequency": 2}),
    );
    refused(
        "dfa",
        json!({"series": [1, 2, 3], "min_box": 4, "max_box": 8, "n_boxes": 3}),
    );
}

#[test]
fn brainerd_robinson_scores_profiles() {
    let r = call(
        "brainerd_robinson",
        json!({"assemblages": [[10, 0], [0, 10], [5, 5], [0, 0]], "names": ["a", "b", "c", "empty"]}),
    );
    assert_eq!(r["names"], json!(["a", "b", "c", "empty"]));
    let m = &r["matrix"];
    assert_eq!(m[0][0], 200.0);
    assert_eq!(m[0][1], 0.0);
    assert_eq!(m[0][2], 100.0);
    assert_eq!(m[1][0], m[0][1]);
    // An assemblage with no artifacts has no profile.
    assert!(m[3][0].is_null() && m[0][3].is_null() && m[3][3].is_null());
    let bad = refused("brainerd_robinson", json!({"assemblages": [[1, -1]]}));
    assert!(bad.contains("negative"), "{bad}");
    refused("brainerd_robinson", json!({"assemblages": [[1, 2], [1]]}));
}

#[test]
fn paired_comparison_reports_the_differences() {
    let r = call(
        "paired_comparison",
        json!({"seeds": [1, 2, 3], "first": [11, 12, 13], "second": [1, 2, 3]}),
    );
    assert_eq!(r["differences"], json!([10.0, 10.0, 10.0]));
    near(&r["mean"], 10.0, 1e-12);
    refused(
        "paired_comparison",
        json!({"seeds": [1, 2], "first": [1, 2], "second": [1]}),
    );
}

#[test]
fn a_call_with_the_same_parameters_gives_the_same_result() {
    let p = json!({"values": [3, 1, 4, 1, 5, 9, 2, 6], "groups": [0, 0, 0, 0, 1, 1, 1, 1]});
    assert_eq!(call("inequality", p.clone()), call("inequality", p));
}

fn identity_curve_rows() -> Vec<Vec<f64>> {
    (0..=100)
        .map(|i| vec![2000.0 + 50.0 * i as f64, 2000.0 + 50.0 * i as f64, 0.0])
        .collect()
}

#[test]
fn sum_calibration_on_an_identity_curve_gives_the_dates_own_normals() {
    let r = call(
        "sum_calibration",
        json!({"dates": [[4000, 30], [4000, 30], [6000, 60]],
               "curve": identity_curve_rows(), "from": 2000, "to": 7000, "ranges": 0.9545}),
    );
    let years = r["years"].as_array().unwrap();
    let sum: Vec<f64> = r["sum"]
        .as_array()
        .unwrap()
        .iter()
        .map(|v| v.as_f64().unwrap())
        .collect();
    assert_eq!(years.len(), 5001);
    // Each date adds one unit.
    near(&json!(sum.iter().sum::<f64>()), 3.0, 1e-9);
    // Two dates at 4000 (sd 30) peak at twice a normal's top; the one at 6000 (sd 60) at half
    // that of its own.
    let top = 1.0 / (30.0 * (2.0 * std::f64::consts::PI).sqrt());
    near(&json!(sum[2000]), 2.0 * top, 1e-6);
    near(&json!(sum[4000]), top / 2.0, 1e-6);
    let ranges = r["ranges"].as_array().unwrap();
    assert_eq!(ranges.len(), 3);
    let first = ranges[0]["ranges"][0].as_array().unwrap();
    near(&first[0], 3940.0, 2.0);
    near(&first[1], 4060.0, 2.0);
    // Normalized, it integrates to one.
    let n = call(
        "sum_calibration",
        json!({"dates": [[4000, 30], [5000, 30]], "curve": identity_curve_rows(),
               "from": 2000, "to": 7000, "step": 2, "normalize": true}),
    );
    let total: f64 = n["sum"]
        .as_array()
        .unwrap()
        .iter()
        .map(|v| v.as_f64().unwrap())
        .sum();
    near(&json!(total * 2.0), 1.0, 1e-9);
}

#[test]
fn sum_calibration_reads_a_curve_file_in_the_intcal_layout() {
    let dir = tempfile::tempdir().unwrap();
    let file = dir.path().join("curve.14c");
    let mut text = String::from("# a test curve, cal BP, 14C BP, sigma\n");
    for row in identity_curve_rows() {
        text.push_str(&format!("{}, {}, {}, 0, 0\n", row[0], row[1], row[2]));
    }
    std::fs::write(&file, text).unwrap();
    let p = |curve: Value| {
        let mut p = json!({"dates": [[4000, 30]], "from": 3500, "to": 4500});
        p.as_object_mut()
            .unwrap()
            .extend(curve.as_object().unwrap().clone());
        p
    };
    let by_file = call(
        "sum_calibration",
        p(json!({"curve_file": file.to_str().unwrap()})),
    );
    let by_rows = call(
        "sum_calibration",
        p(json!({"curve": identity_curve_rows()})),
    );
    assert_eq!(by_file["sum"], by_rows["sum"]);
    // Both or neither is refused, and a missing file is not found.
    refused("sum_calibration", p(json!({})));
    refused(
        "sum_calibration",
        p(json!({"curve": identity_curve_rows(), "curve_file": file.to_str().unwrap()})),
    );
    let (layer, s) = layer();
    let e = layer
        .call(
            s,
            "analysis.sum_calibration",
            p(json!({"curve_file": dir.path().join("none.14c").to_str().unwrap()})),
        )
        .unwrap_err();
    assert_eq!(e.kind, ErrorKind::NotFound);
    // A date that falls outside the curve names itself.
    let m = refused(
        "sum_calibration",
        json!({"dates": [[4000, 30], [100, 10]], "curve": identity_curve_rows(), "from": 2000, "to": 7000}),
    );
    assert!(m.contains("date 2"), "{m}");
}

#[test]
fn brainerd_robinson_networks_join_alike_assemblages() {
    let r = call(
        "brainerd_robinson_network",
        json!({"assemblages": [[90, 10, 0], [80, 20, 0], [0, 10, 90], [0, 20, 80], [0, 0, 0]],
               "names": ["a", "b", "c", "d", "empty"], "threshold": 150}),
    );
    assert_eq!(r["ties"].as_array().unwrap().len(), 2);
    assert_eq!(
        r["ties"][0],
        json!({"a": "a", "b": "b", "coefficient": 180.0, "weight": 0.9})
    );
    assert_eq!(r["components"], 3);
    assert_eq!(r["nodes"][4]["degree"], 0);
    assert_eq!(r["nodes"][2]["component"], 1);
    let all = call(
        "brainerd_robinson_network",
        json!({"assemblages": [[90, 10, 0], [80, 20, 0], [0, 10, 90], [0, 20, 80], [0, 0, 0]]}),
    );
    assert_eq!(all["ties"].as_array().unwrap().len(), 6);
    assert_eq!(all["nodes"][0]["name"], "0");
    refused(
        "brainerd_robinson_network",
        json!({"assemblages": [[1, 2]], "threshold": 250}),
    );
}

// ---------------------------------------------------------------------------------- the docs

const DOCS: &[(&str, &str)] = &[
    ("morans-i.md", "morans_i"),
    ("ripley-k-l.md", "ripley"),
    ("theil-index.md", "inequality"),
    ("aoristic-analysis.md", "aoristic"),
    ("power-spectrum.md", "power_spectrum"),
    ("power-spectrum.md", "dfa"),
    ("archaeology-similarity.md", "brainerd_robinson"),
    ("common-random-numbers.md", "paired_comparison"),
    ("archaeology-similarity.md", "brainerd_robinson_network"),
    ("archaeology-sum-calibration.md", "sum_calibration"),
];

fn commands_in(text: &str) -> (BTreeSet<String>, BTreeSet<String>) {
    let (mut cli, mut capability) = (BTreeSet::new(), BTreeSet::new());
    let word = |s: &str| {
        s.chars()
            .take_while(|c| c.is_ascii_alphanumeric() || *c == '_' || *c == '-')
            .collect::<String>()
    };
    for (i, _) in text.match_indices("logos analyze ") {
        let name = word(&text[i + "logos analyze ".len()..]);
        // Not an option (--list) or the placeholder NAME.
        if name.chars().next().is_some_and(|c| c.is_ascii_lowercase()) {
            cli.insert(name);
        }
    }
    for (i, _) in text.match_indices("`analysis.") {
        capability.insert(word(&text[i + "`analysis.".len()..]));
    }
    (cli, capability)
}

#[test]
fn every_analysis_command_the_docs_name_exists_and_every_analysis_is_in_the_docs() {
    let (layer, _) = layer();
    let table: BTreeSet<String> = layer
        .table()
        .into_iter()
        .filter_map(|c| c.name.strip_prefix("analysis.").map(str::to_owned))
        .collect();
    let names: BTreeSet<String> = NAMES.iter().map(|n| n.to_string()).collect();
    // `analysis.catalog` and `analysis.surrogate` work on a model's results and are described
    // with the surrogate; NAMES is the statistics that take their numbers in the call.
    assert!(
        names.is_subset(&table),
        "every name in NAMES is a capability"
    );

    let mut documented = BTreeSet::new();
    for entry in std::fs::read_dir(repo().join("docs")).unwrap() {
        let path = entry.unwrap().path();
        if path.extension().is_none_or(|e| e != "md") {
            continue;
        }
        let text = std::fs::read_to_string(&path).unwrap();
        let (cli, capability) = commands_in(&text);
        for name in &cli {
            let name = name.replace('-', "_");
            assert!(
                names.contains(&name),
                "{} gives `logos analyze {name}`, which does not exist",
                path.display()
            );
            documented.insert(name);
        }
        for name in &capability {
            let name = name.replace('-', "_");
            assert!(
                table.contains(&name),
                "{} names `analysis.{name}`, which is not a capability",
                path.display()
            );
            if names.contains(&name) {
                documented.insert(name);
            }
        }
    }
    assert_eq!(documented, names, "every analysis is described in a doc");
    for (doc, name) in DOCS {
        let text = std::fs::read_to_string(repo().join("docs").join(doc)).unwrap();
        let (cli, capability) = commands_in(&text);
        assert!(
            cli.contains(*name) && capability.contains(*name),
            "{doc} should give `logos analyze {name}` and `analysis.{name}`"
        );
    }
}

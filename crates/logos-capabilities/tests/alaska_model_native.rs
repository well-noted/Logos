//! The Alaska mixed-economies model (`examples/alaska-mixed-economies`) on the native engine: it opens, sets up each community
//! from the edge files in `data/alaska/`, removes parts by hand, and draws curves.
//!
//! The networks are GPL data outside the repository: the tests read the folder
//! `LOGOS_ALASKA_DATA` names, else the folder the example ships them in.

use std::path::{Path, PathBuf};

use logos_bridge_client::Bridge;
use logos_bridge_client::protocol::{NlValue, WorkspaceId};

fn example() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../../examples/alaska-mixed-economies")
}

/// The model with its `src/` and the edge files in `data/alaska/`, as a person would copy them.
fn copy_model(dir: &Path, data: &Path) -> PathBuf {
    std::fs::create_dir_all(dir.join("src")).unwrap();
    for entry in std::fs::read_dir(example().join("src")).unwrap().flatten() {
        std::fs::copy(entry.path(), dir.join("src").join(entry.file_name())).unwrap();
    }
    std::fs::create_dir_all(dir.join("data/alaska")).unwrap();
    // The published curves the plot draws beside the model's, with their dictionary.
    for name in ["baggio-fig3.csv", "baggio-fig3-README.md"] {
        std::fs::copy(
            example().join("data").join(name),
            dir.join("data").join(name),
        )
        .unwrap();
    }
    for name in ["Wainwright.edges", "Kaktovi.edges", "Venetie.edges"] {
        std::fs::copy(data.join(name), dir.join("data/alaska").join(name)).unwrap();
    }
    let model = dir.join("alaska-mixed-economies.nlogox");
    std::fs::copy(example().join("alaska-mixed-economies.nlogox"), &model).unwrap();
    model
}

fn data() -> Option<PathBuf> {
    let folder = std::env::var_os("LOGOS_ALASKA_DATA")
        .map(PathBuf::from)
        .unwrap_or_else(|| example().join("data/alaska"));
    folder.is_dir().then_some(folder)
}

fn observed(bridge: &Bridge, ws: WorkspaceId, what: &str) -> String {
    let r = bridge.observe(ws, &[what]).unwrap();
    match r.values.into_iter().next().unwrap() {
        Ok(NlValue::String(s)) => s,
        Ok(NlValue::Number(n)) => format!("{n}"),
        Ok(v) => format!("{v:?}"),
        Err(e) => panic!("{what}: {e:?}"),
    }
}

#[test]
fn the_model_sets_up_each_community_and_removes_parts() {
    let Some(data) = data() else {
        eprintln!("LOGOS_ALASKA_DATA is not set: skipped");
        return;
    };
    let dir = tempfile::tempdir().unwrap();
    let model = copy_model(dir.path(), &data);
    let native = logos_native_bridge::start().unwrap();
    let opened = native.open(&model).unwrap();
    assert!(opened.compiled, "{:?}", opened.errors);
    let ws = opened.workspace;
    for (community, nodes, intact) in [
        ("Wainwright", "218", "0.1269"),
        ("Kaktovik", "164", "0.0861"),
        ("Venetie", "206", "0.0500"),
    ] {
        native
            .command(ws, &format!("set community \"{community}\" setup"))
            .unwrap_or_else(|e| panic!("setup of {community}: {e}"));
        assert_eq!(observed(&native, ws, "households-left"), nodes);
        let i = observed(&native, ws, "mux-interconnectedness");
        let i: f64 = i.parse().unwrap();
        assert_eq!(format!("{i:.4}"), intact, "{community}");
        assert_eq!(observed(&native, ws, "relative-i"), "1");
        // One household goes: the most productive, targeted.
        native.command(ws, "remove-next").unwrap();
        assert_eq!(
            observed(&native, ws, "households-left"),
            (nodes.parse::<u32>().unwrap() - 1).to_string()
        );
        let after: f64 = observed(&native, ws, "relative-i").parse().unwrap();
        assert!(after < 1.0 && after > 0.0, "{community}: {after}");
    }
    let _ = native.dispose(ws);
}

#[test]
fn a_curve_is_drawn_and_leaves_the_hand_removals_alone() {
    let Some(data) = data() else {
        eprintln!("LOGOS_ALASKA_DATA is not set: skipped");
        return;
    };
    let dir = tempfile::tempdir().unwrap();
    let model = copy_model(dir.path(), &data);
    let native = logos_native_bridge::start().unwrap();
    let opened = native.open(&model).unwrap();
    assert!(opened.compiled, "{:?}", opened.errors);
    let ws = opened.workspace;
    native
        .command(ws, "set community \"Venetie\" setup")
        .unwrap();
    native
        .command(
            ws,
            "set what-to-remove \"relations\" set which-first \"targeted\" run-curve",
        )
        .unwrap();
    assert_eq!(observed(&native, ws, "length targeted-points"), "8");
    assert_eq!(observed(&native, ws, "last last targeted-points"), "0");
    assert_eq!(observed(&native, ws, "households-left"), "206");
    native
        .command(ws, "set which-first \"random\" set curve-runs 5 run-curve")
        .unwrap();
    let n = observed(&native, ws, "length random-points");
    assert!(n.parse::<u32>().unwrap() > 2, "{n}");

    // After households have been taken by hand, curves still run (on what is left), and the
    // removals made by hand stay as they were.
    native
        .command(
            ws,
            "set what-to-remove \"households\" set which-first \"targeted\" prepare-removals remove-next remove-next remove-next",
        )
        .unwrap();
    assert_eq!(observed(&native, ws, "households-left"), "203");
    let by_hand = raw(&native, ws, "relative-i");
    native.command(ws, "run-curve").unwrap();
    assert_eq!(observed(&native, ws, "length targeted-points"), "204");
    assert_eq!(observed(&native, ws, "last last targeted-points"), "0");
    assert_eq!(observed(&native, ws, "households-left"), "203");
    assert_eq!(raw(&native, ws, "relative-i"), by_hand);
    // The curve starts from the network as it is: its 1 is the community with three gone.
    assert_eq!(observed(&native, ws, "first last targeted-points"), "1");
    let _ = native.dispose(ws);
}

#[test]
fn the_choosers_and_the_monitors_are_safe_in_any_order() {
    let Some(data) = data() else {
        eprintln!("LOGOS_ALASKA_DATA is not set: skipped");
        return;
    };
    let dir = tempfile::tempdir().unwrap();
    let model = copy_model(dir.path(), &data);
    let native = logos_native_bridge::start().unwrap();
    let opened = native.open(&model).unwrap();
    assert!(opened.compiled, "{:?}", opened.errors);
    let ws = opened.workspace;
    // Before setup, every monitor of the interface reports something and none fails.
    for monitor in [
        "households-left",
        "interconnectedness-now",
        "relative-i",
        "next-removal",
        "household-layers",
        "household-participation",
        "household-gives",
        "curve-note",
        "decision-counts",
    ] {
        assert!(!raw(&native, ws, monitor).starts_with("error"), "{monitor}");
    }
    native.command(ws, "remove-next").unwrap();
    native
        .command(ws, "set community \"Venetie\" setup")
        .unwrap();
    // Changing a chooser after setup makes the next removal follow it: a relation goes, not a
    // household, and the households stay.
    native
        .command(ws, "set what-to-remove \"relations\" remove-next")
        .unwrap();
    assert_eq!(observed(&native, ws, "households-left"), "206");
    assert_eq!(observed(&native, ws, "removals-done"), "1");
    let after: f64 = observed(&native, ws, "relative-i").parse().unwrap();
    assert!(after < 1.0, "a relation was removed, {after}");
    // A data folder named without its slash works.
    native
        .command(ws, "set data-folder \"data/alaska\" setup")
        .unwrap();
    assert_eq!(observed(&native, ws, "households-left"), "206");
    let _ = native.dispose(ws);
}

// ---- Fig. 3 -----------------------------------------------------------------------------------

/// What the figure can be read to: four decimals.
const DRAWN: f64 = 0.00015;

/// The vertices of each curve of `corpus/multiplex/alaska/fig3.txt`, by (community, unit,
/// targeting).
fn figure(community: &str, unit: &str, targeting: &str) -> Vec<(f64, f64)> {
    let text = std::fs::read_to_string(
        Path::new(env!("CARGO_MANIFEST_DIR")).join("../../corpus/multiplex/alaska/fig3.txt"),
    )
    .unwrap();
    let head = format!("curve {community} {unit} {targeting}");
    let mut points = Vec::new();
    let mut inside = false;
    for line in text.lines() {
        if line.starts_with("curve ") {
            inside = line.trim() == head;
        } else if inside && !line.starts_with('#') && !line.trim().is_empty() {
            let mut numbers = line.split_whitespace().map(|n| n.parse::<f64>().unwrap());
            points.push((numbers.next().unwrap(), numbers.next().unwrap()));
        }
    }
    assert!(!points.is_empty(), "{head} is not in fig3.txt");
    points
}

/// The points a curve left in the model, [fraction value (sd)].
fn points(bridge: &Bridge, ws: WorkspaceId, global: &str) -> Vec<Vec<f64>> {
    let r = bridge.observe(ws, &[global]).unwrap();
    match r.values.into_iter().next().unwrap() {
        Ok(NlValue::List(items)) => items
            .into_iter()
            .map(|p| match p {
                NlValue::List(xs) => xs
                    .into_iter()
                    .map(|x| match x {
                        NlValue::Number(n) => n,
                        other => panic!("{other:?}"),
                    })
                    .collect(),
                other => panic!("{other:?}"),
            })
            .collect(),
        other => panic!("{global}: {other:?}"),
    }
}

/// The biggest gap between the figure's vertices and our curve, read at the step the vertex's x
/// falls on among `units` steps.
fn worst(theirs: &[(f64, f64)], ours: &[f64], units: usize) -> f64 {
    theirs
        .iter()
        .map(|&(x, y)| {
            let at = ((x * units as f64 + 0.5).floor() as usize).min(ours.len() - 1);
            (ours[at] - y).abs()
        })
        .fold(0.0, f64::max)
}

fn curve_of(
    native: &Bridge,
    ws: WorkspaceId,
    unit: &str,
    targeting: &str,
    cascade: &str,
) -> Vec<Vec<f64>> {
    native
        .command(
            ws,
            &format!(
                "set what-to-remove \"{unit}\" set which-first \"{targeting}\" set cascade-rule \"{cascade}\" run-curve"
            ),
        )
        .unwrap();
    points(
        native,
        ws,
        if targeting == "targeted" {
            "targeted-points"
        } else {
            "random-points"
        },
    )
}

fn column(points: &[Vec<f64>], i: usize) -> Vec<f64> {
    points.iter().map(|p| p[i]).collect()
}

#[test]
fn the_models_targeted_curves_are_the_figures() {
    let Some(data) = data() else {
        eprintln!("LOGOS_ALASKA_DATA is not set: skipped");
        return;
    };
    let dir = tempfile::tempdir().unwrap();
    let model = copy_model(dir.path(), &data);
    let native = logos_native_bridge::start().unwrap();
    let opened = native.open(&model).unwrap();
    assert!(opened.compiled, "{:?}", opened.errors);
    let ws = opened.workspace;
    // The relation curves' tails (the figure's last steps are not the files'), and how many of
    // the first steps are exact.
    let relation_tail = [DRAWN, 0.004, 0.002];
    let exact_steps = [9usize, 6, 5];
    for (place, community) in ["Wainwright", "Kaktovik", "Venetie"]
        .into_iter()
        .enumerate()
    {
        native
            .command(ws, &format!("set community \"{community}\" setup"))
            .unwrap_or_else(|e| panic!("setup of {community}: {e}"));
        for (unit, in_figure) in [("households", "households"), ("species", "resources")] {
            let ours = column(&curve_of(&native, ws, unit, "targeted", "none"), 1);
            let theirs = figure(community, in_figure, "targeted");
            let w = worst(&theirs, &ours, ours.len() - 1);
            assert!(w <= DRAWN, "{community} {unit}: {w}");
        }
        let ours = column(&curve_of(&native, ws, "relations", "targeted", "none"), 1);
        let theirs = figure(community, "relations", "targeted");
        assert!(
            worst(&theirs, &ours, ours.len() - 1) <= relation_tail[place],
            "{community} relations"
        );
        assert!(
            worst(&theirs[..=exact_steps[place]], &ours, ours.len() - 1) <= DRAWN,
            "{community} relations, the first steps"
        );
        // A category's species, by index: Wainwright's marine curve and both of Wainwright's and
        // Kaktovik's riverine curves are the ones that do not fit.
        for category in ["terrestrial", "marine", "riverine"] {
            let ours = column(
                &curve_of(
                    &native,
                    ws,
                    &format!("{category} species"),
                    "targeted",
                    "none",
                ),
                1,
            );
            let theirs: Vec<f64> = figure(community, category, "targeted")
                .iter()
                .map(|p| p.1)
                .collect();
            let fits = ours.len() == theirs.len()
                && ours
                    .iter()
                    .zip(&theirs)
                    .all(|(a, b)| (a - b).abs() <= DRAWN);
            let fit_expected = !matches!(
                (community, category),
                ("Wainwright", "marine") | ("Wainwright", "riverine") | ("Kaktovik", "riverine")
            );
            assert_eq!(
                fits, fit_expected,
                "{community} {category}: {ours:?} {theirs:?}"
            );
        }
    }
    let _ = native.dispose(ws);
}

#[test]
fn the_models_random_curves_are_the_figures_within_what_a_mean_of_runs_allows() {
    let Some(data) = data() else {
        eprintln!("LOGOS_ALASKA_DATA is not set: skipped");
        return;
    };
    let dir = tempfile::tempdir().unwrap();
    let model = copy_model(dir.path(), &data);
    let native = logos_native_bridge::start().unwrap();
    let opened = native.open(&model).unwrap();
    assert!(opened.compiled, "{:?}", opened.errors);
    let ws = opened.workspace;
    for community in ["Wainwright", "Kaktovik", "Venetie"] {
        native
            .command(
                ws,
                &format!(
                    "set community \"{community}\" set curve-runs 100 set curve-steps 20 setup"
                ),
            )
            .unwrap_or_else(|e| panic!("setup of {community}: {e}"));
        // Random households: a straight line under the article's rule.
        let ours = curve_of(&native, ws, "households", "random", "none");
        let theirs = figure(community, "households", "random");
        // Read between our steps: the figure's vertices are not at multiples of 1/20.
        let at = |x: f64| {
            let steps = (ours.len() - 1) as f64;
            let (low, share) = ((x * steps).floor().min(steps - 1.0), x * steps % 1.0);
            let k = low as usize;
            ours[k][1] + (ours[k + 1][1] - ours[k][1]) * if x >= 1.0 { 1.0 } else { share }
        };
        for &(x, y) in &theirs {
            assert!((at(x) - y).abs() < 0.03, "{community} households at {x}");
        }
        for (unit, in_figure) in [("relations", "relations"), ("species", "resources")] {
            let ours = curve_of(&native, ws, unit, "random", "none");
            let theirs = figure(community, in_figure, "random");
            assert_eq!(ours.len(), theirs.len(), "{community} {unit}");
            for (point, (x, y)) in ours.iter().zip(&theirs) {
                let allowed = 0.03 + 2.0 * point[2] / 10.0;
                assert!(
                    (point[1] - y).abs() <= allowed,
                    "{community} {unit} at {x}: {} and {y}",
                    point[1]
                );
            }
        }
    }
    let _ = native.dispose(ws);
}

// ---- The published curve beside the model's ------------------------------------------------------

#[test]
fn the_published_curve_is_drawn_beside_the_models_and_the_gap_is_read() {
    let Some(data) = data() else {
        eprintln!("LOGOS_ALASKA_DATA is not set: skipped");
        return;
    };
    let dir = tempfile::tempdir().unwrap();
    let model = copy_model(dir.path(), &data);
    let native = logos_native_bridge::start().unwrap();
    let opened = native.open(&model).unwrap();
    assert!(opened.compiled, "{:?}", opened.errors);
    let ws = opened.workspace;
    let number = |what: &str| -> f64 { observed(&native, ws, what).parse().unwrap() };
    let text = |what: &str| -> String { observed(&native, ws, what) };
    // Before setup the monitors answer.
    assert_eq!(text("reference-note"), "");
    assert_eq!(number("largest-gap"), 0.0);
    native
        .command(ws, "set community \"Venetie\" setup")
        .unwrap();
    // The published curve is there as soon as the setting is, and the gap waits for the curve.
    assert_eq!(
        text("length baggio-points"),
        figure("Venetie", "households", "targeted")
            .len()
            .to_string()
    );
    assert_eq!(
        text("reference-note"),
        "Baggio et al. 2016, Fig. 3: press run curve to compare"
    );
    // A curve that fits: its gap from the figure is the figure's four decimals.
    native.command(ws, "run-curve").unwrap();
    assert_eq!(text("reference-note"), "Baggio et al. 2016, Fig. 3");
    assert!(
        number("largest-gap").abs() <= DRAWN,
        "{}",
        number("largest-gap")
    );
    assert!(number("final-gap").abs() <= DRAWN);
    assert_eq!(
        text("length gap-points"),
        text("length baggio-points"),
        "a gap at every published vertex"
    );
    // The published curve's own values are the file's: the first is 1.
    assert_eq!(text("first last baggio-points"), "1");
    // A species category (the figure's x axis is that category's species): the published curve is
    // there, the model's own curve is on the same axis, and the gap is read.
    native
        .command(
            ws,
            "set what-to-remove \"marine species\" set which-first \"targeted\" run-curve",
        )
        .unwrap();
    assert!(number("largest-gap").abs() <= DRAWN);
    assert!((number("first last targeted-points") - 1.0).abs() < 1e-9);
    // Relations in Kaktovik: the published curve's last steps are not the files' (under half a
    // percent): the gap shows it and the note says why.
    native
        .command(
            ws,
            "set community \"Kaktovik\" setup set what-to-remove \"relations\" set which-first \"targeted\" run-curve",
        )
        .unwrap();
    assert!(text("reference-note").contains("differ from the files by under half a percent"));
    assert!(number("largest-gap").abs() < 0.005);
    assert!(number("largest-gap").abs() > DRAWN);
    // A curve the files do not give: the published curve is drawn anyway, the gap is large, and
    // the note says it does not fit.
    native
        .command(
            ws,
            "set community \"Wainwright\" setup set what-to-remove \"marine species\" set which-first \"targeted\" run-curve",
        )
        .unwrap();
    assert!(text("reference-note").contains("the files do not give this curve"));
    assert!(
        number("largest-gap").abs() > 0.05,
        "{}",
        number("largest-gap")
    );
    // A setting the article did not run: said so, nothing drawn, no gap.
    native
        .command(
            ws,
            "set cascade-rule \"flow\" set what-to-remove \"relations\" run-curve",
        )
        .unwrap();
    assert!(text("reference-note").starts_with("no published curve for this setting"));
    assert_eq!(text("length baggio-points"), "0");
    assert_eq!(number("largest-gap"), 0.0);
    native
        .command(
            ws,
            "set cascade-rule \"none\" set what-to-remove \"terrestrial species\" set which-first \"random\" run-curve",
        )
        .unwrap();
    assert_eq!(
        text("reference-note"),
        "no published curve for this setting"
    );
    // A random curve: the published mean of 100 realizations, and a gap within what a mean of 100
    // runs of a handful of relations allows (their spread is large: the figure test above allows
    // 0.03 plus two tenths of the spread).
    native
        .command(
            ws,
            "set community \"Venetie\" set curve-runs 100 set curve-steps 20 setup set what-to-remove \"relations\" set which-first \"random\" run-curve",
        )
        .unwrap();
    assert_eq!(text("reference-note"), "Baggio et al. 2016, Fig. 3");
    // A mean of 100 runs over seven relations is noisy (the figure test above allows 0.03 plus
    // two tenths of the spread): the gap is read, and is small beside the curve's drop from 1 to 0.
    assert!(
        number("largest-gap").abs() < 0.1,
        "{}",
        number("largest-gap")
    );
    // The reference off: one line, no gap, and the note says so.
    native
        .command(ws, "set show-baggio? false run-curve")
        .unwrap();
    assert_eq!(text("reference-note"), "reference off");
    assert_eq!(text("length baggio-points"), "0");
    let _ = native.dispose(ws);
}

#[test]
fn the_reference_draws_no_random_number_and_changes_no_curve() {
    let Some(data) = data() else {
        eprintln!("LOGOS_ALASKA_DATA is not set: skipped");
        return;
    };
    let dir_on = tempfile::tempdir().unwrap();
    let dir_off = tempfile::tempdir().unwrap();
    let native = logos_native_bridge::start().unwrap();
    let on = native
        .open(copy_model(dir_on.path(), &data))
        .unwrap()
        .workspace;
    let off = native
        .open(copy_model(dir_off.path(), &data))
        .unwrap()
        .workspace;
    native.command(off, "set show-baggio? false").unwrap();
    for script in [
        "set community \"Venetie\" set curve-runs 20 set curve-steps 10 setup",
        "set what-to-remove \"relations\" set which-first \"targeted\" run-curve",
        "set which-first \"random\" run-curve",
        "set what-to-remove \"households\" set which-first \"random\" run-curve",
        "set which-first \"targeted\" prepare-removals remove-next remove-next",
        "random-seed 3 set decision-backend \"rule\" decide-all",
    ] {
        native.command(on, script).unwrap();
        native.command(off, script).unwrap();
        for what in [
            "targeted-points",
            "random-points",
            "path-points",
            "relative-i",
            "decision-log",
            "(list random 1000000000 random-float 1)",
        ] {
            assert_eq!(
                raw(&native, on, what),
                raw(&native, off, what),
                "{what} after {script}"
            );
        }
    }
    // And the reference was drawn in one and not the other.
    assert_ne!(raw(&native, on, "length baggio-points"), "Number(0.0)");
    assert_eq!(raw(&native, off, "length baggio-points"), "Number(0.0)");
    let _ = native.dispose(on);
    let _ = native.dispose(off);
}
// ---- The plain code and the extension give the same numbers -------------------------------------

/// The same model for the extension: its `mux-` procedures call `multiplex:` (src/multiplex-native.nls).
fn extension_model(dir: &Path, data: &Path) -> PathBuf {
    let model = copy_model(dir, data);
    let plain = "__includes [ \"src/alaska-layers.nls\" \"src/multiplex-import-plain.nls\" \"src/multiplex-plain.nls\" \"src/baggio-curves.nls\" \"src/baggio-reference.nls\" \"src/decisions.nls\" ]";
    let native = "extensions [ multiplex ]\n__includes [ \"src/alaska-layers.nls\" \"src/multiplex-native.nls\" \"src/baggio-curves.nls\" \"src/baggio-reference.nls\" \"src/decisions.nls\" ]";
    let text = std::fs::read_to_string(&model).unwrap();
    assert!(
        text.contains(plain),
        "the model's includes are not what the test swaps"
    );
    std::fs::write(&model, text.replace(plain, native)).unwrap();
    model
}

fn raw(bridge: &Bridge, ws: WorkspaceId, what: &str) -> String {
    let r = bridge.observe(ws, &[what]).unwrap();
    match r.values.into_iter().next().unwrap() {
        Ok(v) => format!("{v:?}"),
        Err(e) => format!("error: {e:?}"),
    }
}

/// What a model holds that its numbers come from, as strings of the bridge's values.
const READS: &[&str] = &[
    "households-left",
    "mux-interconnectedness",
    "relative-i",
    "map [ h -> [ productivity ] of h ] households",
    "map [ h -> [ who ] of h ] most-productive",
    "map [ h -> [ (list (mux-layer-count \"any\") (mux-degree \"out\") (mux-participation \"any\") (mux-strengths \"out\") (mux-strength \"beluga-sharing\" \"in\")) ] of h ] sublist households 0 6",
    "mux-rank-groups \"relation\" \"node-count\"",
    "mux-rank-groups \"resource\" \"node-count\"",
    "mux-rank-groups \"resource\" \"out-strength\"",
    "mux-rank-groups \"relation\" \"degree\"",
    "mux-rank-groups \"relation\" \"layer-count\"",
    "map [ h -> [ who ] of h ] sublist (mux-rank-nodes \"out-strength\") 0 12",
    "map [ h -> [ who ] of h ] sublist (mux-rank-nodes \"participation\") 0 12",
    "map [ h -> [ who ] of h ] sublist (mux-rank-nodes \"degree\") 0 12",
    "path-points",
    "targeted-points",
    "random-points",
    "decision-log",
    "decision-counts",
    "baggio-points",
    "gap-points",
    "reference-note",
    "(list random 1000000000 random-float 1)",
];

fn all_reads(b: &Bridge, ws: WorkspaceId) -> Vec<String> {
    READS.iter().map(|r| raw(b, ws, r)).collect()
}

#[test]
fn decisions_draw_one_random_number_each_and_give_valid_probabilities() {
    let Some(data) = data() else {
        eprintln!("LOGOS_ALASKA_DATA is not set: skipped");
        return;
    };
    let dir = tempfile::tempdir().unwrap();
    let model = copy_model(dir.path(), &data);
    let native = logos_native_bridge::start().unwrap();
    let opened = native.open(&model).unwrap();
    assert!(opened.compiled, "{:?}", opened.errors);
    let ws = opened.workspace;
    native
        .command(ws, "set community \"Venetie\" setup")
        .unwrap();
    // The backend "none" draws nothing and changes nothing.
    let before = raw(&native, ws, "map [ h -> [ productivity ] of h ] households");
    native.command(ws, "random-seed 5 decide-all").unwrap();
    let after_none = raw(&native, ws, "random-float 1");
    native.command(ws, "random-seed 5").unwrap();
    assert_eq!(after_none, raw(&native, ws, "random-float 1"));
    assert_eq!(raw(&native, ws, "decision-log"), "List([])");
    // Every household has valid probabilities (the model refuses any that are not).
    native.command(ws, "set decision-backend \"rule\"").unwrap();
    native
        .command(
            ws,
            "foreach households [ h -> let p option-probabilities h ]",
        )
        .unwrap();
    // One random number for each household that decides, whatever it chooses.
    native.command(ws, "random-seed 5 decide-all").unwrap();
    let decided = raw(&native, ws, "length decision-log");
    let next = raw(&native, ws, "random-float 1");
    native
        .command(
            ws,
            "random-seed 5 repeat length decision-log [ let x random-float 1 ]",
        )
        .unwrap();
    assert_eq!(next, raw(&native, ws, "random-float 1"));
    assert_eq!(decided, "Number(206.0)");
    // Something was chosen besides one option, and the model changed: a rule that always gives
    // the same option would be no illustration.
    let counts = raw(
        &native,
        ws,
        "length remove-duplicates map [ e -> last e ] decision-counts",
    );
    assert_ne!(counts, "Number(1.0)");
    assert_eq!(
        before,
        raw(&native, ws, "map [ h -> [ productivity ] of h ] households")
    );
    let _ = native.dispose(ws);
}

#[test]
#[ignore = "slow (about 20 minutes in a debug build for the setup and removals, hours with the curves); run with --ignored, LOGOS_ALASKA_QUICK=1 leaves the curves out"]
fn the_plain_code_and_the_extension_give_the_same_numbers_on_the_model() {
    let Some(data) = data() else {
        eprintln!("LOGOS_ALASKA_DATA is not set: skipped");
        return;
    };
    let dir_a = tempfile::tempdir().unwrap();
    let dir_b = tempfile::tempdir().unwrap();
    let ext = extension_model(dir_a.path(), &data);
    let plain = copy_model(dir_b.path(), &data);
    let native = logos_native_bridge::start().unwrap();
    let a = native.open(&ext).unwrap();
    assert!(a.compiled, "{:?}", a.errors);
    let b = native.open(&plain).unwrap();
    assert!(b.compiled, "{:?}", b.errors);
    let (wa, wb) = (a.workspace, b.workspace);
    let both = |script: &str| {
        native.command(wa, script).unwrap();
        native.command(wb, script).unwrap();
    };
    let same = |what: &str| {
        let (x, y) = (all_reads(&native, wa), all_reads(&native, wb));
        for (i, (p, q)) in x.iter().zip(&y).enumerate() {
            assert_eq!(q, p, "{what}: {}", READS[i]);
        }
    };
    // The whole grid takes hours in a debug build: LOGOS_ALASKA_QUICK leaves the curves out, and
    // LOGOS_ALASKA_ONLY names the one community to run.
    let curves = std::env::var("LOGOS_ALASKA_QUICK").is_err();
    let only = std::env::var("LOGOS_ALASKA_ONLY").ok();
    for community in ["Wainwright", "Kaktovik", "Venetie"] {
        if only.as_deref().is_some_and(|name| name != community) {
            continue;
        }
        both(&format!(
            "set community \"{community}\" set curve-runs 10 set curve-steps 10 setup"
        ));
        same(&format!("{community}: after setup"));
        // A targeted curve, with the published curve and the gap from it.
        both("set what-to-remove \"relations\" set which-first \"targeted\" run-curve");
        same(&format!("{community}: a curve and its reference"));
        both("set what-to-remove \"households\" set which-first \"targeted\" prepare-removals");
        // Households decide (the rule backend), then the network is set up again.
        both("random-seed 11 set decision-backend \"rule\" decide-all");
        same(&format!("{community}: households decide"));
        both("set decision-backend \"none\" setup");
        // Removals by hand, households targeted, then relations, under each cascade.
        for cascade in ["none", "activity", "flow"] {
            both(&format!(
                "set cascade-rule \"{cascade}\" set what-to-remove \"households\" set which-first \"targeted\" prepare-removals remove-next remove-next remove-next"
            ));
            same(&format!("{community} {cascade}: households by hand"));
            both(
                "set what-to-remove \"relations\" set which-first \"random\" prepare-removals remove-next remove-next",
            );
            same(&format!(
                "{community} {cascade}: relations at random by hand"
            ));
            both(
                "set what-to-remove \"species\" set which-first \"targeted\" prepare-removals remove-next remove-next",
            );
            same(&format!("{community} {cascade}: species by hand"));
            both("setup");
        }
        if !curves {
            continue;
        }
        for cascade in ["none", "activity", "flow"] {
            for unit in [
                "households",
                "relations",
                "species",
                "terrestrial species",
                "marine species",
                "riverine species",
            ] {
                for targeting in ["targeted", "random"] {
                    both(&format!(
                        "set cascade-rule \"{cascade}\" set what-to-remove \"{unit}\" set which-first \"{targeting}\" run-curve"
                    ));
                    same(&format!(
                        "{community} {cascade} {unit} {targeting}: the curve"
                    ));
                }
            }
        }
    }
    let _ = native.dispose(wa);
    let _ = native.dispose(wb);
}

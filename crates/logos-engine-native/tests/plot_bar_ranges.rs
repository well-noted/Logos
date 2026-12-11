//! Auto-plot ranges for a bar pen, as NetLogo 7.0.4 grows them (`src/plots.rs`): a bar's right
//! edge, x plus the pen's interval, counts in the x range; its x for the left; y as for any pen.
//! A line or point pen counts x alone. Recorded from NetLogo 7.0.4 headless as a black box
//! (2026-11-16): a plot of x and y 0 to 10 with auto-plot and one pen, the ranges after each
//! point.

mod common;

use common::with_big_stack;
use logos_engine_native::plots::PenSpec;
use logos_engine_native::{Interface, Model, Plot, Topology, Value};

fn model(mode: i32) -> Model {
    let interface = Interface {
        globals: Vec::new(),
        plots: vec![Plot {
            name: "p".into(),
            x_range: (0.0, 10.0),
            y_range: (0.0, 10.0),
            auto_plot: (true, true),
            pens: vec![(String::new(), String::new())],
            pen_specs: vec![PenSpec {
                name: "default".into(),
                mode,
                ..PenSpec::default()
            }],
            ..Plot::default()
        }],
    };
    let topology = Topology::new((-16, 16), (-16, 16), true, true).unwrap();
    let mut m = Model::new(common::language(), &[""], &interface, topology, 0).unwrap();
    m.run("clear-all set-current-plot \"p\"").unwrap();
    m
}

/// The ranges after each of `commands`, as NetLogo prints them.
fn ranges_after(m: &mut Model, commands: &[String]) -> Vec<String> {
    commands
        .iter()
        .map(|c| {
            m.run(c).unwrap();
            match m.report("(word (list plot-x-min plot-x-max plot-y-min plot-y-max))") {
                Ok(Value::String(s)) => s.to_string(),
                other => panic!("{other:?}"),
            }
        })
        .collect()
}

/// The x of each point of the plot's pen, as `export-world` writes them.
fn bar_xs(m: &mut Model) -> Vec<String> {
    let file = m.world_file();
    let lines: Vec<&str> = file.lines().collect();
    let at = lines
        .iter()
        .position(|l| *l == "\"x\",\"y\",\"color\",\"pen down?\"")
        .expect("the pen's points");
    lines[at + 1..]
        .iter()
        .take_while(|l| !l.is_empty())
        .map(|l| l.split(',').next().unwrap().trim_matches('"').to_owned())
        .collect()
}

fn plots(ys: &[&str]) -> Vec<String> {
    ys.iter().map(|y| format!("plot {y}")).collect()
}

fn plotxys(points: &[(&str, &str)]) -> Vec<String> {
    points
        .iter()
        .map(|(x, y)| format!("plotxy {x} {y}"))
        .collect()
}

#[test]
fn bars_take_their_right_edge_in_the_x_range() {
    with_big_stack(|| {
        // (interval, commands, NetLogo's ranges after each)
        let ten = "[0 10 0 10]";
        let cases: Vec<(&str, Vec<String>, Vec<&str>)> = vec![
            (
                "1",
                plots(&[
                    "0", "1", "2", "3", "4", "5", "6", "7", "8", "9", "10", "11", "12",
                ]),
                [
                    vec![ten; 10],
                    vec!["[0 12 0 10]", "[0 12 0 12]", "[0 14 0 12]"],
                ]
                .concat(),
            ),
            (
                "0.5",
                plots(&["1"; 22]),
                [vec![ten; 20], vec!["[0 12 0 10]"; 2]].concat(),
            ),
            (
                "3",
                plots(&["1", "2", "3", "4", "5"]),
                vec![ten, ten, ten, "[0 12 0 10]", "[0 16 0 10]"],
            ),
            (
                "1",
                plotxys(&[
                    ("9", "1"),
                    ("9.5", "2"),
                    ("10", "3"),
                    ("10.5", "-1"),
                    ("-1", "12"),
                    ("-2.5", "0.5"),
                ]),
                vec![
                    ten,
                    "[0 12 0 10]",
                    "[0 12 0 10]",
                    "[0 12 -2 10]",
                    "[-2 12 -2 12]",
                    "[-4 12 -2 12]",
                ],
            ),
            (
                "2",
                plotxys(&[("8.5", "1"), ("9", "1")]),
                vec!["[0 12 0 10]"; 2],
            ),
            (
                "0.25",
                plotxys(&[("9.8", "1"), ("9.9", "1")]),
                vec!["[0 12 0 10]"; 2],
            ),
            ("1", plotxys(&[("0", "-3")]), vec!["[0 10 -4 10]"]),
            ("1", plotxys(&[("0", "13")]), vec!["[0 10 0 14]"]),
        ];
        for (interval, commands, want) in cases {
            let mut m = model(1);
            m.run(&format!("set-plot-pen-interval {interval}")).unwrap();
            assert_eq!(
                ranges_after(&mut m, &commands),
                want,
                "bars, interval {interval}"
            );
        }
        // Histograms, whose bars stay inside the x range set.
        for (interval, values, want) in [
            ("1", "[ 1 2 3 9.5 ]", "[0 10 0 10]"),
            ("1", "[ 1 2 3 9 9 9 9 9 9 9 9 9 9 9 ]", "[0 10 0 12]"),
            ("3", "[ 1 2 3 9.5 ]", "[0 10 0 10]"),
            (
                "0.5",
                "[ 0 0 0 0 0 0 0 0 0 0 0 0 0 0 0 0 0 0 0 0 0 0 0 ]",
                "[0 10 0 24]",
            ),
        ] {
            let mut m = model(1);
            let commands = [format!(
                "set-plot-x-range 0 10 set-plot-pen-interval {interval} histogram {values}"
            )];
            assert_eq!(
                ranges_after(&mut m, &commands),
                [want],
                "histogram {values}"
            );
        }
        // A histogram's bars by the x range's whole bars, at the range's start plus a whole
        // number of intervals, the last bar's right edge growing the range.
        for (interval, lo, hi, values, want_range, want_bars) in [
            (
                "2.6",
                "0",
                "26",
                "[ 25.5 ]",
                "[0 28 0 10]",
                vec!["23.400000000000002"],
            ),
            ("2.6", "0", "26", "[ 1 ]", "[0 26 0 10]", vec!["0"]),
            ("0.07", "0", "0.7", "[ 0.69 ]", "[0 0.7 0 10]", vec![]),
            ("0.07", "0", "0.7", "[ 0.62 ]", "[0 0.7 0 10]", vec!["0.56"]),
            ("3", "0", "10", "[ 9.5 1 ]", "[0 10 0 10]", vec!["0"]),
            ("4", "2", "10", "[ 9.9 2 ]", "[2 10 0 10]", vec!["2", "6"]),
            // Within 3.2e-15 of the next bar, relative to the count of intervals.
            (
                "0.1",
                "0",
                "2.25",
                "[ 1.499999999999997 ]",
                "[0 2.25 0 10]",
                vec!["1.5"],
            ),
            (
                "0.1",
                "0",
                "2.25",
                "[ 1.49999999999999 ]",
                "[0 2.25 0 10]",
                vec!["1.4000000000000001"],
            ),
            (
                "1",
                "0",
                "10",
                "[ 2.999999999999993 ]",
                "[0 10 0 10]",
                vec!["3"],
            ),
            (
                "1",
                "0",
                "10",
                "[ 2.999999999999986 ]",
                "[0 10 0 10]",
                vec!["2"],
            ),
            (
                "1",
                "0",
                "50",
                "[ 29.999999999999915 ]",
                "[0 50 0 10]",
                vec!["30"],
            ),
            (
                "1",
                "0",
                "50",
                "[ 29.999999999999886 ]",
                "[0 50 0 10]",
                vec!["29"],
            ),
            (
                "1",
                "0",
                "500",
                "[ 299.9999999999991 ]",
                "[0 500 0 10]",
                vec!["300"],
            ),
            (
                "1",
                "0",
                "500",
                "[ 299.99999999999864 ]",
                "[0 500 0 10]",
                vec!["299"],
            ),
        ] {
            let mut m = model(1);
            let commands = [format!(
                "set-plot-x-range {lo} {hi} set-plot-pen-interval {interval} histogram {values}"
            )];
            assert_eq!(
                ranges_after(&mut m, &commands),
                [want_range],
                "histogram {values} by {interval}"
            );
            assert_eq!(
                bar_xs(&mut m),
                want_bars,
                "histogram {values} by {interval}"
            );
        }
        // With the pen up, a point grows nothing; a histogram still grows y.
        for (mode, commands, want) in [
            (0, "plot-pen-up plotxy 15 20", "[0 10 0 10]"),
            (0, "plot-pen-up plotxy -1 -3", "[0 10 0 10]"),
            (
                0,
                "plot-pen-up plotxy 15 20 plot-pen-down plotxy 1 1",
                "[0 10 0 10]",
            ),
            (0, "plot-pen-down plotxy 15 20", "[0 16 0 20]"),
            (1, "plot-pen-up plotxy 15 20", "[0 10 0 10]"),
            (2, "plot-pen-up plotxy 15 20", "[0 10 0 10]"),
            (
                1,
                "plot-pen-up set-plot-x-range 0 10 histogram [ 1 1 1 1 1 1 1 1 1 1 1 1 ]",
                "[0 10 0 12]",
            ),
            (0, "plot-pen-up plot 30", "[0 10 0 10]"),
        ] {
            let mut m = model(mode);
            assert_eq!(
                ranges_after(&mut m, &[commands.to_owned()]),
                [want],
                "{commands}"
            );
        }
        // Lines and points: x alone.
        for mode in [0, 2] {
            let mut m = model(mode);
            assert_eq!(
                ranges_after(&mut m, &plotxys(&[("9", "1"), ("9.5", "1"), ("10", "1")])),
                vec![ten; 3],
                "mode {mode}"
            );
        }
    });
}

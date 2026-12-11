//! A plot the interface gives no pens, as NetLogo 7.0.4 has it (`src/plots.rs`), recorded from
//! NetLogo headless as a black box (2026-11-16): it has no pens and no current pen; `plot` and
//! `plotxy` do nothing, its ranges stay; the other pen commands fail with "Plot 'p' has no
//! pens!"; `create-temporary-plot-pen` makes its one pen, which `clear-plot` takes away again.

mod common;

use common::with_big_stack;
use logos_engine_native::model::{Interface, Plot};
use logos_engine_native::{Model, Topology, Value};

const CODE: &str = "to-report try [ cmds ]
  let r \"ok\"
  carefully [ run cmds ] [ set r error-message ]
  report r
end";

fn model() -> Model {
    let interface = Interface {
        globals: Vec::new(),
        plots: vec![Plot {
            name: "p".into(),
            x_range: (0.0, 10.0),
            y_range: (0.0, 10.0),
            auto_plot: (true, true),
            ..Plot::default()
        }],
    };
    let topology = Topology::new((-16, 16), (-16, 16), true, true).unwrap();
    Model::new(common::language(), &[CODE], &interface, topology, 0).unwrap()
}

fn shown(m: &mut Model, reporter: &str) -> String {
    match m.report(&format!("(word {reporter})")) {
        Ok(Value::String(s)) => s.to_string(),
        other => panic!("{reporter}: {other:?}"),
    }
}

/// The PLOTS section's row of the plot's settings (x min ... number of pens).
fn settings_row(m: &mut Model) -> String {
    let file = m.world_file();
    let lines: Vec<&str> = file.lines().collect();
    let at = lines
        .iter()
        .position(|l| l.starts_with("\"x min\""))
        .expect("the plot's settings");
    lines[at + 1].to_owned()
}

#[test]
fn a_plot_with_no_pens_has_none() {
    with_big_stack(|| {
        let mut m = model();
        m.run("clear-all set-current-plot \"p\"").unwrap();
        assert_eq!(shown(&mut m, "plot-pen-exists? \"default\""), "false");
        assert_eq!(
            settings_row(&mut m),
            r#""0","10","0","10","true","""""","false","0""#
        );
        // NetLogo's answers, in this order.
        let tries = [
            ("set-plot-pen-color red", "Plot 'p' has no pens!"),
            ("set-plot-pen-mode 1", "Plot 'p' has no pens!"),
            ("set-plot-pen-interval 2", "Plot 'p' has no pens!"),
            ("plot-pen-reset", "Plot 'p' has no pens!"),
            ("plot-pen-down", "Plot 'p' has no pens!"),
            ("histogram [ 1 2 3 ]", "Plot 'p' has no pens!"),
            (
                "set-current-plot-pen \"nope\"",
                "There is no pen named \"nope\" in the current plot",
            ),
            ("plot 30", "ok"),
            ("plotxy 40 50", "ok"),
        ];
        for (commands, want) in tries {
            let got = match m.report(&format!("try [ -> {commands} ]")) {
                Ok(Value::String(s)) => s.to_string(),
                other => panic!("{commands}: {other:?}"),
            };
            assert_eq!(got, want, "{commands}");
        }
        // The points went nowhere and the ranges didn't grow.
        assert_eq!(shown(&mut m, "plot-y-max"), "10");
        assert_eq!(shown(&mut m, "plot-x-max"), "10");

        // A temporary pen is the plot's only pen; clear-plot takes it away.
        m.run("create-temporary-plot-pen \"t\"").unwrap();
        assert_eq!(
            shown(
                &mut m,
                "(list plot-pen-exists? \"default\" plot-pen-exists? \"t\")"
            ),
            "[false true]"
        );
        assert_eq!(
            settings_row(&mut m),
            r#""0","10","0","10","true","""t""","false","1""#
        );
        m.run("plot 3 clear-plot").unwrap();
        assert_eq!(
            settings_row(&mut m),
            r#""0","10","0","10","true","""""","false","0""#
        );
    });
}

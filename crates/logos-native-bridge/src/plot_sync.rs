//! The plots as a client is sent them (PROTOCOL.md, `workspace.plots` and `run.plots`): every
//! plot with all its points once, then only what changed. A workspace and a model exported as
//! a web page (`logos-web`) both send them this way, so the two show the same plots.

use logos_engine_native::plots::{Pen, PlotState, Point};
use serde_json::{Value as Json, json};

/// A pen as the protocol writes it, with these points.
pub fn pen_json(pen: &Pen, points: &[Point], reset: bool) -> Json {
    json!({
        "name": pen.name, "color": pen.color, "mode": pen.mode, "interval": pen.interval,
        "hidden": pen.hidden, "inLegend": pen.in_legend, "temporary": pen.temporary,
        "reset": reset,
        "points": points.iter().map(|p| json!([p.x, p.y, p.down, p.color])).collect::<Vec<_>>(),
    })
}

/// What was last sent of a pen: its points' generation and count, and how it looks.
#[derive(Debug, Clone, PartialEq)]
struct SentPen {
    name: String,
    generation: u64,
    points: usize,
    look: (u32, i32, u64, bool),
}

impl SentPen {
    fn look(pen: &Pen) -> (u32, i32, u64, bool) {
        (pen.color, pen.mode, pen.interval.to_bits(), pen.hidden)
    }
}

/// What was last sent of a plot.
#[derive(Debug, Clone, PartialEq)]
struct SentPlot {
    ranges: [u64; 4],
    pens: Vec<SentPen>,
}

impl SentPlot {
    fn of(plot: &PlotState) -> SentPlot {
        SentPlot {
            ranges: [plot.x_min, plot.x_max, plot.y_min, plot.y_max].map(f64::to_bits),
            pens: plot
                .pens
                .iter()
                .map(|p| SentPen {
                    name: p.name.clone(),
                    generation: p.generation,
                    points: p.points.len(),
                    look: SentPen::look(p),
                })
                .collect(),
        }
    }
}

/// What a client has been sent of the plots.
#[derive(Debug, Clone, Default)]
pub struct PlotSync {
    /// What the client has of each plot, once it asked for them.
    sent: Option<Vec<SentPlot>>,
}

impl PlotSync {
    /// Every plot with all its points (`workspace.plots`); from now on [`PlotSync::changes`]
    /// gives what changed.
    pub fn full(&mut self, plots: &[PlotState]) -> Json {
        let out: Vec<Json> = plots
            .iter()
            .map(|p| {
                json!({
                    "name": p.name,
                    "xMin": p.x_min, "xMax": p.x_max, "yMin": p.y_min, "yMax": p.y_max,
                    "autoPlotX": p.auto_x, "autoPlotY": p.auto_y, "legend": p.legend,
                    // As the Java bridge writes them: every pen's points, all of them.
                    "pens": p.pens.iter().map(|pen| pen_json(pen, &pen.points, true))
                        .collect::<Vec<_>>(),
                })
            })
            .collect();
        self.sent = Some(plots.iter().map(SentPlot::of).collect());
        Json::Array(out)
    }

    /// The plots' changes since they were last sent (`run.plots`' `plots`), empty when none
    /// changed or the client hasn't asked for the plots yet.
    pub fn changes(&mut self, plots: &[PlotState]) -> Vec<Json> {
        let Some(sent) = self.sent.as_mut() else {
            return Vec::new();
        };
        let mut changes = Vec::new();
        for (i, plot) in plots.iter().enumerate() {
            let now = SentPlot::of(plot);
            let before = sent.get(i);
            if before == Some(&now) {
                continue;
            }
            let mut pens = Vec::new();
            for pen in &plot.pens {
                let old = before.and_then(|b| b.pens.iter().find(|p| p.name == pen.name));
                match old {
                    Some(o) if o.generation == pen.generation => {
                        if o.points < pen.points.len() || o.look != SentPen::look(pen) {
                            pens.push(pen_json(
                                pen,
                                &pen.points[o.points.min(pen.points.len())..],
                                false,
                            ));
                        }
                    }
                    _ => pens.push(pen_json(pen, &pen.points, true)),
                }
            }
            let removed: Vec<&str> = before
                .map(|b| {
                    b.pens
                        .iter()
                        .filter(|o| !plot.pens.iter().any(|p| p.name == o.name))
                        .map(|o| o.name.as_str())
                        .collect()
                })
                .unwrap_or_default();
            changes.push(json!({
                "name": plot.name,
                "xMin": plot.x_min, "xMax": plot.x_max, "yMin": plot.y_min, "yMax": plot.y_max,
                "pens": pens, "removedPens": removed,
            }));
            if i < sent.len() {
                sent[i] = now;
            }
        }
        changes
    }
}

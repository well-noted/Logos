//! The plot primitives ([`crate::plots`] has the rules).

use crate::code::Node;
use crate::eval::{Env, Error, Exec, Flow, Machine, Result};
use crate::plots::{PlotState, argb};
use crate::value::Value;

use super::Prim;

/// NetLogo's words for a plot command with no plot chosen.
fn no_current_plot() -> Error {
    Error::runtime(
        "There is no current plot. Please select a current plot using the set-current-plot command.",
    )
}

fn plot_error(message: String) -> Error {
    Error::runtime(message)
}

impl Machine<'_> {
    /// The current plot.
    pub(crate) fn current_plot(&self) -> Result<&PlotState> {
        self.io
            .current_plot
            .and_then(|i| self.io.plots.get(i))
            .ok_or_else(no_current_plot)
    }

    fn current_plot_mut(&mut self) -> Result<&mut PlotState> {
        let i = self.io.current_plot;
        i.and_then(|i| self.io.plots.get_mut(i))
            .ok_or_else(no_current_plot)
    }

    /// The ARGB of a color argument: a color number or a list of red, green, blue (and alpha).
    fn plot_color(&mut self, prim: Prim, value: Value) -> Result<u32> {
        match &value {
            Value::Number(n) => {
                let [r, g, b] = crate::color::rgb(*n);
                Ok(argb([r, g, b, 255]))
            }
            Value::List(items) if items.len() == 3 || items.len() == 4 => {
                let channel = |i: usize| match items.get(i) {
                    Some(Value::Number(n)) => n.clamp(0.0, 255.0) as u8,
                    _ => 255,
                };
                Ok(argb([channel(0), channel(1), channel(2), channel(3)]))
            }
            _ => Err(self.type_error(prim, "a number or list", &value)),
        }
    }

    pub(crate) fn exec_plot(&mut self, prim: Prim, args: &[Node], env: Env) -> Exec {
        match prim {
            Prim::PlotPoint => {
                let y = self.number_arg(prim, args, 0, env)?;
                self.current_plot_mut()?.plot(y).map_err(plot_error)?;
            }
            Prim::PlotXY => {
                let x = self.number_arg(prim, args, 0, env)?;
                let y = self.number_arg(prim, args, 1, env)?;
                self.current_plot_mut()?.plotxy(x, y).map_err(plot_error)?;
            }
            Prim::ClearPlot => self.current_plot_mut()?.clear(),
            Prim::ClearAllPlots => {
                for p in &mut self.io.plots {
                    p.clear();
                }
            }
            Prim::SetCurrentPlotPen => {
                let name = self.string_arg(prim, args, 0, env)?;
                self.current_plot_mut()?
                    .set_current_pen(&name)
                    .map_err(plot_error)?;
            }
            Prim::PlotPenReset => self.current_plot_mut()?.pen().map_err(plot_error)?.reset(),
            Prim::PlotPenUp | Prim::PlotPenDown => {
                self.current_plot_mut()?.pen().map_err(plot_error)?.down =
                    prim == Prim::PlotPenDown;
            }
            Prim::SetPlotPenColor => {
                let value = self.arg(args, 0, env)?;
                let color = self.plot_color(prim, value)?;
                self.current_plot_mut()?.pen().map_err(plot_error)?.color = color;
            }
            Prim::SetPlotBackgroundColor => {
                let value = self.arg(args, 0, env)?;
                let color = self.plot_color(prim, value)?;
                self.current_plot_mut()?.background = color;
            }
            Prim::SetPlotPenMode => {
                let mode = self.number_arg(prim, args, 0, env)?;
                if !(0.0..=2.0).contains(&mode) {
                    return Err(Error::runtime(format!(
                        "{} is not a valid plot pen mode (valid modes are 0, 1, and 2)",
                        crate::dump::number(mode)
                    )));
                }
                self.current_plot_mut()?.pen().map_err(plot_error)?.mode = mode as i32;
            }
            Prim::SetPlotPenInterval => {
                let interval = self.number_arg(prim, args, 0, env)?;
                self.current_plot_mut()?.pen().map_err(plot_error)?.interval = interval;
            }
            Prim::SetPlotXRange | Prim::SetPlotYRange => {
                let min = self.number_arg(prim, args, 0, env)?;
                let max = self.number_arg(prim, args, 1, env)?;
                self.current_plot_mut()?
                    .set_range(prim == Prim::SetPlotXRange, min, max)
                    .map_err(plot_error)?;
            }
            Prim::SetHistogramNumBars => {
                let bars = self.number_arg(prim, args, 0, env)?;
                if bars < 1.0 {
                    return Err(Error::runtime(
                        "You cannot make a histogram with fewer than one bar.",
                    ));
                }
                let plot = self.current_plot_mut()?;
                let interval = (plot.x_max - plot.x_min) / bars.floor();
                plot.pen().map_err(plot_error)?.interval = interval;
            }
            Prim::Histogram => {
                let values: Vec<f64> = self
                    .list_arg(prim, args, 0, env)?
                    .iter()
                    .filter_map(|v| match v {
                        Value::Number(n) => Some(*n),
                        _ => None,
                    })
                    .collect();
                self.current_plot_mut()?
                    .histogram(&values)
                    .map_err(plot_error)?;
            }
            Prim::AutoPlotOn | Prim::AutoPlotOff => {
                let on = prim == Prim::AutoPlotOn;
                let plot = self.current_plot_mut()?;
                (plot.auto_x, plot.auto_y) = (on, on);
            }
            Prim::AutoPlotXOn | Prim::AutoPlotXOff => {
                self.current_plot_mut()?.auto_x = prim == Prim::AutoPlotXOn;
            }
            Prim::AutoPlotYOn | Prim::AutoPlotYOff => {
                self.current_plot_mut()?.auto_y = prim == Prim::AutoPlotYOn;
            }
            Prim::CreateTemporaryPlotPen => {
                let name = self.string_arg(prim, args, 0, env)?;
                self.current_plot_mut()?.create_temporary_pen(&name);
            }
            _ => unreachable!("{prim:?} is not a plot command"),
        }
        Ok(Flow::Next)
    }

    pub(crate) fn eval_plot(&mut self, prim: Prim, args: &[Node], env: Env) -> Result<Value> {
        Ok(match prim {
            Prim::PlotPenExists => {
                let name = self.string_arg(prim, args, 0, env)?;
                Value::Boolean(self.current_plot()?.pen_index(&name).is_some())
            }
            Prim::AutoPlot => {
                let p = self.current_plot()?;
                Value::Boolean(p.auto_x && p.auto_y)
            }
            Prim::AutoPlotX => Value::Boolean(self.current_plot()?.auto_x),
            Prim::AutoPlotY => Value::Boolean(self.current_plot()?.auto_y),
            _ => unreachable!("{prim:?} is not a plot reporter"),
        })
    }
}

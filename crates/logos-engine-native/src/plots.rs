//! Plots as NetLogo keeps them: each plot's ranges and auto-plot settings, its pens, and the
//! points they have drawn. The rules are the NetLogo Dictionary's (`plot`, `plotxy`,
//! `histogram`, `clear-plot`, `create-temporary-plot-pen` and the rest), and where it says
//! nothing, NetLogo 7.0.4's behavior, recorded (`crates/logos-native-bridge/tests/plots.rs`):
//!
//! - A point past a range that auto-plots grows it: the far end moves to the near end plus the
//!   distance to the point, rounded up to a whole number of steps of 2 × 10^(n − 1), where n
//!   is the power of ten of that distance (from [0, 10], 15 makes [0, 16] and 130 makes
//!   [0, 140]; -3 makes [-4, 10]). Checked on 30 points.
//! - `plot` draws its first point at x 0 and each next one an interval further on; `plotxy`
//!   moves the pen, and the next `plot` goes an interval past it. A point drawn with the pen up
//!   is kept, marked up. Each point keeps the pen's color at the time.
//! - `histogram` takes the points off the pen, counts the numbers in each interval from the
//!   plot's x minimum up to (not including) its maximum, and draws a bar for each count that
//!   isn't 0; the y range grows to the highest count as for any point.
//! - Plot and pen names are found without regard to case. When a model opens, its last plot is
//!   the current one.

use crate::dump::java_double;

/// A pen's bar mode (`set-plot-pen-mode 1`); 0 draws lines and 2 points.
const BAR: i32 = 1;

/// A pen as the interface defines it.
#[derive(Debug, Clone, PartialEq)]
pub struct PenSpec {
    pub name: String,
    /// ARGB, as the model file stores it.
    pub color: u32,
    /// 0 line, 1 bar, 2 point.
    pub mode: i32,
    pub interval: f64,
    pub in_legend: bool,
}

impl Default for PenSpec {
    fn default() -> PenSpec {
        PenSpec {
            name: "default".into(),
            color: 0xFF00_0000,
            mode: 0,
            interval: 1.0,
            in_legend: true,
        }
    }
}

/// A point a pen drew.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Point {
    pub x: f64,
    pub y: f64,
    pub down: bool,
    /// ARGB.
    pub color: u32,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Pen {
    pub name: String,
    pub color: u32,
    pub mode: i32,
    pub interval: f64,
    pub down: bool,
    pub hidden: bool,
    pub in_legend: bool,
    pub temporary: bool,
    pub points: Vec<Point>,
    /// Counts the times the pen's points were taken away (a reset, `clear-plot`,
    /// `histogram`), so a host that sends only new points knows to send them all again.
    pub generation: u64,
    /// The pen's x: where its last point went, 0 after a reset. `plot` goes an interval past
    /// it once the pen has points, and plots at it before that.
    x: f64,
    /// The interface's settings, for a pen that has them; a reset goes back to them.
    spec: Option<PenSpec>,
}

impl Pen {
    fn new(spec: Option<PenSpec>, temporary: bool) -> Pen {
        let s = spec.clone().unwrap_or_default();
        Pen {
            name: s.name,
            color: s.color,
            mode: s.mode,
            interval: s.interval,
            down: true,
            hidden: false,
            in_legend: s.in_legend,
            temporary,
            points: Vec::new(),
            generation: 0,
            x: 0.0,
            spec,
        }
    }

    /// The pen's x, which a world file writes: where its last point went.
    pub fn x(&self) -> f64 {
        self.x
    }

    /// Sets the pen's x, as a world file gives it (`import-world`).
    pub fn set_x(&mut self, x: f64) {
        self.x = x;
    }

    /// `plot-pen-reset`: no points, the pen down at the start, and a pen from the interface
    /// back to its settings.
    pub fn reset(&mut self) {
        if let Some(s) = &self.spec {
            self.color = s.color;
            self.mode = s.mode;
            self.interval = s.interval;
        }
        self.points.clear();
        self.x = 0.0;
        self.down = true;
        self.generation += 1;
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct PlotState {
    pub name: String,
    pub x_min: f64,
    pub x_max: f64,
    pub y_min: f64,
    pub y_max: f64,
    pub auto_x: bool,
    pub auto_y: bool,
    pub legend: bool,
    /// The plot's background (`set-plot-background-color`), as ARGB.
    pub background: u32,
    pub pens: Vec<Pen>,
    pub current_pen: Option<usize>,
    /// The interface's ranges and auto-plot settings, which `clear-plot` goes back to.
    defaults: (f64, f64, f64, f64, bool, bool),
}

/// The new ends of a range [`min`, `max`] that grows to take `v` (the module's rule): the end
/// moves out from the other end by the distance rounded up to a step of 2 times a power of ten
/// (a tenth of the distance's order of magnitude), and the new end is then rounded to 4
/// significant digits, half up, from its shortest text (`java_double`), as NetLogo 7.0.4's
/// growth gives 1.2 for 0 + 6 × 0.2 and -14000 for 1 - 14000 (690 cases recorded from NetLogo
/// as a black box: `plots_grown_netlogo.txt`).
pub fn grown(min: f64, max: f64, v: f64) -> (f64, f64) {
    let step_for = |distance: f64| 2.0 * 10f64.powf(distance.log10().floor() - 1.0);
    if v > max {
        let d = v - min;
        let step = step_for(d);
        (min, four_digits(min + (d / step).ceil() * step))
    } else if v < min {
        let d = max - v;
        let step = step_for(d);
        (four_digits(max - (d / step).ceil() * step), max)
    } else {
        (min, max)
    }
}

/// `x` rounded to 4 significant digits, half away from zero, from its shortest text.
fn four_digits(x: f64) -> f64 {
    if x == 0.0 || !x.is_finite() {
        return x;
    }
    let text = java_double(x);
    let (negative, text) = match text.strip_prefix('-') {
        Some(rest) => (true, rest),
        None => (false, text.as_str()),
    };
    let (mantissa, exp) = match text.split_once('E') {
        Some((m, e)) => (m, e.parse::<i32>().expect("an exponent")),
        None => (text, 0),
    };
    let (whole, fraction) = mantissa.split_once('.').unwrap_or((mantissa, ""));
    let digits: String = format!("{whole}{fraction}");
    // The value is 0.d1d2d3... times 10 to `point`, d1 the first digit that isn't 0.
    let lead = digits.bytes().take_while(|b| *b == b'0').count();
    let digits = &digits[lead..];
    let point = exp + whole.len() as i32 - lead as i32;
    if digits.len() <= 4 {
        return x;
    }
    let mut kept: u64 = digits[..4].parse().expect("digits");
    if digits.as_bytes()[4] >= b'5' {
        kept += 1;
    }
    let rounded: f64 = format!("{kept}e{}", point - 4).parse().expect("a number");
    if negative { -rounded } else { rounded }
}

impl PlotState {
    /// A plot as the interface defines it: ranges, auto-plot, legend and pens. A plot the
    /// interface gives no pens has none (NetLogo 7.0.4, measured: no "default" pen, and the
    /// first temporary pen is its only one).
    pub fn new(plot: &crate::model::Plot) -> PlotState {
        let pens: Vec<Pen> = (0..plot.pens.len().max(plot.pen_specs.len()))
            .map(|i| {
                Pen::new(
                    Some(plot.pen_specs.get(i).cloned().unwrap_or_default()),
                    false,
                )
            })
            .collect();
        let (x, y, (ax, ay)) = (plot.x_range, plot.y_range, plot.auto_plot);
        PlotState {
            name: plot.name.clone(),
            x_min: x.0,
            x_max: x.1,
            y_min: y.0,
            y_max: y.1,
            auto_x: ax,
            auto_y: ay,
            legend: plot.legend,
            background: 0xFFFF_FFFF,
            current_pen: (!pens.is_empty()).then_some(0),
            pens,
            defaults: (x.0, x.1, y.0, y.1, ax, ay),
        }
    }

    /// `clear-plot`: the interface's ranges and settings, the temporary pens gone, the others
    /// reset, and the first pen current.
    pub fn clear(&mut self) {
        let (x0, x1, y0, y1, ax, ay) = self.defaults;
        (self.x_min, self.x_max, self.y_min, self.y_max) = (x0, x1, y0, y1);
        (self.auto_x, self.auto_y) = (ax, ay);
        self.pens.retain(|p| !p.temporary);
        for p in &mut self.pens {
            p.reset();
            p.hidden = false;
        }
        self.current_pen = (!self.pens.is_empty()).then_some(0);
    }

    pub fn pen_index(&self, name: &str) -> Option<usize> {
        self.pens
            .iter()
            .position(|p| p.name.eq_ignore_ascii_case(name))
    }

    /// The current pen. A plot with no pens has NetLogo 7.0.4's error.
    pub fn pen(&mut self) -> Result<&mut Pen, String> {
        if self.pens.is_empty() {
            return Err(format!("Plot '{}' has no pens!", self.name));
        }
        let i = self
            .current_pen
            .filter(|i| *i < self.pens.len())
            .ok_or_else(|| "There is no current plot pen.".to_owned())?;
        Ok(&mut self.pens[i])
    }

    pub fn set_current_pen(&mut self, name: &str) -> Result<(), String> {
        let i = self
            .pen_index(name)
            .ok_or_else(|| format!("There is no pen named \"{name}\" in the current plot"))?;
        self.current_pen = Some(i);
        Ok(())
    }

    /// `create-temporary-plot-pen`: a new pen, down, in line mode, black, with an interval of
    /// 1, made current; a pen of that name already there is made current instead.
    pub fn create_temporary_pen(&mut self, name: &str) {
        let i = match self.pen_index(name) {
            Some(i) => i,
            None => {
                let mut pen = Pen::new(None, true);
                pen.name = name.to_owned();
                self.pens.push(pen);
                self.pens.len() - 1
            }
        };
        self.current_pen = Some(i);
    }

    /// Grows the ranges to take a point at (`x`, `y`) whose right edge is at `right`: `x` but
    /// for a bar, whose right edge is `x` plus the pen's interval.
    fn grow(&mut self, x: f64, right: f64, y: f64) {
        if self.auto_x && x.is_finite() {
            (self.x_min, self.x_max) = grown(self.x_min, self.x_max, x);
        }
        if self.auto_x && right.is_finite() && right > x {
            (self.x_min, self.x_max) = grown(self.x_min, self.x_max, right);
        }
        if self.auto_y && y.is_finite() {
            (self.y_min, self.y_max) = grown(self.y_min, self.y_max, y);
        }
    }

    /// `plotxy`: a point at (`x`, `y`) with the current pen.
    /// On a plot with no pens it does nothing, the ranges too (NetLogo 7.0.4, measured; its
    /// other pen commands give the error of [`PlotState::pen`]).
    pub fn plotxy(&mut self, x: f64, y: f64) -> Result<(), String> {
        if self.pens.is_empty() {
            return Ok(());
        }
        let pen = self.pen()?;
        let point = Point {
            x,
            y,
            down: pen.down,
            color: pen.color,
        };
        pen.points.push(point);
        pen.x = x;
        // A bar's right edge counts in the x range, a line's or point's x alone (NetLogo
        // 7.0.4, measured: a bar at 10 with an interval of 1 grows 0 to 10 into 0 to 12).
        let right = if pen.mode == BAR { x + pen.interval } else { x };
        // A point plotted with the pen up doesn't grow the ranges (NetLogo 7.0.4, measured;
        // Robby the Robot moves its pen to -1 that way).
        if pen.down {
            self.grow(x, right, y);
        }
        Ok(())
    }

    /// `plot`: a point at the next x of the current pen.
    pub fn plot(&mut self, y: f64) -> Result<(), String> {
        if self.pens.is_empty() {
            return Ok(());
        }
        let pen = self.pen()?;
        let x = if pen.points.is_empty() {
            pen.x
        } else {
            pen.x + pen.interval
        };
        self.plotxy(x, y)
    }

    /// `histogram`: the bars of how many of `values` fall in each interval of the x range.
    pub fn histogram(&mut self, values: &[f64]) -> Result<(), String> {
        let (x_min, x_max) = (self.x_min, self.x_max);
        let pen = self.pen()?;
        let interval = pen.interval;
        pen.points.clear();
        pen.x = 0.0;
        pen.generation += 1;
        if interval <= 0.0 {
            return Ok(());
        }
        // As many whole bars as the x range holds (NetLogo 7.0.4, measured: 0 to 10 by 3 has 3
        // bars and drops 9.5; 0 to 0.7 by 0.07, which comes to 9.999999999999998, has 9).
        let bins = ((x_max - x_min) / interval).floor().max(0.0) as usize;
        let mut counts = vec![0u64; bins];
        for v in values {
            if *v >= x_min && *v < x_max {
                // A value a hair under a bar's edge, within 3.2e-15 of it relative to the
                // count of intervals, falls in the next bar (NetLogo 7.0.4, measured: with an
                // interval of 1, 3 - 7.1e-15 is in the bar at 3 and 3 - 1.4e-14 in the bar
                // at 2; 30 - 8.5e-14 at 30; Food Reward Learning's 1.499999999999997 by 0.1
                // at 1.5).
                let q = (v - x_min) / interval;
                let i = (q + q * crate::world::INFINITESIMAL).floor() as usize;
                if let Some(c) = counts.get_mut(i) {
                    *c += 1;
                }
            }
        }
        for (i, c) in counts.into_iter().enumerate() {
            if c > 0 {
                let x = x_min + i as f64 * interval;
                let pen = self.pen()?;
                let point = Point {
                    x,
                    y: c as f64,
                    down: pen.down,
                    color: pen.color,
                };
                pen.points.push(point);
                pen.x = x;
                // Each bar's right edge counts in the x range, as for a bar pen: in doubles
                // 9 × 2.6 + 2.6 is past 26, and a histogram over 0 to 26 by 2.6 with a bar at
                // its end grows to 0 to 28 (NetLogo 7.0.4, measured; Sugarscape).
                if self.auto_x && x + interval > self.x_max {
                    (self.x_min, self.x_max) = grown(self.x_min, self.x_max, x + interval);
                }
                if self.auto_y {
                    (self.y_min, self.y_max) = grown(self.y_min, self.y_max, c as f64);
                }
            }
        }
        Ok(())
    }

    /// `set-plot-x-range` and `set-plot-y-range`.
    pub fn set_range(&mut self, x: bool, min: f64, max: f64) -> Result<(), String> {
        if min >= max {
            return Err(format!(
                "the minimum must be less than the maximum, but {} is greater than or equal to {}",
                java_double(min),
                java_double(max)
            ));
        }
        if x {
            (self.x_min, self.x_max) = (min, max);
        } else {
            (self.y_min, self.y_max) = (min, max);
        }
        Ok(())
    }
}

/// The ARGB of a color as plot pens take it: a color number or a list of red, green, blue
/// (and alpha).
pub fn argb(rgba: [u8; 4]) -> u32 {
    (u32::from(rgba[3]) << 24)
        | (u32::from(rgba[0]) << 16)
        | (u32::from(rgba[1]) << 8)
        | u32::from(rgba[2])
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ranges_grow_as_netlogo_grows_them() {
        for (v, want) in [
            (10.5, (0.0, 12.0)),
            (15.0, (0.0, 16.0)),
            (20.0, (0.0, 20.0)),
            (130.0, (0.0, 140.0)),
            (12345.678, (0.0, 14000.0)),
            (-0.5, (-2.0, 10.0)),
            (-3.0, (-4.0, 10.0)),
            (-100.0, (-110.0, 10.0)),
        ] {
            assert_eq!(grown(0.0, 10.0, v), want, "{v}");
        }
        assert_eq!(grown(-5.0, 5.0, 7.0), (-5.0, 7.0));
        assert_eq!(grown(2.0, 3.0, 3.5), (2.0, 3.6));
        assert_eq!(grown(0.0, 0.1, 0.15), (0.0, 0.16));
        assert_eq!(grown(0.0, 1000.0, 1001.0), (0.0, 1200.0));
    }

    /// Every case recorded from NetLogo 7.0.4, in both axes.
    #[test]
    fn ranges_grow_to_netlogos_numbers() {
        let mut n = 0;
        for line in include_str!("plots_grown_netlogo.txt").lines() {
            if line.starts_with('#') {
                continue;
            }
            let f: Vec<&str> = line.split(' ').collect();
            let num = |i: usize| f[i].parse::<f64>().unwrap();
            assert_eq!(grown(num(1), num(2), num(3)), (num(4), num(5)), "{line}");
            n += 1;
        }
        assert_eq!(n, 690);
        assert_eq!(four_digits(1.2000000000000002), 1.2);
        assert_eq!(four_digits(-13999.0), -14000.0);
        assert_eq!(four_digits(1200.5), 1201.0);
        assert_eq!(four_digits(0.000123456), 0.0001235);
    }
}

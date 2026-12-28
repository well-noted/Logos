//! Radiocarbon calibration and its sum (docs/archaeology-sum-calibration.md).
//!
//! A radiocarbon age `t +- s` (years BP) is turned into a probability for each calendar year
//! by the calibration curve `mu(theta) +- sigma_c(theta)` (the radiocarbon age of that
//! calendar year and its uncertainty): `p(theta)` is proportional to
//! `exp(-(t - mu)^2 / (2 (s^2 + sigma_c^2))) / sqrt(s^2 + sigma_c^2)`, the normal likelihood
//! with the two uncertainties added in quadrature (Stuiver and Reimer 1993, *Radiocarbon*
//! 35(1); Bronk Ramsey 2009, "Bayesian analysis of radiocarbon dates", *Radiocarbon* 51(1)).
//! The sum of the calibrated densities of many dates is the summed probability distribution
//! used as a proxy for activity through time (Rick 1987, *American Antiquity* 52(1); Williams
//! 2012, *Journal of Archaeological Science* 39(3)).
//!
//! The curve is data, not code: IntCal20 (Reimer et al. 2020, *Radiocarbon* 62(4)), SHCal20 or
//! Marine20 as the user supplies them, or any table. The curve between its rows is read by
//! linear interpolation. Nothing here draws a random number, and the exponentials are fdlibm's,
//! so the same inputs give the same bits on every platform.

use logos_landscape::strict;

/// One row of a calibration curve.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct CurvePoint {
    /// Calendar age, years BP.
    pub cal_bp: f64,
    /// The radiocarbon age of that calendar year, years BP.
    pub c14_bp: f64,
    /// Its uncertainty (one standard deviation).
    pub sigma: f64,
}

/// A radiocarbon determination: age BP and one standard deviation.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct RadiocarbonDate {
    pub c14_bp: f64,
    pub error: f64,
}

/// A calibration curve: rows in order of calendar age.
#[derive(Debug, Clone, PartialEq)]
pub struct Curve {
    points: Vec<CurvePoint>,
}

impl Curve {
    /// A curve from its rows, which are sorted by calendar age. At least two rows with
    /// distinct calendar ages, all numbers finite, uncertainties not negative.
    pub fn new(mut points: Vec<CurvePoint>) -> Result<Curve, String> {
        if points.len() < 2 {
            return Err("a calibration curve needs at least two rows".into());
        }
        if points.iter().any(|p| {
            !(p.cal_bp.is_finite() && p.c14_bp.is_finite() && p.sigma.is_finite()) || p.sigma < 0.0
        }) {
            return Err(
                "every row of the curve needs finite numbers and a sigma of 0 or more".into(),
            );
        }
        points.sort_by(|a, b| a.cal_bp.total_cmp(&b.cal_bp));
        if points.windows(2).any(|w| w[0].cal_bp == w[1].cal_bp) {
            return Err("two rows of the curve have the same calendar age".into());
        }
        Ok(Curve { points })
    }

    /// Reads the text of a curve file: the rows of `cal BP, 14C BP, sigma` (more columns are
    /// ignored), separated by commas, tabs or spaces, with lines that start with `#` or do not
    /// begin with a number skipped. That is the layout of the IntCal `.14c` files.
    pub fn parse(text: &str) -> Result<Curve, String> {
        let mut points = Vec::new();
        for line in text.lines() {
            let line = line.trim();
            if line.is_empty() || line.starts_with('#') {
                continue;
            }
            let fields: Vec<&str> = line
                .split(|c: char| c == ',' || c == '\t' || c.is_whitespace())
                .filter(|f| !f.is_empty())
                .collect();
            let numbers: Vec<f64> = fields.iter().map_while(|f| f.parse().ok()).collect();
            if numbers.len() >= 3 {
                points.push(CurvePoint {
                    cal_bp: numbers[0],
                    c14_bp: numbers[1],
                    sigma: numbers[2],
                });
            }
        }
        Curve::new(points)
    }

    pub fn len(&self) -> usize {
        self.points.len()
    }

    pub fn is_empty(&self) -> bool {
        self.points.is_empty()
    }

    /// The curve's age range, `(youngest, oldest)` calendar age.
    pub fn span(&self) -> (f64, f64) {
        (
            self.points[0].cal_bp,
            self.points[self.points.len() - 1].cal_bp,
        )
    }

    /// `(c14 age, sigma)` at calendar age `cal_bp`, by linear interpolation; `None` outside
    /// the curve.
    pub fn at(&self, cal_bp: f64) -> Option<(f64, f64)> {
        let (lo, hi) = self.span();
        if !(lo..=hi).contains(&cal_bp) {
            return None;
        }
        let i = self.points.partition_point(|p| p.cal_bp <= cal_bp);
        if i == 0 {
            return Some((self.points[0].c14_bp, self.points[0].sigma));
        }
        if i >= self.points.len() {
            let p = self.points[self.points.len() - 1];
            return Some((p.c14_bp, p.sigma));
        }
        let (a, b) = (self.points[i - 1], self.points[i]);
        let t = (cal_bp - a.cal_bp) / (b.cal_bp - a.cal_bp);
        Some((
            a.c14_bp + t * (b.c14_bp - a.c14_bp),
            a.sigma + t * (b.sigma - a.sigma),
        ))
    }
}

/// The calendar years a result is given for: `from`, `from + step`, ... up to `to`.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Grid {
    pub from: f64,
    pub to: f64,
    pub step: f64,
}

impl Grid {
    fn check(&self) -> Result<usize, String> {
        if !(self.from.is_finite() && self.to.is_finite() && self.step.is_finite())
            || self.step <= 0.0
            || self.to < self.from
        {
            return Err("the grid needs from <= to and a step above 0".into());
        }
        let n = ((self.to - self.from) / self.step + 1e-9).floor() as usize + 1;
        if n > 5_000_000 {
            return Err("the grid has more than 5 million years' steps; use a larger step".into());
        }
        Ok(n)
    }

    /// The calendar ages of the grid.
    pub fn years(&self) -> Result<Vec<f64>, String> {
        let n = self.check()?;
        Ok((0..n).map(|i| self.from + i as f64 * self.step).collect())
    }
}

/// The calibrated density of one date on `grid`, in probability per year: it sums, times the
/// step, to 1 over the years the curve covers. Years outside the curve have probability 0; a
/// date whose density lies wholly outside the grid or the curve is an error.
pub fn calibrate(curve: &Curve, date: RadiocarbonDate, grid: Grid) -> Result<Vec<f64>, String> {
    if !(date.c14_bp.is_finite() && date.error.is_finite()) || date.error <= 0.0 {
        return Err("a radiocarbon date needs a finite age and an error above 0".into());
    }
    let years = grid.years()?;
    let mut density: Vec<f64> = years
        .iter()
        .map(|&y| match curve.at(y) {
            Some((mu, sigma_c)) => {
                let var = date.error * date.error + sigma_c * sigma_c;
                let z = date.c14_bp - mu;
                strict::exp(-z * z / (2.0 * var)) / var.sqrt()
            }
            None => 0.0,
        })
        .collect();
    let total: f64 = density.iter().sum::<f64>() * grid.step;
    if !(total > 0.0 && total.is_finite()) {
        return Err(format!(
            "the date {} +- {} BP has no probability on the curve between {} and {} BP",
            date.c14_bp, date.error, grid.from, grid.to
        ));
    }
    for d in &mut density {
        *d /= total;
    }
    Ok(density)
}

/// The sum of the calibrated densities of `dates`, per year: each date adds one unit of
/// probability, so the sum integrates to the number of dates. With `normalize` it is divided
/// by that number and integrates to 1.
pub fn sum_calibrated(
    curve: &Curve,
    dates: &[RadiocarbonDate],
    grid: Grid,
    normalize: bool,
) -> Result<Vec<f64>, String> {
    if dates.is_empty() {
        return Err("give at least one date".into());
    }
    let n = grid.check()?;
    let mut sum = vec![0.0; n];
    for (i, &date) in dates.iter().enumerate() {
        let d = calibrate(curve, date, grid).map_err(|e| format!("date {}: {e}", i + 1))?;
        for (s, v) in sum.iter_mut().zip(d) {
            *s += v;
        }
    }
    if normalize {
        let k = dates.len() as f64;
        for s in &mut sum {
            *s /= k;
        }
    }
    Ok(sum)
}

/// The shortest ranges that hold `probability` of a density on `grid` (a highest posterior
/// density region), as `(from, to)` pairs in calendar years, oldest last.
pub fn hpd_ranges(
    density: &[f64],
    grid: Grid,
    probability: f64,
) -> Result<Vec<(f64, f64)>, String> {
    if !(probability > 0.0 && probability <= 1.0) {
        return Err("the probability must be above 0 and at most 1".into());
    }
    let years = grid.years()?;
    if years.len() != density.len() {
        return Err("the density does not fit the grid".into());
    }
    let mut order: Vec<usize> = (0..density.len()).collect();
    order.sort_by(|&a, &b| density[b].total_cmp(&density[a]).then(a.cmp(&b)));
    let mut inside = vec![false; density.len()];
    let mut mass = 0.0;
    for &i in &order {
        if mass >= probability - 1e-12 {
            break;
        }
        inside[i] = true;
        mass += density[i] * grid.step;
    }
    let mut ranges = Vec::new();
    let mut start: Option<usize> = None;
    for i in 0..=inside.len() {
        let on = i < inside.len() && inside[i];
        match (on, start) {
            (true, None) => start = Some(i),
            (false, Some(s)) => {
                ranges.push((years[s], years[i - 1]));
                start = None;
            }
            _ => {}
        }
    }
    Ok(ranges)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A curve on which the radiocarbon age is the calendar age, with no uncertainty of its
    /// own: the calibrated density of a date is then the normal density of the date itself.
    fn identity_curve() -> Curve {
        Curve::new(
            (0..=100)
                .map(|i| CurvePoint {
                    cal_bp: 2000.0 + 50.0 * i as f64,
                    c14_bp: 2000.0 + 50.0 * i as f64,
                    sigma: 0.0,
                })
                .collect(),
        )
        .unwrap()
    }

    const GRID: Grid = Grid {
        from: 2000.0,
        to: 7000.0,
        step: 1.0,
    };

    fn date(c14_bp: f64, error: f64) -> RadiocarbonDate {
        RadiocarbonDate { c14_bp, error }
    }

    #[test]
    fn on_an_identity_curve_a_date_calibrates_to_its_own_normal() {
        let d = calibrate(&identity_curve(), date(4000.0, 30.0), GRID).unwrap();
        let years = GRID.years().unwrap();
        let total: f64 = d.iter().sum();
        assert!((total - 1.0).abs() < 1e-9);
        let mean: f64 = years.iter().zip(&d).map(|(y, p)| y * p).sum();
        let var: f64 = years
            .iter()
            .zip(&d)
            .map(|(y, p)| (y - mean).powi(2) * p)
            .sum();
        assert!((mean - 4000.0).abs() < 1e-6, "{mean}");
        assert!((var.sqrt() - 30.0).abs() < 1e-3, "{}", var.sqrt());
        // The peak is at the date, and the density there is the normal's 1/(s sqrt(2 pi)).
        let peak = d.iter().cloned().fold(0.0, f64::max);
        assert!((peak - 1.0 / (30.0 * (2.0 * std::f64::consts::PI).sqrt())).abs() < 1e-6);
        assert_eq!(d[2000], peak);
    }

    #[test]
    fn the_curve_s_own_uncertainty_widens_the_date() {
        let wide = Curve::new(
            (0..=100)
                .map(|i| CurvePoint {
                    cal_bp: 2000.0 + 50.0 * i as f64,
                    c14_bp: 2000.0 + 50.0 * i as f64,
                    sigma: 40.0,
                })
                .collect(),
        )
        .unwrap();
        let d = calibrate(&wide, date(4000.0, 30.0), GRID).unwrap();
        let years = GRID.years().unwrap();
        let mean: f64 = years.iter().zip(&d).map(|(y, p)| y * p).sum();
        let var: f64 = years
            .iter()
            .zip(&d)
            .map(|(y, p)| (y - mean).powi(2) * p)
            .sum();
        // 30 and 40 add in quadrature: 50.
        assert!((var.sqrt() - 50.0).abs() < 1e-2, "{}", var.sqrt());
    }

    #[test]
    fn a_plateau_in_the_curve_spreads_the_date_over_it() {
        // The radiocarbon age holds at 3100 BP from 3100 to 3300 cal BP, so one age fits all of them.
        let rows: Vec<(f64, f64)> = vec![
            (3000.0, 3000.0),
            (3100.0, 3100.0),
            (3200.0, 3100.0),
            (3300.0, 3100.0),
            (3400.0, 3400.0),
            (3500.0, 3500.0),
        ];
        let curve = Curve::new(
            rows.iter()
                .map(|&(c, a)| CurvePoint {
                    cal_bp: c,
                    c14_bp: a,
                    sigma: 0.0,
                })
                .collect(),
        )
        .unwrap();
        let grid = Grid {
            from: 3000.0,
            to: 3500.0,
            step: 1.0,
        };
        let d = calibrate(&curve, date(3100.0, 10.0), grid).unwrap();
        // The whole plateau 3100 to 3300 is equally likely (it all reads 3100 BP).
        assert!((d[100] - d[200]).abs() < 1e-12 && (d[100] - d[150]).abs() < 1e-12);
        assert!(d[100] > d[50] * 100.0 && d[200] > d[350] * 1e6);
        let ranges = hpd_ranges(&d, grid, 0.95).unwrap();
        assert_eq!(ranges.len(), 1);
        assert!(ranges[0].0 > 3080.0 && ranges[0].1 < 3320.0, "{ranges:?}");
    }

    #[test]
    fn the_sum_adds_dates_and_normalizes() {
        let dates = [date(3000.0, 30.0), date(5000.0, 30.0), date(5000.0, 30.0)];
        let sum = sum_calibrated(&identity_curve(), &dates, GRID, false).unwrap();
        let total: f64 = sum.iter().sum::<f64>() * GRID.step;
        assert!((total - 3.0).abs() < 1e-9);
        // Two dates at 5000: that peak is twice the one at 3000.
        assert!((sum[3000] / sum[1000] - 2.0).abs() < 1e-9);
        let normal = sum_calibrated(&identity_curve(), &dates, GRID, true).unwrap();
        assert!((normal.iter().sum::<f64>() * GRID.step - 1.0).abs() < 1e-9);
    }

    #[test]
    fn the_hpd_range_of_a_normal_is_two_sigma_wide_each_way() {
        let d = calibrate(&identity_curve(), date(4000.0, 30.0), GRID).unwrap();
        let r = hpd_ranges(&d, GRID, 0.9545).unwrap();
        assert_eq!(r.len(), 1);
        assert!(
            (r[0].0 - 3940.0).abs() <= 2.0 && (r[0].1 - 4060.0).abs() <= 2.0,
            "{r:?}"
        );
    }

    #[test]
    fn curve_files_are_read_in_the_intcal_layout() {
        let text = "# IntCal-like header\n# CAL BP, 14C BP, Sigma\n100, 130, 10, 5, 1\n\n200 210 11\nnot a row\n300\t320\t12\n";
        let c = Curve::parse(text).unwrap();
        assert_eq!(c.len(), 3);
        assert_eq!(c.span(), (100.0, 300.0));
        assert_eq!(c.at(150.0), Some((170.0, 10.5)));
        assert_eq!(c.at(50.0), None);
        assert!(Curve::parse("1, 2\n").is_err());
    }

    #[test]
    fn bad_input_is_refused() {
        let c = identity_curve();
        assert!(calibrate(&c, date(4000.0, 0.0), GRID).is_err());
        assert!(calibrate(&c, date(f64::NAN, 30.0), GRID).is_err());
        // A date far younger than the curve has no probability on it.
        assert!(calibrate(&c, date(100.0, 10.0), GRID).is_err());
        assert!(sum_calibrated(&c, &[], GRID, false).is_err());
        let bad = Grid {
            from: 5.0,
            to: 1.0,
            step: 1.0,
        };
        assert!(calibrate(&c, date(4000.0, 30.0), bad).is_err());
        assert!(Curve::new(vec![]).is_err());
        assert!(
            Curve::new(vec![
                CurvePoint {
                    cal_bp: 1.0,
                    c14_bp: 1.0,
                    sigma: 1.0
                },
                CurvePoint {
                    cal_bp: 1.0,
                    c14_bp: 2.0,
                    sigma: 1.0
                },
            ])
            .is_err()
        );
    }
}

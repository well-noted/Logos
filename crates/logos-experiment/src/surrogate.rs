//! Gaussian-process surrogates of experiment results.
//!
//! A surrogate predicts a metric at parameter values that weren't run, with an uncertainty, from
//! the runs that were. This is exact GP regression: a Matérn 5/2 (or squared exponential) kernel
//! with one length scale per parameter, a signal variance and a noise variance, chosen by
//! maximizing the log marginal likelihood. Inputs are scaled to [0, 1] and the output to mean 0
//! and standard deviation 1 before fitting, so the starting values suit any units. Replicates at
//! the same parameters are kept as separate points; the noise term absorbs their spread.
//!
//! The notebook template `gp_response_surface` fits the same model in numpy, so a notebook and
//! the adaptive runner agree.

use logos_bridge_client::protocol::{LabError, LabRunEnd, LabRunResult, NlValue};
use serde::{Deserialize, Serialize};

#[derive(Debug, thiserror::Error, PartialEq)]
pub enum SurrogateError {
    #[error(
        "a surrogate needs at least {needed} runs with numbers for every parameter and the metric; {got} have them"
    )]
    TooFewPoints { needed: usize, got: usize },
    #[error("{0} doesn't vary across the runs, so the surrogate can't learn its effect")]
    Constant(String),
    #[error("the metric {0} isn't measured in these runs")]
    NoMetric(String),
    #[error("the kernel matrix isn't positive definite even with added noise")]
    NotPositiveDefinite,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "kebab-case")]
pub enum Kernel {
    /// Matérn with ν = 5/2: twice differentiable, the usual choice for simulation output.
    #[default]
    Matern52,
    /// Squared exponential (RBF): infinitely smooth.
    Rbf,
}

impl Kernel {
    /// The correlation at scaled distance `r` (distance divided by the length scale).
    fn corr(self, r: f64) -> f64 {
        match self {
            Kernel::Matern52 => {
                let s = 5f64.sqrt() * r;
                (1.0 + s + s * s / 3.0) * (-s).exp()
            }
            Kernel::Rbf => (-0.5 * r * r).exp(),
        }
    }
}

/// A fitted Gaussian process.
#[derive(Debug, Clone)]
pub struct Gp {
    kernel: Kernel,
    /// Training inputs scaled to [0, 1], one row per point.
    x: Vec<Vec<f64>>,
    /// The outputs standardized to mean 0 and sd 1.
    y: Vec<f64>,
    /// K⁻¹ y for the standardized outputs.
    alpha: Vec<f64>,
    /// Lower Cholesky factor of K + noise I, row-major n × n.
    chol: Vec<f64>,
    /// Length scales in scaled units.
    lengths: Vec<f64>,
    signal_var: f64,
    noise_var: f64,
    x_min: Vec<f64>,
    x_range: Vec<f64>,
    y_mean: f64,
    y_sd: f64,
    log_marginal_likelihood: f64,
}

/// What a fit found, in the parameters' own units.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct GpSummary {
    pub kernel: Kernel,
    pub points: usize,
    /// One length scale per parameter, in the parameter's units: roughly the distance over
    /// which the metric's values stop being correlated.
    pub length_scales: Vec<f64>,
    /// The length scales divided by each parameter's range in the runs, comparable across
    /// parameters: below about 1 the metric bends within the range, well above it changes
    /// slowly and nearly linearly.
    pub relative_length_scales: Vec<f64>,
    pub signal_sd: f64,
    /// The spread of runs at the same parameters (replicate noise), in the metric's units.
    pub noise_sd: f64,
    pub log_marginal_likelihood: f64,
    /// Leave-one-out R²: how well each run is predicted by the others. Near 1 is a good
    /// surrogate; near 0 or below, it predicts no better than the mean.
    pub loo_r2: f64,
}

/// A prediction: the mean and the standard deviation of the metric (without the noise term).
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct Prediction {
    pub mean: f64,
    pub sd: f64,
}

/// In-place Cholesky factorization of the symmetric positive definite `a` (row-major, n × n)
/// into its lower factor. False when `a` isn't positive definite.
fn cholesky(a: &mut [f64], n: usize) -> bool {
    for j in 0..n {
        let mut d = a[j * n + j];
        for k in 0..j {
            d -= a[j * n + k] * a[j * n + k];
        }
        if d <= 0.0 || !d.is_finite() {
            return false;
        }
        let d = d.sqrt();
        a[j * n + j] = d;
        for i in j + 1..n {
            let mut s = a[i * n + j];
            for k in 0..j {
                s -= a[i * n + k] * a[j * n + k];
            }
            a[i * n + j] = s / d;
        }
        for k in j + 1..n {
            a[j * n + k] = 0.0;
        }
    }
    true
}

/// Solves L z = b for lower-triangular L.
fn forward(l: &[f64], n: usize, b: &[f64]) -> Vec<f64> {
    let mut z = vec![0.0; n];
    for i in 0..n {
        let mut s = b[i];
        for k in 0..i {
            s -= l[i * n + k] * z[k];
        }
        z[i] = s / l[i * n + i];
    }
    z
}

/// Solves Lᵀ x = z for lower-triangular L.
fn backward(l: &[f64], n: usize, z: &[f64]) -> Vec<f64> {
    let mut x = vec![0.0; n];
    for i in (0..n).rev() {
        let mut s = z[i];
        for k in i + 1..n {
            s -= l[k * n + i] * x[k];
        }
        x[i] = s / l[i * n + i];
    }
    x
}

fn scaled_distance(a: &[f64], b: &[f64], lengths: &[f64]) -> f64 {
    a.iter()
        .zip(b)
        .zip(lengths)
        .map(|((x, y), l)| ((x - y) / l).powi(2))
        .sum::<f64>()
        .sqrt()
}

/// The factor and K⁻¹y for hyperparameters `theta` = [log lengths.., log signal var, log noise
/// var], and the log marginal likelihood.
fn factor(
    kernel: Kernel,
    x: &[Vec<f64>],
    y: &[f64],
    theta: &[f64],
) -> Option<(Vec<f64>, Vec<f64>, f64)> {
    let n = x.len();
    let d = x[0].len();
    let lengths: Vec<f64> = theta[..d].iter().map(|t| t.exp()).collect();
    let sf2 = theta[d].exp();
    let sn2 = theta[d + 1].exp().max(1e-8);
    let mut k = vec![0.0; n * n];
    for i in 0..n {
        for j in 0..=i {
            let v = sf2 * kernel.corr(scaled_distance(&x[i], &x[j], &lengths));
            k[i * n + j] = v;
            k[j * n + i] = v;
        }
        k[i * n + i] += sn2;
    }
    if !cholesky(&mut k, n) {
        return None;
    }
    let alpha = backward(&k, n, &forward(&k, n, y));
    let log_det: f64 = (0..n).map(|i| k[i * n + i].ln()).sum::<f64>() * 2.0;
    let fit: f64 = y.iter().zip(&alpha).map(|(a, b)| a * b).sum();
    let lml = -0.5 * fit - 0.5 * log_det - 0.5 * n as f64 * (2.0 * std::f64::consts::PI).ln();
    Some((k, alpha, lml))
}

/// Nelder–Mead minimization of `f` from `start` with initial step `step`.
fn nelder_mead(
    f: &dyn Fn(&[f64]) -> f64,
    start: &[f64],
    step: f64,
    iterations: usize,
) -> (Vec<f64>, f64) {
    let d = start.len();
    let mut simplex: Vec<(Vec<f64>, f64)> = (0..=d)
        .map(|i| {
            let mut p = start.to_vec();
            if i > 0 {
                p[i - 1] += step;
            }
            let v = f(&p);
            (p, v)
        })
        .collect();
    for _ in 0..iterations {
        simplex.sort_by(|a, b| a.1.total_cmp(&b.1));
        let best = simplex[0].1;
        let worst = simplex[d].1;
        if (worst - best).abs() < 1e-7 * (1.0 + best.abs()) {
            break;
        }
        let centroid: Vec<f64> = (0..d)
            .map(|j| simplex[..d].iter().map(|(p, _)| p[j]).sum::<f64>() / d as f64)
            .collect();
        let towards = |t: f64| -> Vec<f64> {
            centroid
                .iter()
                .zip(&simplex[d].0)
                .map(|(c, w)| c + t * (c - w))
                .collect()
        };
        let reflected = towards(1.0);
        let fr = f(&reflected);
        if fr < simplex[0].1 {
            let expanded = towards(2.0);
            let fe = f(&expanded);
            simplex[d] = if fe < fr {
                (expanded, fe)
            } else {
                (reflected, fr)
            };
        } else if fr < simplex[d - 1].1 {
            simplex[d] = (reflected, fr);
        } else {
            let contracted = towards(if fr < worst { 0.5 } else { -0.5 });
            let fc = f(&contracted);
            if fc < worst.min(fr) {
                simplex[d] = (contracted, fc);
            } else {
                let best_p = simplex[0].0.clone();
                for s in simplex.iter_mut().skip(1) {
                    s.0 = best_p
                        .iter()
                        .zip(&s.0)
                        .map(|(b, p)| b + 0.5 * (p - b))
                        .collect();
                    s.1 = f(&s.0);
                }
            }
        }
    }
    simplex.sort_by(|a, b| a.1.total_cmp(&b.1));
    simplex.swap_remove(0)
}

impl Gp {
    /// Fits a GP to points `x` (one row of parameter values per run) and metric values `y`.
    pub fn fit(
        kernel: Kernel,
        x: &[Vec<f64>],
        y: &[f64],
        names: &[String],
    ) -> Result<Gp, SurrogateError> {
        let n = x.len();
        let d = x.first().map_or(0, Vec::len);
        let needed = (d + 2).max(4);
        if n < needed || d == 0 {
            return Err(SurrogateError::TooFewPoints { needed, got: n });
        }
        let mut x_min = vec![f64::INFINITY; d];
        let mut x_max = vec![f64::NEG_INFINITY; d];
        for row in x {
            for j in 0..d {
                x_min[j] = x_min[j].min(row[j]);
                x_max[j] = x_max[j].max(row[j]);
            }
        }
        let x_range: Vec<f64> = x_min.iter().zip(&x_max).map(|(a, b)| b - a).collect();
        if let Some(j) = x_range.iter().position(|r| *r <= 0.0) {
            return Err(SurrogateError::Constant(
                names
                    .get(j)
                    .cloned()
                    .unwrap_or_else(|| format!("parameter {}", j + 1)),
            ));
        }
        let xs: Vec<Vec<f64>> = x
            .iter()
            .map(|row| (0..d).map(|j| (row[j] - x_min[j]) / x_range[j]).collect())
            .collect();
        let y_mean = y.iter().sum::<f64>() / n as f64;
        let y_sd = (y.iter().map(|v| (v - y_mean).powi(2)).sum::<f64>() / n as f64).sqrt();
        let y_sd = if y_sd > 0.0 { y_sd } else { 1.0 };
        let ys: Vec<f64> = y.iter().map(|v| (v - y_mean) / y_sd).collect();

        // Hyperparameters in log space, from a few starting points; the best likelihood wins.
        let objective = |theta: &[f64]| -> f64 {
            // Keep length scales and variances in a sensible range.
            let penalty: f64 = theta
                .iter()
                .map(|t| {
                    if t.abs() > 9.0 {
                        (t.abs() - 9.0).powi(2) * 100.0
                    } else {
                        0.0
                    }
                })
                .sum();
            match factor(kernel, &xs, &ys, theta) {
                Some((_, _, lml)) => -lml + penalty,
                None => 1e12,
            }
        };
        let mut best: Option<(Vec<f64>, f64)> = None;
        for (length, noise) in [(0.3f64, 0.1f64), (1.0, 0.01), (0.1, 0.3)] {
            let mut start = vec![length.ln(); d];
            start.push(0.0);
            start.push(noise.ln());
            let (theta, v) = nelder_mead(&objective, &start, 1.0, 200 * (d + 2));
            if best.as_ref().is_none_or(|(_, bv)| v < *bv) {
                best = Some((theta, v));
            }
        }
        let (theta, _) = best.expect("at least one start");
        let (chol, alpha, lml) =
            factor(kernel, &xs, &ys, &theta).ok_or(SurrogateError::NotPositiveDefinite)?;
        Ok(Gp {
            kernel,
            lengths: theta[..d].iter().map(|t| t.exp()).collect(),
            signal_var: theta[d].exp(),
            noise_var: theta[d + 1].exp().max(1e-8),
            x: xs,
            y: ys,
            alpha,
            chol,
            x_min,
            x_range,
            y_mean,
            y_sd,
            log_marginal_likelihood: lml,
        })
    }

    /// The mean and standard deviation of the metric at parameter values `p` (original units).
    pub fn predict(&self, p: &[f64]) -> Prediction {
        let n = self.x.len();
        let ps: Vec<f64> = p
            .iter()
            .enumerate()
            .map(|(j, v)| (v - self.x_min[j]) / self.x_range[j])
            .collect();
        let k: Vec<f64> = self
            .x
            .iter()
            .map(|xi| self.signal_var * self.kernel.corr(scaled_distance(xi, &ps, &self.lengths)))
            .collect();
        let mean: f64 = k.iter().zip(&self.alpha).map(|(a, b)| a * b).sum();
        let v = forward(&self.chol, n, &k);
        let var = (self.signal_var - v.iter().map(|x| x * x).sum::<f64>()).max(0.0);
        Prediction {
            mean: self.y_mean + self.y_sd * mean,
            sd: self.y_sd * var.sqrt(),
        }
    }

    /// Leave-one-out predictions in closed form (Rasmussen & Williams 2006, eq. 5.12): for
    /// each training point, the mean and sd (noise included) the other points predict for it.
    pub fn leave_one_out(&self) -> Vec<Prediction> {
        let n = self.x.len();
        (0..n)
            .map(|i| {
                // [K⁻¹]ᵢᵢ from column i of K⁻¹ = Lᵀ⁻¹ L⁻¹ eᵢ.
                let mut e = vec![0.0; n];
                e[i] = 1.0;
                let kii = backward(&self.chol, n, &forward(&self.chol, n, &e))[i];
                Prediction {
                    mean: self.y_mean + self.y_sd * (self.y[i] - self.alpha[i] / kii),
                    sd: self.y_sd * (1.0 / kii).sqrt(),
                }
            })
            .collect()
    }

    pub fn summary(&self, y: &[f64]) -> GpSummary {
        let loo = self.leave_one_out();
        let mean = y.iter().sum::<f64>() / y.len() as f64;
        let ss_tot: f64 = y.iter().map(|v| (v - mean).powi(2)).sum();
        let ss_res: f64 = y.iter().zip(&loo).map(|(v, p)| (v - p.mean).powi(2)).sum();
        GpSummary {
            kernel: self.kernel,
            points: self.x.len(),
            length_scales: self
                .lengths
                .iter()
                .zip(&self.x_range)
                .map(|(l, r)| l * r)
                .collect(),
            relative_length_scales: self.lengths.clone(),
            signal_sd: self.y_sd * self.signal_var.sqrt(),
            noise_sd: self.y_sd * self.noise_var.sqrt(),
            log_marginal_likelihood: self.log_marginal_likelihood,
            loo_r2: if ss_tot > 0.0 {
                1.0 - ss_res / ss_tot
            } else {
                0.0
            },
        }
    }
}

/// A number from a cell, if it holds one.
fn number(v: &Result<NlValue, LabError>) -> Option<f64> {
    match v {
        Ok(NlValue::Number(n)) if n.is_finite() => Some(*n),
        Ok(NlValue::Boolean(b)) => Some(f64::from(u8::from(*b))),
        _ => None,
    }
}

/// A run's value of the metric at index `metric` at `step` (the last measurement at or before
/// it), or its final value when `step` is `None`; a boolean counts as 1 or 0.
pub fn metric_at(run: &LabRunResult, metric: usize, step: Option<u64>) -> Option<f64> {
    let m = match step {
        None => run.measurements.last(),
        Some(s) => run.measurements.iter().rev().find(|m| m.step <= s),
    }?;
    m.values.get(metric).and_then(|c| number(&c.value))
}

/// The points to fit from finished runs: each completed run's values of `parameters` and the
/// last measured value of `metric` (its index among the experiment's `metrics`). Runs without a
/// number for one of them are left out.
pub fn final_values(
    runs: &[LabRunResult],
    metrics: &[String],
    metric: &str,
    parameters: &[String],
) -> Result<(Vec<Vec<f64>>, Vec<f64>), SurrogateError> {
    let mi = metrics
        .iter()
        .position(|m| m == metric)
        .ok_or_else(|| SurrogateError::NoMetric(metric.to_owned()))?;
    let mut x = Vec::new();
    let mut y = Vec::new();
    for r in runs.iter().filter(|r| r.reason == LabRunEnd::Completed) {
        let Some(v) = r
            .measurements
            .last()
            .and_then(|m| m.values.get(mi))
            .and_then(|c| number(&c.value))
        else {
            continue;
        };
        let row: Option<Vec<f64>> = parameters
            .iter()
            .map(|p| {
                r.settings
                    .iter()
                    .find(|s| s.name.eq_ignore_ascii_case(p))
                    .and_then(|s| number(&s.cell.value))
            })
            .collect();
        if let Some(row) = row {
            x.push(row);
            y.push(v);
        }
    }
    Ok((x, y))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A smooth function of two parameters with replicate noise, on a design of 49 points.
    fn data(noise: f64) -> (Vec<Vec<f64>>, Vec<f64>) {
        let mut x = Vec::new();
        let mut y = Vec::new();
        let mut seed = 7u64;
        let mut rand = || {
            seed = seed
                .wrapping_mul(6364136223846793005)
                .wrapping_add(1442695040888963407);
            ((seed >> 33) as f64 / (1u64 << 31) as f64) - 0.5
        };
        for i in 0..7 {
            for j in 0..7 {
                let a = i as f64 / 6.0 * 10.0; // parameter in [0, 10]
                let b = j as f64 / 6.0; // parameter in [0, 1]
                x.push(vec![a, b]);
                y.push((a / 3.0).sin() * 5.0 + 20.0 * b * b + noise * rand());
            }
        }
        (x, y)
    }

    fn truth(a: f64, b: f64) -> f64 {
        (a / 3.0).sin() * 5.0 + 20.0 * b * b
    }

    #[test]
    fn predicts_unrun_points_with_uncertainty() {
        let (x, y) = data(0.5);
        let names = vec!["a".to_owned(), "b".to_owned()];
        for kernel in [Kernel::Matern52, Kernel::Rbf] {
            let gp = Gp::fit(kernel, &x, &y, &names).unwrap();
            // Points between the design points.
            let mut worst: f64 = 0.0;
            for (a, b) in [(2.5, 0.3), (7.1, 0.85), (4.4, 0.55), (9.0, 0.1)] {
                let p = gp.predict(&[a, b]);
                worst = worst.max((p.mean - truth(a, b)).abs());
            }
            assert!(worst < 1.0, "{kernel:?}: worst error {worst}");
            let s = gp.summary(&y);
            assert!(s.loo_r2 > 0.95, "{kernel:?}: {s:?}");
            // The replicate noise is found (its sd is 0.5 / sqrt(12) ≈ 0.14), not fitted away.
            assert!(s.noise_sd > 0.03 && s.noise_sd < 0.6, "{kernel:?}: {s:?}");
            // Far outside the runs, the surrogate is uncertain.
            let near = gp.predict(&[5.0, 0.5]).sd;
            let far = gp.predict(&[30.0, 3.0]).sd;
            assert!(far > 5.0 * near, "{kernel:?}: near {near}, far {far}");
        }
    }

    #[test]
    fn leave_one_out_matches_refitting_without_the_point() {
        let (x, y) = data(0.3);
        let names = vec!["a".to_owned(), "b".to_owned()];
        let gp = Gp::fit(Kernel::Matern52, &x, &y, &names).unwrap();
        let loo = gp.leave_one_out();
        // Removing point 10 and conditioning on the rest with the same hyperparameters gives
        // the same prediction as the closed form.
        let i = 10;
        let mut x2 = x.clone();
        let mut y2 = y.clone();
        x2.remove(i);
        y2.remove(i);
        let mut other = gp.clone();
        other.y = Vec::new();
        let xs: Vec<Vec<f64>> = x2
            .iter()
            .map(|r| {
                (0..2)
                    .map(|j| (r[j] - gp.x_min[j]) / gp.x_range[j])
                    .collect()
            })
            .collect();
        let ys: Vec<f64> = y2.iter().map(|v| (v - gp.y_mean) / gp.y_sd).collect();
        let mut theta: Vec<f64> = gp.lengths.iter().map(|l| l.ln()).collect();
        theta.push(gp.signal_var.ln());
        theta.push(gp.noise_var.ln());
        let (chol, alpha, _) = factor(Kernel::Matern52, &xs, &ys, &theta).unwrap();
        other.x = xs;
        other.chol = chol;
        other.alpha = alpha;
        let direct = other.predict(&x[i]);
        assert!(
            (direct.mean - loo[i].mean).abs() < 1e-6,
            "{direct:?} {:?}",
            loo[i]
        );
        // LOO sd includes the noise; the direct prediction's doesn't.
        let with_noise = (direct.sd.powi(2) + gp.y_sd.powi(2) * gp.noise_var).sqrt();
        assert!(
            (with_noise - loo[i].sd).abs() < 1e-6,
            "{with_noise} {:?}",
            loo[i]
        );
    }

    #[test]
    fn refuses_too_few_points_and_constant_parameters() {
        let names = vec!["a".to_owned()];
        assert_eq!(
            Gp::fit(
                Kernel::Matern52,
                &[vec![1.0], vec![2.0]],
                &[1.0, 2.0],
                &names
            )
            .unwrap_err(),
            SurrogateError::TooFewPoints { needed: 4, got: 2 }
        );
        let x = vec![vec![1.0]; 6];
        let y = vec![1.0, 2.0, 3.0, 1.0, 2.0, 3.0];
        assert_eq!(
            Gp::fit(Kernel::Matern52, &x, &y, &names).unwrap_err(),
            SurrogateError::Constant("a".into())
        );
    }
}

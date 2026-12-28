//! Derivative-free optimizers as ask/tell state machines on the unit cube `[0, 1]^n`, for the
//! hybrid evolutionary calibration (docs/hybrid-evolutionary-calibration.md): a covariance
//! matrix adaptation evolution strategy with increasing-population restarts, and two local
//! searches that polish what it finds, Nelder-Mead and Solis-Wets.
//!
//! A calibration runs the model in waves and may stop and resume between them, so each
//! optimizer asks for the points of one wave (`ask`), is told what they came to (`tell`, one
//! value each, smaller is better) and keeps all its state in plain serializable fields. Nothing
//! here depends on the platform, a thread or a hash order: random numbers are SplitMix64, the
//! logarithms, exponentials and cosines are fdlibm's (`logos_landscape::strict`, the engine's
//! own), square roots are IEEE, and every loop runs in a fixed order, so one seed gives one
//! result everywhere.
//!
//! References:
//! - Hansen, N. and Ostermeier, A. (2001), "Completely derandomized self-adaptation in
//!   evolution strategies", *Evolutionary Computation* 9(2); the parameter settings are those
//!   of Hansen (2016), "The CMA evolution strategy: a tutorial", arXiv:1604.00772.
//! - Auger, A. and Hansen, N. (2005), "A restart CMA evolution strategy with increasing
//!   population size", *IEEE CEC 2005* (IPOP-CMA-ES).
//! - Nelder, J. A. and Mead, R. (1965), "A simplex method for function minimization",
//!   *The Computer Journal* 7(4), in the form of Lagarias, Reeds, Wright and Wright (1998),
//!   *SIAM Journal on Optimization* 9(1).
//! - Solis, F. J. and Wets, R. J.-B. (1981), "Minimization by random search techniques",
//!   *Mathematics of Operations Research* 6(1).

// Matrix and vector arithmetic in a fixed order of indices: the order is the point, and
// iterators over one array would hide it.
#![allow(clippy::needless_range_loop)]

use logos_landscape::strict;
use serde::{Deserialize, Serialize};

use crate::design::Rng;

/// A value a search can order: non-finite values are the worst there are, and stay finite so
/// the state can be saved as JSON.
pub fn clean(v: f64) -> f64 {
    if v.is_finite() { v } else { 1e300 }
}

/// A standard normal by Box-Muller from two uniforms, with fdlibm's `log` and `cos`.
pub(crate) fn gauss(rng: &mut Rng) -> f64 {
    let u1 = 1.0 - rng.next_f64(); // in (0, 1]
    let u2 = rng.next_f64();
    (-2.0 * strict::log(u1)).sqrt() * strict::cos(2.0 * std::f64::consts::PI * u2)
}

fn clamp_unit(x: &mut [f64]) {
    for v in x {
        *v = v.clamp(0.0, 1.0);
    }
}

/// The eigenvalues and eigenvectors of a symmetric matrix by cyclic Jacobi rotations (Press et
/// al., *Numerical Recipes*, section 11.1, in the order of the sweeps): `(values, vectors)`
/// where column `j` of `vectors` (`vectors[i][j]`) belongs to `values[j]`. The order of the
/// values is not sorted.
pub fn jacobi_eigen(matrix: &[Vec<f64>]) -> (Vec<f64>, Vec<Vec<f64>>) {
    let n = matrix.len();
    let mut a: Vec<Vec<f64>> = matrix.to_vec();
    let mut v: Vec<Vec<f64>> = (0..n)
        .map(|i| (0..n).map(|j| if i == j { 1.0 } else { 0.0 }).collect())
        .collect();
    for _ in 0..100 {
        let mut off = 0.0;
        let mut diag = 0.0;
        for i in 0..n {
            diag += a[i][i] * a[i][i];
            for j in 0..i {
                off += a[i][j] * a[i][j];
            }
        }
        if off <= 1e-30 * (diag + off) || off == 0.0 {
            break;
        }
        for p in 0..n.saturating_sub(1) {
            for q in p + 1..n {
                if a[p][q] == 0.0 {
                    continue;
                }
                let theta = (a[q][q] - a[p][p]) / (2.0 * a[p][q]);
                let t = theta.signum() / (theta.abs() + (theta * theta + 1.0).sqrt());
                let t = if theta == 0.0 { 1.0 } else { t };
                let c = 1.0 / (t * t + 1.0).sqrt();
                let s = t * c;
                for k in 0..n {
                    let (akp, akq) = (a[k][p], a[k][q]);
                    a[k][p] = c * akp - s * akq;
                    a[k][q] = s * akp + c * akq;
                }
                for k in 0..n {
                    let (apk, aqk) = (a[p][k], a[q][k]);
                    a[p][k] = c * apk - s * aqk;
                    a[q][k] = s * apk + c * aqk;
                }
                for k in 0..n {
                    let (vkp, vkq) = (v[k][p], v[k][q]);
                    v[k][p] = c * vkp - s * vkq;
                    v[k][q] = s * vkp + c * vkq;
                }
            }
        }
    }
    ((0..n).map(|i| a[i][i]).collect(), v)
}

// ------------------------------------------------------------------------------------ CMA-ES

/// One run of CMA-ES (no restarts): a normal search distribution `N(m, sigma^2 C)` that adapts
/// to the values it is told.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Cma {
    n: usize,
    lambda: usize,
    mu: usize,
    weights: Vec<f64>,
    mu_eff: f64,
    cc: f64,
    cs: f64,
    c1: f64,
    cmu: f64,
    damps: f64,
    chi_n: f64,
    mean: Vec<f64>,
    sigma: f64,
    pc: Vec<f64>,
    ps: Vec<f64>,
    c: Vec<Vec<f64>>,
    b: Vec<Vec<f64>>,
    d: Vec<f64>,
    generation: usize,
    /// The points asked for and not yet told, after clamping to the cube.
    asked: Vec<Vec<f64>>,
    /// The best value of each recent generation, for the flat-fitness stop.
    history: Vec<f64>,
}

impl Cma {
    /// The default population of Hansen (2016): `4 + floor(3 ln n)`.
    pub fn default_lambda(n: usize) -> usize {
        4 + (3.0 * strict::log(n.max(1) as f64)).floor() as usize
    }

    /// A search of dimension `n` starting at `mean` with step size `sigma` and `lambda`
    /// points a generation (at least 4).
    pub fn new(n: usize, mean: Vec<f64>, sigma: f64, lambda: usize) -> Cma {
        let lambda = lambda.max(4);
        let mu = lambda / 2;
        let raw: Vec<f64> = (0..mu)
            .map(|i| strict::log(mu as f64 + 0.5) - strict::log((i + 1) as f64))
            .collect();
        let total: f64 = raw.iter().sum();
        let weights: Vec<f64> = raw.iter().map(|w| w / total).collect();
        let mu_eff = 1.0 / weights.iter().map(|w| w * w).sum::<f64>();
        let nf = n as f64;
        let cc = (4.0 + mu_eff / nf) / (nf + 4.0 + 2.0 * mu_eff / nf);
        let cs = (mu_eff + 2.0) / (nf + mu_eff + 5.0);
        let c1 = 2.0 / ((nf + 1.3) * (nf + 1.3) + mu_eff);
        let cmu = (1.0 - c1)
            .min(2.0 * (mu_eff - 2.0 + 1.0 / mu_eff) / ((nf + 2.0) * (nf + 2.0) + mu_eff));
        let damps = 1.0 + 2.0 * (((mu_eff - 1.0) / (nf + 1.0)).sqrt() - 1.0).max(0.0) + cs;
        let chi_n = nf.sqrt() * (1.0 - 1.0 / (4.0 * nf) + 1.0 / (21.0 * nf * nf));
        let identity = |scale: f64| -> Vec<Vec<f64>> {
            (0..n)
                .map(|i| (0..n).map(|j| if i == j { scale } else { 0.0 }).collect())
                .collect()
        };
        Cma {
            n,
            lambda,
            mu,
            weights,
            mu_eff,
            cc,
            cs,
            c1,
            cmu,
            damps,
            chi_n,
            mean,
            sigma,
            pc: vec![0.0; n],
            ps: vec![0.0; n],
            c: identity(1.0),
            b: identity(1.0),
            d: vec![1.0; n],
            generation: 0,
            asked: Vec::new(),
            history: Vec::new(),
        }
    }

    pub fn lambda(&self) -> usize {
        self.lambda
    }

    pub fn sigma(&self) -> f64 {
        self.sigma
    }

    /// The points of the next generation, in the unit cube.
    pub(crate) fn ask(&mut self, rng: &mut Rng) -> Vec<Vec<f64>> {
        let mut points = Vec::with_capacity(self.lambda);
        for _ in 0..self.lambda {
            let z: Vec<f64> = (0..self.n).map(|_| gauss(rng)).collect();
            let mut x = vec![0.0; self.n];
            for (i, xi) in x.iter_mut().enumerate() {
                let mut y = 0.0;
                for j in 0..self.n {
                    y += self.b[i][j] * self.d[j] * z[j];
                }
                *xi = self.mean[i] + self.sigma * y;
            }
            clamp_unit(&mut x);
            points.push(x);
        }
        self.asked = points.clone();
        points
    }

    /// Adapts to the values of the points last asked for.
    pub fn tell(&mut self, values: &[f64]) {
        let n = self.n;
        let mut order: Vec<usize> = (0..self.asked.len()).collect();
        order.sort_by(|&a, &b| {
            clean(values[a])
                .total_cmp(&clean(values[b]))
                .then(a.cmp(&b))
        });
        self.history.push(clean(values[order[0]]));
        let keep = 10 + (30.0 * n as f64 / self.lambda as f64).ceil() as usize;
        if self.history.len() > keep {
            self.history.remove(0);
        }
        let old_mean = self.mean.clone();
        // The selected steps, in units of sigma, from the clamped points actually run.
        let ys: Vec<Vec<f64>> = order[..self.mu]
            .iter()
            .map(|&k| {
                (0..n)
                    .map(|i| (self.asked[k][i] - old_mean[i]) / self.sigma)
                    .collect()
            })
            .collect();
        let mut yw = vec![0.0; n];
        for (w, y) in self.weights.iter().zip(&ys) {
            for i in 0..n {
                yw[i] += w * y[i];
            }
        }
        for i in 0..n {
            self.mean[i] = old_mean[i] + self.sigma * yw[i];
        }
        // C^(-1/2) yw = B D^-1 B^T yw
        let mut bt_yw = vec![0.0; n];
        for j in 0..n {
            for i in 0..n {
                bt_yw[j] += self.b[i][j] * yw[i];
            }
            bt_yw[j] /= self.d[j];
        }
        let mut c_inv_half_yw = vec![0.0; n];
        for i in 0..n {
            for j in 0..n {
                c_inv_half_yw[i] += self.b[i][j] * bt_yw[j];
            }
        }
        let cs_gain = (self.cs * (2.0 - self.cs) * self.mu_eff).sqrt();
        for i in 0..n {
            self.ps[i] = (1.0 - self.cs) * self.ps[i] + cs_gain * c_inv_half_yw[i];
        }
        let ps_norm = self.ps.iter().map(|v| v * v).sum::<f64>().sqrt();
        let decay = 1.0 - strict::pow(1.0 - self.cs, 2.0 * (self.generation + 1) as f64);
        let hsig = ps_norm / decay.sqrt() / self.chi_n < 1.4 + 2.0 / (n as f64 + 1.0);
        let h = if hsig { 1.0 } else { 0.0 };
        let cc_gain = (self.cc * (2.0 - self.cc) * self.mu_eff).sqrt();
        for i in 0..n {
            self.pc[i] = (1.0 - self.cc) * self.pc[i] + h * cc_gain * yw[i];
        }
        let delta_h = (1.0 - h) * self.cc * (2.0 - self.cc);
        let keep_c = 1.0 - self.c1 - self.cmu;
        for i in 0..n {
            for j in 0..n {
                let rank_mu: f64 = self
                    .weights
                    .iter()
                    .zip(&ys)
                    .map(|(w, y)| w * y[i] * y[j])
                    .sum();
                self.c[i][j] = keep_c * self.c[i][j]
                    + self.c1 * (self.pc[i] * self.pc[j] + delta_h * self.c[i][j])
                    + self.cmu * rank_mu;
            }
        }
        self.sigma *= strict::exp((self.cs / self.damps) * (ps_norm / self.chi_n - 1.0));
        self.generation += 1;
        // Symmetrize, then the new axes.
        for i in 0..n {
            for j in 0..i {
                let m = 0.5 * (self.c[i][j] + self.c[j][i]);
                self.c[i][j] = m;
                self.c[j][i] = m;
            }
        }
        let (values, vectors) = jacobi_eigen(&self.c);
        self.d = values.iter().map(|v| v.max(1e-30).sqrt()).collect();
        self.b = vectors;
        self.asked.clear();
    }

    /// Why this run should end, if it should (the stop criteria of Hansen's `cma.py`, in the
    /// unit cube): the step has shrunk to nothing, the axes are too unequal, the best values
    /// have stopped changing, or it has had its share of generations.
    pub fn stopped(&self) -> Option<&'static str> {
        let n = self.n as f64;
        let widest = (0..self.n)
            .map(|i| self.c[i][i].max(0.0).sqrt())
            .fold(0.0, f64::max);
        if self.sigma * widest < 1e-8 {
            return Some("the step size has shrunk to nothing");
        }
        let (lo, hi) = self.d.iter().fold((f64::INFINITY, 0.0f64), |(lo, hi), &v| {
            (lo.min(v), hi.max(v))
        });
        if hi / lo > 1e7 {
            return Some("the search distribution is too stretched");
        }
        let keep = 10 + (30.0 * n / self.lambda as f64).ceil() as usize;
        if self.history.len() >= keep {
            let (a, b) = self
                .history
                .iter()
                .fold((f64::INFINITY, f64::NEG_INFINITY), |(a, b), &v| {
                    (a.min(v), b.max(v))
                });
            if b - a < 1e-12 {
                return Some("the best values have stopped changing");
            }
        }
        let max_generations = 100.0 + 150.0 * (n + 3.0) * (n + 3.0) / (self.lambda as f64).sqrt();
        if self.generation as f64 > max_generations {
            return Some("it has had its generations");
        }
        None
    }
}

// ----------------------------------------------------------------------------- Nelder-Mead

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
enum SimplexStep {
    Start,
    Reflect,
    Expand,
    ContractOutside,
    ContractInside,
    Shrink,
}

/// The Nelder-Mead simplex method (standard coefficients 1, 2, 1/2, 1/2) kept inside the
/// unit cube by clamping, a few points a wave: the starting simplex, then one point for each
/// reflection, expansion or contraction, and `n` for a shrink.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct NelderMead {
    n: usize,
    simplex: Vec<Vec<f64>>,
    values: Vec<f64>,
    step: SimplexStep,
    /// The reflected point and its value, while an expansion or contraction is tried.
    reflected: Vec<f64>,
    reflected_value: f64,
    asked: Vec<Vec<f64>>,
    iterations: usize,
}

impl NelderMead {
    /// A simplex of `start` and `start + size` along each axis (the other way where that
    /// would leave the cube).
    pub fn new(start: &[f64], size: f64) -> NelderMead {
        let n = start.len();
        let mut simplex = vec![start.to_vec()];
        for i in 0..n {
            let mut v = start.to_vec();
            v[i] = if start[i] + size <= 1.0 {
                start[i] + size
            } else {
                start[i] - size
            };
            clamp_unit(&mut v);
            simplex.push(v);
        }
        NelderMead {
            n,
            simplex,
            values: Vec::new(),
            step: SimplexStep::Start,
            reflected: Vec::new(),
            reflected_value: 0.0,
            asked: Vec::new(),
            iterations: 0,
        }
    }

    /// The best vertex and its value; the starting vertex before anything is told.
    pub fn best(&self) -> (&[f64], f64) {
        match self.values.first() {
            Some(&v) => (&self.simplex[0], v),
            None => (&self.simplex[0], f64::INFINITY),
        }
    }

    pub fn iterations(&self) -> usize {
        self.iterations
    }

    /// Whether the simplex is too small, and its values too close, to go on.
    pub fn converged(&self) -> bool {
        if self.values.len() != self.simplex.len() || self.step == SimplexStep::Start {
            return false;
        }
        let size = self.simplex[1..]
            .iter()
            .map(|v| {
                v.iter()
                    .zip(&self.simplex[0])
                    .map(|(a, b)| (a - b).abs())
                    .fold(0.0, f64::max)
            })
            .fold(0.0, f64::max);
        let spread = self.values[self.n] - self.values[0];
        size < 1e-8 && spread < 1e-12
    }

    fn centroid(&self) -> Vec<f64> {
        let mut c = vec![0.0; self.n];
        for v in &self.simplex[..self.n] {
            for i in 0..self.n {
                c[i] += v[i];
            }
        }
        c.iter().map(|x| x / self.n as f64).collect()
    }

    fn along(&self, c: &[f64], toward: &[f64], t: f64) -> Vec<f64> {
        let mut x: Vec<f64> = (0..self.n).map(|i| c[i] + t * (toward[i] - c[i])).collect();
        clamp_unit(&mut x);
        x
    }

    /// The points of the next wave.
    pub fn ask(&mut self) -> Vec<Vec<f64>> {
        let points = match self.step {
            SimplexStep::Start => self.simplex.clone(),
            SimplexStep::Reflect => {
                let c = self.centroid();
                vec![self.along(&c, &self.simplex[self.n], -1.0)]
            }
            SimplexStep::Expand => {
                let c = self.centroid();
                vec![self.along(&c, &self.reflected, 2.0)]
            }
            SimplexStep::ContractOutside => {
                let c = self.centroid();
                vec![self.along(&c, &self.reflected, 0.5)]
            }
            SimplexStep::ContractInside => {
                let c = self.centroid();
                vec![self.along(&c, &self.simplex[self.n], 0.5)]
            }
            SimplexStep::Shrink => {
                let best = self.simplex[0].clone();
                self.simplex[1..]
                    .iter()
                    .map(|v| self.along(&best, v, 0.5))
                    .collect()
            }
        };
        self.asked = points.clone();
        points
    }

    fn sort(&mut self) {
        let mut order: Vec<usize> = (0..self.simplex.len()).collect();
        order.sort_by(|&a, &b| self.values[a].total_cmp(&self.values[b]).then(a.cmp(&b)));
        self.simplex = order.iter().map(|&i| self.simplex[i].clone()).collect();
        self.values = order.iter().map(|&i| self.values[i]).collect();
        self.step = SimplexStep::Reflect;
        self.iterations += 1;
    }

    fn replace_worst(&mut self, point: Vec<f64>, value: f64) {
        let n = self.n;
        self.simplex[n] = point;
        self.values[n] = value;
        self.sort();
    }

    /// Takes the values of the points last asked for.
    pub fn tell(&mut self, values: &[f64]) {
        let n = self.n;
        let values: Vec<f64> = values.iter().map(|&v| clean(v)).collect();
        let point = self.asked.first().cloned().unwrap_or_default();
        match self.step {
            SimplexStep::Start => {
                self.values = values;
                self.sort();
                self.iterations = 0;
            }
            SimplexStep::Reflect => {
                let fr = values[0];
                if fr < self.values[0] {
                    self.reflected = point;
                    self.reflected_value = fr;
                    self.step = SimplexStep::Expand;
                } else if fr < self.values[n - 1] {
                    self.replace_worst(point, fr);
                } else if fr < self.values[n] {
                    self.reflected = point;
                    self.reflected_value = fr;
                    self.step = SimplexStep::ContractOutside;
                } else {
                    self.step = SimplexStep::ContractInside;
                }
            }
            SimplexStep::Expand => {
                let (r, fr) = (self.reflected.clone(), self.reflected_value);
                if values[0] < fr {
                    self.replace_worst(point, values[0]);
                } else {
                    self.replace_worst(r, fr);
                }
            }
            SimplexStep::ContractOutside => {
                if values[0] <= self.reflected_value {
                    self.replace_worst(point, values[0]);
                } else {
                    self.step = SimplexStep::Shrink;
                }
            }
            SimplexStep::ContractInside => {
                if values[0] < self.values[n] {
                    self.replace_worst(point, values[0]);
                } else {
                    self.step = SimplexStep::Shrink;
                }
            }
            SimplexStep::Shrink => {
                for (i, (p, v)) in self.asked.clone().into_iter().zip(values).enumerate() {
                    self.simplex[i + 1] = p;
                    self.values[i + 1] = v;
                }
                self.sort();
            }
        }
        self.asked.clear();
    }
}

// ----------------------------------------------------------------------------- Solis-Wets

/// The Solis-Wets random local search with adaptive step size and bias: a point at a time,
/// `x + d` and when that is no better `x - d`, with `d` drawn from a normal around the bias.
/// After five successes in a row the step size doubles; after three failures it halves.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct SolisWets {
    x: Vec<f64>,
    value: f64,
    bias: Vec<f64>,
    rho: f64,
    successes: usize,
    failures: usize,
    rng: u64,
    /// The step being tried and whether its opposite is next.
    d: Vec<f64>,
    second: bool,
    asked: Vec<f64>,
}

impl SolisWets {
    const MAX_SUCCESSES: usize = 5;
    const MAX_FAILURES: usize = 3;
    const MIN_RHO: f64 = 1e-8;

    /// A search from `x`, whose value is `value`, with initial step size `rho`.
    pub fn new(x: Vec<f64>, value: f64, rho: f64, seed: u64) -> SolisWets {
        let n = x.len();
        SolisWets {
            x,
            value: clean(value),
            bias: vec![0.0; n],
            rho,
            successes: 0,
            failures: 0,
            rng: seed,
            d: Vec::new(),
            second: false,
            asked: Vec::new(),
        }
    }

    pub fn best(&self) -> (&[f64], f64) {
        (&self.x, self.value)
    }

    pub fn rho(&self) -> f64 {
        self.rho
    }

    pub fn converged(&self) -> bool {
        self.rho < Self::MIN_RHO
    }

    /// The one point of the next wave.
    pub fn ask(&mut self) -> Vec<Vec<f64>> {
        let n = self.x.len();
        if !self.second {
            let mut rng = Rng::new(self.rng);
            self.d = (0..n)
                .map(|i| self.bias[i] + self.rho * gauss(&mut rng))
                .collect();
            self.rng = rng.0;
        }
        let sign = if self.second { -1.0 } else { 1.0 };
        let mut p: Vec<f64> = (0..n).map(|i| self.x[i] + sign * self.d[i]).collect();
        clamp_unit(&mut p);
        self.asked = p.clone();
        vec![p]
    }

    /// Takes the value of the point last asked for.
    pub fn tell(&mut self, values: &[f64]) {
        let n = self.x.len();
        let v = clean(values[0]);
        if v < self.value {
            let step: Vec<f64> = (0..n).map(|i| self.asked[i] - self.x[i]).collect();
            for i in 0..n {
                self.bias[i] = if self.second {
                    self.bias[i] + 0.4 * step[i]
                } else {
                    0.2 * self.bias[i] + 0.4 * step[i]
                };
            }
            self.x = self.asked.clone();
            self.value = v;
            self.successes += 1;
            self.failures = 0;
            self.second = false;
        } else if !self.second {
            self.second = true;
            return;
        } else {
            for b in &mut self.bias {
                *b *= 0.5;
            }
            self.failures += 1;
            self.successes = 0;
            self.second = false;
        }
        if self.successes >= Self::MAX_SUCCESSES {
            self.rho *= 2.0;
            self.successes = 0;
        }
        if self.failures >= Self::MAX_FAILURES {
            self.rho *= 0.5;
            self.failures = 0;
        }
    }
}

// -------------------------------------------------------------------------------- the hybrid

/// What polishes the best point CMA-ES found.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum LocalSearch {
    /// Nothing: the best point of the evolution strategy is the answer.
    None,
    #[default]
    NelderMead,
    SolisWets,
    /// Nelder-Mead for the first half of the polishing waves, then Solis-Wets from its best.
    Both,
}

/// Settings of the hybrid.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct HybridConfig {
    /// Waves of the evolution strategy, restarts included.
    pub generations: usize,
    /// Restarts with a doubled population after a run stops.
    pub restarts: usize,
    /// The first population, or `4 + floor(3 ln n)`.
    pub population: Option<usize>,
    /// The first step size, as a fraction of each parameter's range.
    pub sigma: f64,
    pub local_search: LocalSearch,
    /// Waves of the local search.
    pub polish_waves: usize,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
enum Phase {
    Global,
    NelderMead,
    SolisWets,
    Done,
}

/// IPOP-CMA-ES followed by Nelder-Mead and/or Solis-Wets from its best point, over the `free`
/// dimensions of a unit cube (the others stay at one half).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Hybrid {
    config: HybridConfig,
    dims: usize,
    free: Vec<usize>,
    rng: u64,
    phase: Phase,
    cma: Cma,
    restart: usize,
    global_waves: usize,
    polish_done: usize,
    polish_limit_nm: usize,
    nm: Option<NelderMead>,
    sw: Option<SolisWets>,
    best: Vec<f64>,
    best_value: Option<f64>,
    /// The unit points of the batch last asked for, in the order asked.
    pending: Vec<Vec<f64>>,
    /// Why each run of the evolution strategy ended.
    pub stops: Vec<String>,
}

impl Hybrid {
    /// `dims` is the number of parameters, `free` the indices among them that can vary.
    pub fn new(config: HybridConfig, dims: usize, free: Vec<usize>, seed: u64) -> Hybrid {
        let mut rng = Rng::new(seed ^ 0xC3A5_C85C_97CB_3127);
        let n = free.len().max(1);
        let lambda = config.population.unwrap_or_else(|| Cma::default_lambda(n));
        let mean: Vec<f64> = (0..n).map(|_| 0.2 + 0.6 * rng.next_f64()).collect();
        let cma = Cma::new(n, mean, config.sigma, lambda);
        Hybrid {
            polish_limit_nm: match config.local_search {
                LocalSearch::Both => config.polish_waves / 2,
                _ => config.polish_waves,
            },
            config,
            dims,
            free,
            rng: rng.0,
            phase: Phase::Global,
            cma,
            restart: 0,
            global_waves: 0,
            polish_done: 0,
            nm: None,
            sw: None,
            best: vec![0.5; dims],
            best_value: None,
            pending: Vec::new(),
            stops: Vec::new(),
        }
    }

    /// Whether the search has nothing more to ask.
    pub fn finished(&self) -> bool {
        self.phase == Phase::Done
    }

    /// The best unit point seen and its value.
    pub fn best(&self) -> Option<(&[f64], f64)> {
        self.best_value.map(|v| (self.best.as_slice(), v))
    }

    /// What the search is doing, for the calibration's summary.
    pub fn phase_name(&self) -> &'static str {
        match self.phase {
            Phase::Global => "evolution strategy",
            Phase::NelderMead => "Nelder-Mead polish",
            Phase::SolisWets => "Solis-Wets polish",
            Phase::Done => "done",
        }
    }

    pub fn restarts_used(&self) -> usize {
        self.restart
    }

    fn full(&self, partial: &[f64]) -> Vec<f64> {
        let mut x = vec![0.5; self.dims];
        for (k, &i) in self.free.iter().enumerate() {
            x[i] = partial[k];
        }
        x
    }

    fn partial(&self, full: &[f64]) -> Vec<f64> {
        self.free.iter().map(|&i| full[i]).collect()
    }

    /// The unit points of the next wave.
    pub fn ask(&mut self) -> Vec<Vec<f64>> {
        let partial = match self.phase {
            Phase::Global => {
                let mut rng = Rng::new(self.rng);
                let points = self.cma.ask(&mut rng);
                self.rng = rng.0;
                points
            }
            Phase::NelderMead => self.nm.as_mut().expect("polish started").ask(),
            Phase::SolisWets => self.sw.as_mut().expect("polish started").ask(),
            Phase::Done => Vec::new(),
        };
        self.pending = partial.iter().map(|p| self.full(p)).collect();
        self.pending.clone()
    }

    /// Takes the values of the points last asked for.
    pub fn tell(&mut self, values: &[f64]) {
        for (p, &v) in self.pending.iter().zip(values) {
            let v = clean(v);
            if self.best_value.is_none_or(|b| v < b) {
                self.best = p.clone();
                self.best_value = Some(v);
            }
        }
        match self.phase {
            Phase::Global => {
                self.cma.tell(values);
                self.global_waves += 1;
                let stop = self.cma.stopped();
                let out_of_waves = self.global_waves >= self.config.generations;
                if let Some(why) = stop {
                    self.stops.push(why.to_owned());
                    if self.restart < self.config.restarts && !out_of_waves {
                        self.restart += 1;
                        let lambda = (self.cma.lambda() * 2).min(4096);
                        let n = self.free.len().max(1);
                        let mut rng = Rng::new(self.rng);
                        let mean: Vec<f64> = (0..n).map(|_| 0.1 + 0.8 * rng.next_f64()).collect();
                        self.rng = rng.0;
                        self.cma = Cma::new(n, mean, self.config.sigma, lambda);
                        return;
                    }
                }
                if stop.is_some() || out_of_waves {
                    self.start_polish();
                }
            }
            Phase::NelderMead => {
                let nm = self.nm.as_mut().expect("polish started");
                nm.tell(values);
                self.polish_done += 1;
                let nm_done = nm.converged() || self.polish_done >= self.polish_limit_nm;
                if nm_done {
                    if self.config.local_search == LocalSearch::Both
                        && self.polish_done < self.config.polish_waves
                    {
                        self.start_solis_wets();
                    } else {
                        self.phase = Phase::Done;
                    }
                }
            }
            Phase::SolisWets => {
                let sw = self.sw.as_mut().expect("polish started");
                sw.tell(values);
                self.polish_done += 1;
                if sw.converged() || self.polish_done >= self.config.polish_waves {
                    self.phase = Phase::Done;
                }
            }
            Phase::Done => {}
        }
    }

    fn start_polish(&mut self) {
        match self.config.local_search {
            LocalSearch::None => self.phase = Phase::Done,
            _ if self.config.polish_waves == 0 || self.best_value.is_none() => {
                self.phase = Phase::Done
            }
            LocalSearch::NelderMead | LocalSearch::Both => {
                let start = self.partial(&self.best.clone());
                self.nm = Some(NelderMead::new(&start, 0.05));
                self.phase = Phase::NelderMead;
            }
            LocalSearch::SolisWets => self.start_solis_wets(),
        }
    }

    fn start_solis_wets(&mut self) {
        let start = self.partial(&self.best.clone());
        let value = self.best_value.unwrap_or(1e300);
        self.sw = Some(SolisWets::new(start, value, 0.05, self.rng ^ 0x9E37_79B9));
        self.phase = Phase::SolisWets;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn rosenbrock(x: &[f64]) -> f64 {
        // On the cube mapped to [-2, 2]; the minimum is at the unit point 0.75 each.
        let y: Vec<f64> = x.iter().map(|v| -2.0 + 4.0 * v).collect();
        y.windows(2)
            .map(|w| 100.0 * (w[1] - w[0] * w[0]).powi(2) + (1.0 - w[0]).powi(2))
            .sum()
    }

    fn rastrigin(x: &[f64]) -> f64 {
        // On [-5.12, 5.12]; the minimum 0 is at the unit point 0.5 each.
        x.iter()
            .map(|v| {
                let y = -5.12 + 10.24 * v;
                10.0 + y * y - 10.0 * strict::cos(2.0 * std::f64::consts::PI * y)
            })
            .sum()
    }

    fn sphere(x: &[f64]) -> f64 {
        x.iter().map(|v| (v - 0.3).powi(2)).sum()
    }

    #[test]
    fn jacobi_finds_the_eigenpairs_of_a_symmetric_matrix() {
        let a = vec![
            vec![4.0, 1.0, 0.5],
            vec![1.0, 3.0, 0.25],
            vec![0.5, 0.25, 2.0],
        ];
        let (values, vectors) = jacobi_eigen(&a);
        for j in 0..3 {
            for i in 0..3 {
                let av: f64 = (0..3).map(|k| a[i][k] * vectors[k][j]).sum();
                assert!((av - values[j] * vectors[i][j]).abs() < 1e-12);
            }
        }
        let trace: f64 = values.iter().sum();
        assert!((trace - 9.0).abs() < 1e-12);
        // The eigenvectors are orthonormal.
        for p in 0..3 {
            for q in 0..3 {
                let dot: f64 = (0..3).map(|k| vectors[k][p] * vectors[k][q]).sum();
                assert!((dot - if p == q { 1.0 } else { 0.0 }).abs() < 1e-12);
            }
        }
    }

    fn run_cma(f: impl Fn(&[f64]) -> f64, n: usize, lambda: usize, waves: usize, seed: u64) -> f64 {
        let mut rng = Rng::new(seed);
        let mut cma = Cma::new(n, vec![0.5 + 0.2; n], 0.3, lambda);
        let mut best = f64::INFINITY;
        for _ in 0..waves {
            let pts = cma.ask(&mut rng);
            let vals: Vec<f64> = pts.iter().map(|p| f(p)).collect();
            best = vals.iter().cloned().fold(best, f64::min);
            cma.tell(&vals);
            if cma.stopped().is_some() {
                break;
            }
        }
        best
    }

    #[test]
    fn cma_es_solves_the_sphere_and_rosenbrock() {
        assert!(run_cma(sphere, 5, 12, 200, 1) < 1e-10);
        assert!(run_cma(rosenbrock, 4, 12, 600, 2) < 1e-3);
    }

    #[test]
    fn a_larger_population_finds_the_rastrigin_basin() {
        // Rastrigin has many local minima; the population of an IPOP restart is what finds
        // the global one (Auger and Hansen 2005).
        let best = run_cma(rastrigin, 4, 200, 300, 3);
        assert!(best < 1e-6, "{best}");
    }

    #[test]
    fn nelder_mead_minimizes_the_sphere_and_rosenbrock() {
        let run = |f: fn(&[f64]) -> f64, start: Vec<f64>, waves: usize| {
            let mut nm = NelderMead::new(&start, 0.1);
            for _ in 0..waves {
                let pts = nm.ask();
                let vals: Vec<f64> = pts.iter().map(|p| f(p)).collect();
                nm.tell(&vals);
                if nm.converged() {
                    break;
                }
            }
            nm.best().1
        };
        assert!(run(sphere, vec![0.9, 0.9, 0.9], 400) < 1e-12);
        // The two-dimensional Rosenbrock valley, from a start near it.
        assert!(run(rosenbrock, vec![0.6, 0.55], 800) < 1e-8);
    }

    #[test]
    fn nelder_mead_stays_in_the_cube_and_orders_non_finite_values_last() {
        let mut nm = NelderMead::new(&[0.98, 0.5], 0.1);
        let mut first = true;
        for _ in 0..30 {
            let pts = nm.ask();
            assert!(pts.iter().flatten().all(|v| (0.0..=1.0).contains(v)));
            let vals: Vec<f64> = pts
                .iter()
                .map(|p| {
                    if first && p[0] > 0.97 {
                        f64::NAN
                    } else {
                        sphere(p)
                    }
                })
                .collect();
            first = false;
            nm.tell(&vals);
        }
        assert!(nm.best().1 < 1e-3);
    }

    #[test]
    fn solis_wets_descends_and_adapts_its_step() {
        let start = vec![0.9, 0.9, 0.9];
        let mut sw = SolisWets::new(start.clone(), sphere(&start), 0.1, 7);
        for _ in 0..3000 {
            let p = sw.ask();
            sw.tell(&[sphere(&p[0])]);
            if sw.converged() {
                break;
            }
        }
        assert!(sw.best().1 < 1e-8, "{}", sw.best().1);
        // The step shrank as it closed in.
        assert!(sw.rho() < 0.1);
    }

    #[test]
    fn solis_wets_is_seeded() {
        let go = |seed| {
            let mut sw = SolisWets::new(vec![0.9, 0.1], sphere(&[0.9, 0.1]), 0.1, seed);
            for _ in 0..40 {
                let p = sw.ask();
                sw.tell(&[sphere(&p[0])]);
            }
            sw.best().0.to_vec()
        };
        assert_eq!(go(5), go(5));
        assert_ne!(go(5), go(6));
    }

    fn hybrid_config(local: LocalSearch) -> HybridConfig {
        HybridConfig {
            generations: 40,
            restarts: 2,
            population: Some(10),
            sigma: 0.3,
            local_search: local,
            polish_waves: 60,
        }
    }

    fn run_hybrid(local: LocalSearch, seed: u64) -> (f64, Vec<String>, Vec<Vec<f64>>) {
        let mut h = Hybrid::new(hybrid_config(local), 3, vec![0, 1, 2], seed);
        let mut asked = Vec::new();
        let mut guard = 0;
        while !h.finished() && guard < 200 {
            let pts = h.ask();
            let vals: Vec<f64> = pts.iter().map(|p| rosenbrock(p)).collect();
            asked.push(pts[0].clone());
            h.tell(&vals);
            guard += 1;
        }
        (h.best().unwrap().1, h.stops.clone(), asked)
    }

    #[test]
    fn the_hybrid_polishes_what_the_evolution_strategy_found() {
        let (plain, _, _) = run_hybrid(LocalSearch::None, 11);
        let (nm, _, _) = run_hybrid(LocalSearch::NelderMead, 11);
        let (sw, _, _) = run_hybrid(LocalSearch::SolisWets, 11);
        let (both, _, _) = run_hybrid(LocalSearch::Both, 11);
        for v in [nm, sw, both] {
            assert!(
                v <= plain,
                "polishing never makes the best worse: {v} against {plain}"
            );
        }
        // Rosenbrock's valley is slow to the end: the polish gets well past the strategy.
        assert!(nm < 0.05 && both < 0.5, "{nm} {both}");
    }

    #[test]
    fn the_hybrid_is_deterministic_and_resumes_from_saved_state() {
        let (a, _, pa) = run_hybrid(LocalSearch::Both, 21);
        let (b, _, pb) = run_hybrid(LocalSearch::Both, 21);
        assert_eq!(a, b);
        assert_eq!(pa, pb);
        let (c, _, pc) = run_hybrid(LocalSearch::Both, 22);
        assert_ne!(pa, pc);
        let _ = c;
        // Stopped after every wave and read back from JSON, it asks for the same points.
        let mut h = Hybrid::new(hybrid_config(LocalSearch::Both), 3, vec![0, 1, 2], 21);
        let mut asked = Vec::new();
        let mut guard = 0;
        while !h.finished() && guard < 200 {
            let pts = h.ask();
            let vals: Vec<f64> = pts.iter().map(|p| rosenbrock(p)).collect();
            asked.push(pts[0].clone());
            h.tell(&vals);
            h = serde_json::from_str(&serde_json::to_string(&h).unwrap()).unwrap();
            guard += 1;
        }
        assert_eq!(asked, pa);
        assert_eq!(h.best().unwrap().1, a);
    }

    #[test]
    fn a_stopped_run_restarts_with_a_doubled_population() {
        // A flat function stops each run on "the best values have stopped changing".
        let mut h = Hybrid::new(
            HybridConfig {
                generations: 100,
                restarts: 2,
                population: Some(6),
                sigma: 0.3,
                local_search: LocalSearch::None,
                polish_waves: 0,
            },
            2,
            vec![0, 1],
            3,
        );
        let mut sizes = Vec::new();
        for _ in 0..100 {
            if h.finished() {
                break;
            }
            let pts = h.ask();
            sizes.push(pts.len());
            h.tell(&vec![1.0; pts.len()]);
        }
        assert_eq!(h.restarts_used(), 2);
        assert!(sizes.contains(&6) && sizes.contains(&12) && sizes.contains(&24));
        assert_eq!(h.stops.len(), 3);
        assert!(h.finished());
    }

    #[test]
    fn dimensions_that_cannot_vary_stay_at_one_half() {
        let mut h = Hybrid::new(hybrid_config(LocalSearch::NelderMead), 3, vec![0, 2], 4);
        for _ in 0..80 {
            if h.finished() {
                break;
            }
            let pts = h.ask();
            assert!(pts.iter().all(|p| p.len() == 3 && p[1] == 0.5));
            let vals: Vec<f64> = pts.iter().map(|p| sphere(&[p[0], p[2]])).collect();
            h.tell(&vals);
        }
        assert!(h.best().unwrap().1 < 1e-6);
    }
}

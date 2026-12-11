//! Measures of two nodes or two layers: overlaps, and
//! the Spearman correlation between layers' node strengths (Baggio et al. 2016, equation 1).
//!
//! A pair is two different nodes, whichever way their links lead; a link from a node to itself
//! makes no pair.

use crate::network::{Direction, Error, Method, Multiplex};

impl Multiplex {
    /// `multiplex:pair-overlap`: the number of layers in which the two nodes are linked.
    pub fn pair_overlap(&self, a: usize, b: usize) -> usize {
        if a == b {
            return 0;
        }
        self.layers
            .iter()
            .filter(|layer| {
                layer
                    .edges
                    .iter()
                    .any(|e| (e.from == a && e.to == b) || (e.from == b && e.to == a))
            })
            .count()
    }

    /// `multiplex:layer-overlap`: the Jaccard overlap of two layers' linked pairs: the pairs
    /// linked in both over the pairs linked in either; 0 when neither layer has a pair.
    pub fn layer_overlap(&self, alpha: usize, beta: usize) -> f64 {
        let (a, b) = (self.pairs(alpha), self.pairs(beta));
        let (mut i, mut j, mut both) = (0, 0, 0usize);
        while i < a.len() && j < b.len() {
            match a[i].cmp(&b[j]) {
                std::cmp::Ordering::Less => i += 1,
                std::cmp::Ordering::Greater => j += 1,
                std::cmp::Ordering::Equal => {
                    both += 1;
                    i += 1;
                    j += 1;
                }
            }
        }
        let either = a.len() + b.len() - both;
        if either == 0 {
            return 0.0;
        }
        both as f64 / either as f64
    }

    /// `multiplex:edge-overlap`: the share of linked pairs that are linked in more than one
    /// layer; 0 when no pair is linked.
    pub fn edge_overlap(&self) -> f64 {
        let mut all: Vec<(usize, usize)> = Vec::new();
        for layer in 0..self.layers.len() {
            all.extend(self.pairs(layer));
        }
        all.sort_unstable();
        let (mut linked, mut repeated) = (0usize, 0usize);
        let mut start = 0;
        while start < all.len() {
            let mut end = start + 1;
            while end < all.len() && all[end] == all[start] {
                end += 1;
            }
            linked += 1;
            if end - start > 1 {
                repeated += 1;
            }
            start = end;
        }
        if linked == 0 {
            return 0.0;
        }
        repeated as f64 / linked as f64
    }

    /// `multiplex:layer-correlation`: the Spearman correlation, over all the context's nodes,
    /// of their strengths in layer `alpha` (direction `p`) and in layer `beta` (direction `q`),
    /// by the context's method ([`spearman`]). An error when it has no definition: a layer in
    /// which every node has the same strength, or fewer than two nodes.
    pub fn layer_correlation(
        &self,
        alpha: usize,
        beta: usize,
        p: Direction,
        q: Direction,
    ) -> Result<f64, Error> {
        let rho = spearman(
            &self.layer_strengths(alpha, p),
            &self.layer_strengths(beta, q),
            self.method,
        );
        if rho.is_nan() {
            return Err(Error::Undefined(format!(
                "the correlation of \"{}\" and \"{}\" has no definition: in one of them every node has the same strength",
                self.layers[alpha].name, self.layers[beta].name
            )));
        }
        Ok(rho)
    }

    /// `multiplex:correlation-matrix`: [`Multiplex::layer_correlation`] for every two layers,
    /// as rows in layer order; NaN where it has no definition.
    pub fn correlation_matrix(&self, p: Direction, q: Direction) -> Vec<Vec<f64>> {
        let layers = self.layers.len();
        // Each layer's ranks once, and whether its strengths are all the same.
        let rows: Vec<Option<Vec<f64>>> = (0..layers).map(|l| self.ranks(l, p)).collect();
        let columns: Vec<Option<Vec<f64>>> = if p == q {
            rows.clone()
        } else {
            (0..layers).map(|l| self.ranks(l, q)).collect()
        };
        rows.iter()
            .map(|row| {
                columns
                    .iter()
                    .map(|column| match (row, column) {
                        (Some(x), Some(y)) => correlate_ranks(x, y, self.method),
                        _ => f64::NAN,
                    })
                    .collect()
            })
            .collect()
    }

    /// The layer's linked pairs, each once with its smaller node first, sorted.
    fn pairs(&self, layer: usize) -> Vec<(usize, usize)> {
        let mut pairs: Vec<(usize, usize)> = self.layers[layer]
            .edges
            .iter()
            .filter(|e| e.from != e.to)
            .map(|e| (e.from.min(e.to), e.from.max(e.to)))
            .collect();
        pairs.sort_unstable();
        pairs.dedup();
        pairs
    }

    /// The average ranks of the nodes' strengths in a layer; `None` when they are all the same
    /// or there are fewer than two nodes.
    fn ranks(&self, layer: usize, direction: Direction) -> Option<Vec<f64>> {
        let strengths = self.layer_strengths(layer, direction);
        varies(&strengths).then(|| average_ranks(&strengths))
    }
}

fn varies(values: &[f64]) -> bool {
    values.len() >= 2 && values.iter().any(|&v| v != values[0])
}

/// Each value's rank, from 1 for the smallest; equal values share the average of the ranks
/// they span, so a rank is a whole number or a whole number and a half.
pub fn average_ranks(values: &[f64]) -> Vec<f64> {
    let mut order: Vec<usize> = (0..values.len()).collect();
    order.sort_by(|&a, &b| {
        values[a]
            .partial_cmp(&values[b])
            .expect("strengths are numbers")
    });
    let mut ranks = vec![0.0; values.len()];
    let mut first = 0;
    while first < order.len() {
        let mut last = first;
        while last + 1 < order.len() && values[order[last + 1]] == values[order[first]] {
            last += 1;
        }
        let rank = ((first + 1) + (last + 1)) as f64 / 2.0;
        for &place in &order[first..=last] {
            ranks[place] = rank;
        }
        first = last + 1;
    }
    ranks
}

/// The Spearman correlation of two lists of the same length, by average ranks. NaN when it has
/// no definition: fewer than two values, or a list whose values are all the same.
///
/// - [`Method::PearsonOnRanks`]: Σ (r − m)(s − m) / √(Σ (r − m)² · Σ (s − m)²), with r and s
///   the ranks and m = (N + 1) / 2 their mean, each sum taken in node order.
/// - [`Method::NoTiesFormula`]: 1 − 6 Σ (r − s)² / (N (N² − 1)).
///
/// Ranks are multiples of a half, so every sum is exact. The product under the root can round
/// (beyond about a thousand nodes), in the same way in every implementation. A perfect
/// correlation still comes out as exactly 1 or −1: the three sums are then the same size, and
/// the square root of a rounded square is the number itself in binary floating point.
pub fn spearman(x: &[f64], y: &[f64], method: Method) -> f64 {
    assert_eq!(x.len(), y.len(), "one value per node in each list");
    if !varies(x) || !varies(y) {
        return f64::NAN;
    }
    correlate_ranks(&average_ranks(x), &average_ranks(y), method)
}

fn correlate_ranks(r: &[f64], s: &[f64], method: Method) -> f64 {
    let n = r.len() as f64;
    match method {
        Method::PearsonOnRanks => {
            let mean = (n + 1.0) / 2.0;
            let (mut rs, mut rr, mut ss) = (0.0, 0.0, 0.0);
            for (&r, &s) in r.iter().zip(s) {
                rs += (r - mean) * (s - mean);
                rr += (r - mean) * (r - mean);
                ss += (s - mean) * (s - mean);
            }
            rs / (rr * ss).sqrt()
        }
        Method::NoTiesFormula => {
            let mut squares = 0.0;
            for (&r, &s) in r.iter().zip(s) {
                squares += (r - s) * (r - s);
            }
            1.0 - (6.0 * squares) / (n * (n * n - 1.0))
        }
    }
}

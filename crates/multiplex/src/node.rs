//! Measures of one node across the layers.
//!
//! Write k for a node's number of links in a layer and s for its strength there (the sum of its
//! links' weights), each in the direction asked for. A node is a place in who order; the
//! engine checks that it is in the context before calling.

use crate::network::{Direction, Multiplex, counted};

impl Multiplex {
    /// Every node's number of layers it is active in: `multiplex:layer-count` for each node.
    pub fn layer_counts(&self, direction: Direction) -> Vec<usize> {
        let n = self.who.len();
        let mut counts = vec![0; n];
        for (place, &flag) in self.active(direction).iter().enumerate() {
            if flag {
                counts[place % n] += 1;
            }
        }
        counts
    }

    /// `multiplex:layer-count`: the number of layers in which the node has at least one link.
    pub fn layer_count(&self, node: usize, direction: Direction) -> usize {
        (0..self.layers.len())
            .filter(|&l| self.layer_degree(node, l, direction) > 0)
            .count()
    }

    /// `multiplex:degree`: the overlapping degree, the node's links summed over the layers.
    pub fn degree(&self, node: usize, direction: Direction) -> u64 {
        (0..self.layers.len())
            .map(|l| self.layer_degree(node, l, direction))
            .sum()
    }

    /// `multiplex:aggregate-degree`: the number of other nodes the node is linked with in any
    /// layer.
    pub fn aggregate_degree(&self, node: usize, direction: Direction) -> usize {
        let mut neighbors: Vec<usize> = Vec::new();
        for layer in &self.layers {
            for edge in &layer.edges {
                if edge.from == edge.to {
                    continue;
                }
                let leads_out = edge.from == node;
                let leads_in = edge.to == node;
                let counts = if !layer.directed {
                    leads_out || leads_in
                } else {
                    match direction {
                        Direction::Out => leads_out,
                        Direction::In => leads_in,
                        Direction::Any => leads_out || leads_in,
                    }
                };
                if counts {
                    neighbors.push(if leads_out { edge.to } else { edge.from });
                }
            }
        }
        neighbors.sort_unstable();
        neighbors.dedup();
        neighbors.len()
    }

    /// `multiplex:strength`: the sum of the weights of the node's links in one layer, in link
    /// order.
    pub fn strength(&self, node: usize, layer: usize, direction: Direction) -> f64 {
        let layer = &self.layers[layer];
        let mut sum = 0.0;
        for edge in &layer.edges {
            let (first, second) = counted(edge, layer.directed, direction);
            if first == node || second == Some(node) {
                sum += edge.weight;
            }
        }
        sum
    }

    /// `multiplex:strengths`: the node's strength in each layer, in layer order.
    pub fn strengths(&self, node: usize, direction: Direction) -> Vec<f64> {
        (0..self.layers.len())
            .map(|l| self.strength(node, l, direction))
            .collect()
    }

    /// `multiplex:participation`: how evenly the node's links spread over the layers
    /// (Battiston, Nicosia and Latora 2014): L/(L − 1) · (1 − Σ (k/o)²), with o the sum of the
    /// k. It is 1 when every layer holds the same number of the node's links and 0 when one
    /// layer holds them all, when the node has none, or when there is one layer.
    ///
    /// Computed as L · (o² − Σ k²) / ((L − 1) · o²): whole numbers and one division, so the
    /// closed forms come out exactly.
    pub fn participation(&self, node: usize, direction: Direction) -> f64 {
        let degrees: Vec<f64> = (0..self.layers.len())
            .map(|l| self.layer_degree(node, l, direction) as f64)
            .collect();
        participation_coefficient(&degrees)
    }

    /// `multiplex:weighted-participation`: the same with strengths in place of link counts.
    /// It is meant for weights that are not negative; with negative ones it can leave the
    /// range from 0 to 1.
    pub fn weighted_participation(&self, node: usize, direction: Direction) -> f64 {
        participation_coefficient(&self.strengths(node, direction))
    }

    /// Shannon diversity of the node's links across the layers, using natural logarithms.
    pub fn shannon_diversity(&self, node: usize, direction: Direction) -> f64 {
        shannon_diversity(&self.layer_degrees(node, direction))
    }

    /// Simpson diversity of the node's links across the layers: `1 - sum(p^2)`.
    pub fn simpson_diversity(&self, node: usize, direction: Direction) -> f64 {
        simpson_diversity(&self.layer_degrees(node, direction))
    }

    /// Pielou's evenness of the node's links across the non-empty layers.
    pub fn evenness(&self, node: usize, direction: Direction) -> f64 {
        evenness(&self.layer_degrees(node, direction))
    }

    /// `multiplex:removed?`: whether a removal took the node out.
    pub fn is_removed(&self, node: usize) -> bool {
        self.removed[node]
    }

    fn layer_degree(&self, node: usize, layer: usize, direction: Direction) -> u64 {
        let layer = &self.layers[layer];
        let mut count = 0;
        for edge in &layer.edges {
            let (first, second) = counted(edge, layer.directed, direction);
            if first == node || second == Some(node) {
                count += 1;
            }
        }
        count
    }

    fn layer_degrees(&self, node: usize, direction: Direction) -> Vec<f64> {
        (0..self.layers.len())
            .map(|l| self.layer_degree(node, l, direction) as f64)
            .collect()
    }
}

/// L · (o² − Σ x²) / ((L − 1) · o²) for one value per layer, summed in layer order; 0 when the
/// values sum to 0 or there are fewer than two layers.
pub(crate) fn participation_coefficient(values: &[f64]) -> f64 {
    let layers = values.len() as f64;
    let mut total = 0.0;
    let mut squares = 0.0;
    for &x in values {
        total += x;
        squares += x * x;
    }
    if values.len() < 2 || total == 0.0 {
        return 0.0;
    }
    (layers * (total * total - squares)) / ((layers - 1.0) * (total * total))
}

/// Shannon diversity, `-Σ p ln(p)`, for non-negative category abundances.
///
/// Zero-abundance categories do not contribute. Negative or non-finite abundances return `NaN`;
/// an empty or all-zero sample returns 0.
pub fn shannon_diversity(values: &[f64]) -> f64 {
    let total: f64 = values.iter().sum();
    if !values
        .iter()
        .all(|&value| value.is_finite() && value >= 0.0)
    {
        return f64::NAN;
    }
    if total == 0.0 {
        return 0.0;
    }
    if !total.is_finite() {
        return f64::NAN;
    }
    values
        .iter()
        .filter(|&&value| value > 0.0)
        .map(|&value| {
            let p = value / total;
            -p * p.ln()
        })
        .sum()
}

/// Simpson diversity, `1 - Σ p²` (the Gini-Simpson index, the with-replacement form; not
/// Simpson's unbiased `1 - Σ n(n-1) / (N(N-1))`), for non-negative category abundances.
///
/// Negative or non-finite abundances return `NaN`; an empty or all-zero sample returns 0.
pub fn simpson_diversity(values: &[f64]) -> f64 {
    let total: f64 = values.iter().sum();
    if !values
        .iter()
        .all(|&value| value.is_finite() && value >= 0.0)
    {
        return f64::NAN;
    }
    if total == 0.0 {
        return 0.0;
    }
    if !total.is_finite() {
        return f64::NAN;
    }
    1.0 - values
        .iter()
        .map(|&value| {
            let p = value / total;
            p * p
        })
        .sum::<f64>()
}

/// Pielou's evenness, Shannon diversity divided by `ln(S)`, where `S` is the number of
/// positive-abundance categories (Pielou 1966). A sample with fewer than two occupied categories
/// returns 0; negative or non-finite abundances return `NaN`.
pub fn evenness(values: &[f64]) -> f64 {
    if !values
        .iter()
        .all(|&value| value.is_finite() && value >= 0.0)
    {
        return f64::NAN;
    }
    let occupied = values.iter().filter(|&&value| value > 0.0).count();
    if occupied < 2 {
        return 0.0;
    }
    shannon_diversity(values) / (occupied as f64).ln()
}

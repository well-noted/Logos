//! Networks of assemblages from their Brainerd-Robinson similarities
//! (docs/archaeology-similarity.md).
//!
//! The assemblages are the nodes. Two are joined when their coefficient is at least a
//! threshold, or, with no threshold, every pair with a coefficient is joined and the
//! coefficient is the weight of the tie (Peeples and Roberts 2013, "To binarize or not to
//! binarize: relational data and the construction of archaeological networks", *Journal of
//! Archaeological Science* 40(7): 3001-3010, compare the two). A tie's weight is the
//! coefficient over 200, so it runs from 0 to 1. Assemblages with no artifacts have no
//! coefficient and no ties.

use super::brainerd_robinson_matrix;

/// A tie between two assemblages (by their place in the list, `a < b`).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Tie {
    pub a: usize,
    pub b: usize,
    /// The Brainerd-Robinson coefficient, 0 to 200.
    pub coefficient: f64,
    /// The coefficient over 200.
    pub weight: f64,
}

/// What a network of assemblages says about each of them.
#[derive(Debug, Clone, PartialEq)]
pub struct Network {
    pub ties: Vec<Tie>,
    /// The number of ties of each assemblage.
    pub degree: Vec<usize>,
    /// The sum of the weights of its ties.
    pub strength: Vec<f64>,
    /// Each assemblage's connected component, numbered from 0 in order of first appearance.
    pub component: Vec<usize>,
}

/// The network of `assemblages` (rows of counts of the same types). `threshold` is a
/// coefficient from 0 to 200: pairs below it are not joined; `None` joins every pair that has
/// a coefficient (a weighted network).
///
/// Panics as `brainerd_robinson_matrix` does, on counts that are negative or not finite or on
/// rows of different lengths.
pub fn network(assemblages: &[Vec<f64>], threshold: Option<f64>) -> Network {
    let matrix = brainerd_robinson_matrix(assemblages);
    let n = assemblages.len();
    let mut ties = Vec::new();
    for (a, row) in matrix.iter().enumerate() {
        for (b, &coefficient) in row.iter().enumerate().skip(a + 1) {
            if coefficient.is_nan() || threshold.is_some_and(|t| coefficient < t) {
                continue;
            }
            ties.push(Tie {
                a,
                b,
                coefficient,
                weight: coefficient / 200.0,
            });
        }
    }
    let mut degree = vec![0; n];
    let mut strength = vec![0.0; n];
    // Components by union-find over the ties, in the order of the ties.
    let mut parent: Vec<usize> = (0..n).collect();
    fn find(parent: &mut [usize], mut x: usize) -> usize {
        while parent[x] != x {
            parent[x] = parent[parent[x]];
            x = parent[x];
        }
        x
    }
    for t in &ties {
        degree[t.a] += 1;
        degree[t.b] += 1;
        strength[t.a] += t.weight;
        strength[t.b] += t.weight;
        let (ra, rb) = (find(&mut parent, t.a), find(&mut parent, t.b));
        if ra != rb {
            parent[ra.max(rb)] = ra.min(rb);
        }
    }
    let mut label = vec![usize::MAX; n];
    let mut next = 0;
    let component = (0..n)
        .map(|i| {
            let root = find(&mut parent, i);
            if label[root] == usize::MAX {
                label[root] = next;
                next += 1;
            }
            label[root]
        })
        .collect();
    Network {
        ties,
        degree,
        strength,
        component,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn rows() -> Vec<Vec<f64>> {
        // Two groups of alike assemblages, and one empty.
        vec![
            vec![90.0, 10.0, 0.0],
            vec![80.0, 20.0, 0.0],
            vec![0.0, 10.0, 90.0],
            vec![0.0, 20.0, 80.0],
            vec![0.0, 0.0, 0.0],
        ]
    }

    #[test]
    fn a_threshold_joins_the_alike_and_leaves_the_rest() {
        let n = network(&rows(), Some(150.0));
        // BR(0,1) = 200 - (10 + 10) = 180; BR(2,3) = 180; across groups it is low.
        assert_eq!(n.ties.len(), 2);
        assert_eq!(
            (n.ties[0].a, n.ties[0].b, n.ties[0].coefficient),
            (0, 1, 180.0)
        );
        assert_eq!((n.ties[1].a, n.ties[1].b), (2, 3));
        assert_eq!(n.degree, vec![1, 1, 1, 1, 0]);
        assert_eq!(n.component, vec![0, 0, 1, 1, 2]);
        assert!((n.strength[0] - 0.9).abs() < 1e-12);
    }

    #[test]
    fn with_no_threshold_every_pair_with_a_coefficient_is_a_weighted_tie() {
        let n = network(&rows(), None);
        // Four non-empty assemblages: six pairs; the empty one has none.
        assert_eq!(n.ties.len(), 6);
        assert_eq!(n.degree, vec![3, 3, 3, 3, 0]);
        assert_eq!(n.component, vec![0, 0, 0, 0, 1]);
        assert!(n.ties.iter().all(|t| (0.0..=1.0).contains(&t.weight)));
    }

    #[test]
    fn a_threshold_of_two_hundred_joins_identical_profiles_only() {
        let same = vec![vec![1.0, 3.0], vec![2.0, 6.0], vec![3.0, 1.0]];
        let n = network(&same, Some(200.0));
        assert_eq!(n.ties.len(), 1);
        assert_eq!(
            (n.ties[0].a, n.ties[0].b, n.ties[0].coefficient),
            (0, 1, 200.0)
        );
        assert_eq!(n.component, vec![0, 0, 1]);
    }

    #[test]
    fn no_assemblages_make_no_network() {
        let n = network(&[], Some(100.0));
        assert!(n.ties.is_empty() && n.component.is_empty());
    }
}

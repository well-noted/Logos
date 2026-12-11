//! `nw:louvain-communities`: the Louvain method's communities, found as the extension finds
//! them (research into its source: the facts, no code):
//!
//! - Each node starts in a community of its own. In passes over the nodes, in an order shuffled
//!   anew for each pass, a node moves to the neighboring community that gives the highest
//!   modularity (the neighbors' communities in the order of its links, the first time each
//!   comes, without its own, shuffled; the first best wins), if that is higher than now. The
//!   passes stop when one moves nothing.
//! - Modularity is kept as the extension keeps it, in the same arithmetic: each community's
//!   weight inside, in and out, and the change a move makes to the two communities' shares.
//!   Links weigh 1 each, an undirected link counting once each way.
//! - If any two nodes share a community, the communities become the nodes of a graph of their
//!   own, in the order of their numbers (a community is numbered by its first node's place),
//!   with an arc from each to each it reaches, weighing all the arcs between them, and the
//!   method runs again on it. A community's arcs are listed in the order Scala's immutable
//!   `HashMap` gives the communities they reach.
//! - The communities come out in the order of their numbers, each with its nodes in order.

use crate::jvm::scala_hash_map_order;
use crate::{Draws, Graph, shuffle};

/// A graph the method works on: each node's arcs out and in, as the other end and a weight, in
/// the extension's order, and all the arcs' weight.
struct Level {
    out: Vec<Vec<(usize, f64)>>,
    inn: Vec<Vec<(usize, f64)>>,
    total: f64,
}

impl Level {
    /// The context's graph: each link weighs 1.
    fn of(graph: &Graph) -> Level {
        let arcs = |v: usize, reverse: bool| -> Vec<(usize, f64)> {
            graph.neighbors(v, reverse).map(|w| (w, 1.0)).collect()
        };
        let out: Vec<Vec<(usize, f64)>> = (0..graph.len()).map(|v| arcs(v, false)).collect();
        let inn = (0..graph.len()).map(|v| arcs(v, true)).collect();
        let total = out.iter().flatten().fold(0.0, |sum, (_, w)| sum + w);
        Level { out, inn, total }
    }

    fn len(&self) -> usize {
        self.out.len()
    }

    /// The graph of a structure's communities (the module's notes): its nodes are the
    /// communities in order, `numbers[i]` being node `i`'s.
    fn merged(&self, s: &Structure, numbers: &[usize]) -> Level {
        let place = |c: usize| numbers.binary_search(&c).expect("a community's number");
        let mut arcs: Vec<(usize, usize, f64)> = Vec::new();
        for (from, &c) in numbers.iter().enumerate() {
            // Each arc out of the community's nodes, by the community it reaches.
            let mut reached: Vec<(usize, f64)> = Vec::new();
            for v in (0..self.len()).filter(|&v| s.community[v] == c) {
                for &(w, weight) in &self.out[v] {
                    match reached.iter_mut().find(|(d, _)| *d == s.community[w]) {
                        Some(entry) => entry.1 += weight,
                        None => reached.push((s.community[w], weight)),
                    }
                }
            }
            let order =
                scala_hash_map_order(&reached.iter().map(|(d, _)| *d as i32).collect::<Vec<_>>());
            for i in order {
                arcs.push((from, place(reached[i].0), reached[i].1));
            }
        }
        let k = numbers.len();
        let mut out = vec![Vec::new(); k];
        let mut inn = vec![Vec::new(); k];
        for &(from, to, weight) in &arcs {
            out[from].push((to, weight));
            inn[to].push((from, weight));
        }
        let total = out.iter().flatten().fold(0.0, |sum, (_, w)| sum + w);
        Level { out, inn, total }
    }
}

/// Which community each node is in, each community's weight inside, in and out, and the
/// modularity, as the extension keeps them.
#[derive(Clone)]
struct Structure {
    community: Vec<usize>,
    internal: Vec<f64>,
    total_in: Vec<f64>,
    total_out: Vec<f64>,
    modularity: f64,
}

impl Structure {
    /// Each node in a community of its own, numbered by its place.
    fn new(level: &Level) -> Structure {
        let n = level.len();
        let community: Vec<usize> = (0..n).collect();
        let mut internal = vec![0.0; n];
        let mut total_in = vec![0.0; n];
        let mut total_out = vec![0.0; n];
        for v in 0..n {
            for &(w, weight) in &level.out[v] {
                if community[w] == v {
                    internal[v] += weight;
                }
                total_out[v] += weight;
                total_in[community[w]] += weight;
            }
        }
        let t = level.total;
        let modularity = (0..n).fold(0.0, |sum, c| {
            sum + (internal[c] - total_in[c] * total_out[c] / t) / t
        });
        Structure {
            community,
            internal,
            total_in,
            total_out,
            modularity,
        }
    }

    /// The structure with `node` moved into community `to`.
    fn moved(&self, level: &Level, node: usize, to: usize) -> Structure {
        let from = self.community[node];
        let (mut in_degree, mut out_degree) = (0.0, 0.0);
        let (mut inside_from, mut inside_to) = (0.0, 0.0);
        let mut count = |arcs: &[(usize, f64)], degree: &mut f64| {
            for &(w, weight) in arcs {
                *degree += weight;
                if w == node {
                    inside_from += weight;
                    inside_to += weight;
                } else if self.community[w] == from {
                    inside_from += weight;
                } else if self.community[w] == to {
                    inside_to += weight;
                }
            }
        };
        count(&level.out[node], &mut out_degree);
        count(&level.inn[node], &mut in_degree);
        let mut s = self.clone();
        s.community[node] = to;
        s.total_in[from] -= in_degree;
        s.total_in[to] += in_degree;
        s.total_out[from] -= out_degree;
        s.total_out[to] += out_degree;
        s.internal[from] -= inside_from;
        s.internal[to] += inside_to;
        let t = level.total;
        let share =
            |s: &Structure, c: usize| (s.internal[c] - s.total_in[c] * s.total_out[c] / t) / t;
        let change_from = share(&s, from) - share(self, from);
        let change_to = share(&s, to) - share(self, to);
        s.modularity = self.modularity + change_from + change_to;
        s
    }

    /// The communities' numbers, in order.
    fn numbers(&self) -> Vec<usize> {
        let mut numbers = self.community.clone();
        numbers.sort_unstable();
        numbers.dedup();
        numbers
    }

    /// A community's nodes, in order.
    fn members(&self, c: usize) -> Vec<usize> {
        (0..self.community.len())
            .filter(|&v| self.community[v] == c)
            .collect()
    }
}

/// `nw:louvain-communities` on a graph: each community's turtles, by their places.
pub fn louvain(graph: &Graph, rng: &mut dyn Draws) -> Vec<Vec<usize>> {
    cluster(&Level::of(graph), rng)
}

fn cluster(level: &Level, rng: &mut dyn Draws) -> Vec<Vec<usize>> {
    let s = locally(level, rng);
    let numbers = s.numbers();
    if numbers.len() < level.len() {
        let merged = level.merged(&s, &numbers);
        cluster(&merged, rng)
            .into_iter()
            .map(|group| group.iter().flat_map(|&i| s.members(numbers[i])).collect())
            .collect()
    } else {
        numbers.iter().map(|&c| s.members(c)).collect()
    }
}

/// The passes over the nodes (the module's notes).
fn locally(level: &Level, rng: &mut dyn Draws) -> Structure {
    let mut s = Structure::new(level);
    loop {
        let mut moved = false;
        let mut order: Vec<usize> = (0..level.len()).collect();
        shuffle(&mut order, rng);
        for v in order {
            let own = s.community[v];
            let mut near: Vec<usize> = Vec::new();
            for &(w, _) in &level.out[v] {
                let c = s.community[w];
                if c != own && !near.contains(&c) {
                    near.push(c);
                }
            }
            shuffle(&mut near, rng);
            // The first of the highest, as Scala's `maxBy` (on Double's total order) finds it.
            let mut best: Option<Structure> = None;
            for c in near {
                let candidate = s.moved(level, v, c);
                let better = best
                    .as_ref()
                    .is_none_or(|b| candidate.modularity.total_cmp(&b.modularity).is_gt());
                if better {
                    best = Some(candidate);
                }
            }
            if let Some(best) = best
                && best.modularity > s.modularity
            {
                s = best;
                moved = true;
            }
        }
        if !moved {
            return s;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::Edge;

    struct Fixed(Vec<i32>);

    impl Draws for Fixed {
        fn next_int(&mut self, bound: i32) -> i32 {
            self.0.pop().unwrap_or(0) % bound
        }
        fn next_double(&mut self) -> f64 {
            0.0
        }
        fn next_boolean(&mut self) -> bool {
            false
        }
    }

    #[test]
    fn two_triangles_are_two_communities() {
        let undirected = |a, b| Edge {
            a,
            b,
            directed: false,
        };
        let edges = vec![
            undirected(0, 1),
            undirected(0, 2),
            undirected(1, 2),
            undirected(3, 4),
            undirected(3, 5),
            undirected(4, 5),
            undirected(2, 3),
        ];
        let graph = Graph::new(6, edges);
        let mut communities = louvain(&graph, &mut Fixed(Vec::new()));
        communities.sort();
        assert_eq!(communities, vec![vec![0, 1, 2], vec![3, 4, 5]]);
    }

    #[test]
    fn no_links_leave_each_turtle_alone() {
        let graph = Graph::new(3, Vec::new());
        assert_eq!(
            louvain(&graph, &mut Fixed(Vec::new())),
            vec![vec![0], vec![1], vec![2]]
        );
    }
}

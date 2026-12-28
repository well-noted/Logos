//! Network analysis for the `nw` extension on Logos's native engine: the
//! graph of a context (turtles and the links between them), paths and distances, components,
//! cliques, centralities and clustering, Louvain communities, the generators, and network
//! files (`files`: the matrix and GraphML; `gephi`: the formats of the extension's graph
//! library, Gephi).
//!
//! What each primitive does is the extension's documentation (in NetLogo's manual) and the
//! values and files NetLogo 7.0.4 (with `nw` 4.1.1) reports and writes, recorded in
//! `crates/logos-native-bridge/tests/nw.rs` and `tests/nw_files.rs`. The `nw` extension and
//! Gephi are GPL (Gephi also CDDL); where their source was read for a fact the documentation
//! doesn't give, such as the order of random draws, the order of a list or a file's layout,
//! the place says "research into the extension's source" or the library's. No code,
//! structure or names were taken from them.

pub mod files;
pub mod generate;
pub mod gephi;
pub mod jvm;
pub mod louvain;

use std::cmp::Ordering;
use std::collections::{BinaryHeap, VecDeque};

/// The random draws the extension makes, with the semantics of NetLogo's generator.
pub trait Draws {
    /// A whole number from 0 to `bound - 1` (Java's `nextInt`).
    fn next_int(&mut self, bound: i32) -> i32;
    /// A number from 0 (included) to 1 (Java's `nextDouble`).
    fn next_double(&mut self) -> f64;
    /// True or false (Java's `nextBoolean`).
    fn next_boolean(&mut self) -> bool;
}

/// A link of the graph: its ends, by their place among the graph's turtles, and whether it
/// is directed (from `a` to `b`).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Edge {
    pub a: usize,
    pub b: usize,
    pub directed: bool,
}

/// A graph: `n` turtles, numbered in who order, and its links in the order the context lists
/// them. Each turtle's links leading out (and in) are its directed links first, then its
/// undirected ones, each in link order; the order of neighbors follows from it (research into
/// the extension's source).
#[derive(Debug, Clone)]
pub struct Graph {
    n: usize,
    edges: Vec<Edge>,
    out: Vec<Vec<usize>>,
    inn: Vec<Vec<usize>>,
}

impl Graph {
    pub fn new(n: usize, edges: Vec<Edge>) -> Graph {
        let mut out = vec![Vec::new(); n];
        let mut inn = vec![Vec::new(); n];
        for (i, e) in edges.iter().enumerate() {
            if e.directed {
                out[e.a].push(i);
                inn[e.b].push(i);
            }
        }
        for (i, e) in edges.iter().enumerate() {
            if !e.directed {
                out[e.a].push(i);
                inn[e.a].push(i);
                out[e.b].push(i);
                inn[e.b].push(i);
            }
        }
        Graph { n, edges, out, inn }
    }

    pub fn len(&self) -> usize {
        self.n
    }

    pub fn is_empty(&self) -> bool {
        self.n == 0
    }

    pub fn edges(&self) -> &[Edge] {
        &self.edges
    }

    /// Whether any link is directed.
    pub fn is_directed(&self) -> bool {
        self.edges.iter().any(|e| e.directed)
    }

    /// The end of link `e` that isn't `v`.
    pub fn other(&self, e: usize, v: usize) -> usize {
        let edge = self.edges[e];
        if edge.a == v { edge.b } else { edge.a }
    }

    /// The links a turtle follows out (or, with `reverse`, in), in order.
    pub fn links_from(&self, v: usize, reverse: bool) -> &[usize] {
        if reverse { &self.inn[v] } else { &self.out[v] }
    }

    /// The turtles at the other end of those links, once per link.
    pub fn neighbors(&self, v: usize, reverse: bool) -> impl Iterator<Item = usize> + '_ {
        self.links_from(v, reverse)
            .iter()
            .map(move |&e| self.other(e, v))
    }

    /// The turtles at most `radius` links away from `start`, following links out (or in), with
    /// `start`, in turtle order.
    pub fn in_radius(&self, start: usize, radius: f64, reverse: bool) -> Vec<usize> {
        let d = self.distances(start, reverse);
        (0..self.n)
            .filter(|&v| d[v].is_some_and(|d| f64::from(d) <= radius))
            .collect()
    }

    /// The number of links on a shortest path from `start` to each turtle, following links out
    /// (or in); `None` where there is no path.
    pub fn distances(&self, start: usize, reverse: bool) -> Vec<Option<u32>> {
        let mut d = vec![None; self.n];
        d[start] = Some(0);
        let mut queue = VecDeque::from([start]);
        while let Some(v) = queue.pop_front() {
            let next = d[v].unwrap() + 1;
            for w in self.neighbors(v, reverse) {
                if d[w].is_none() {
                    d[w] = Some(next);
                    queue.push_back(w);
                }
            }
        }
        d
    }

    /// The least total weight of a path from `start` to each turtle (Dijkstra's method); the
    /// weights are the links', none negative.
    pub fn weighted_distances(
        &self,
        start: usize,
        weights: &[f64],
        reverse: bool,
    ) -> Vec<Option<f64>> {
        let mut d: Vec<Option<f64>> = vec![None; self.n];
        let mut done = vec![false; self.n];
        let mut heap = BinaryHeap::new();
        d[start] = Some(0.0);
        heap.push(Near(0.0, start));
        while let Some(Near(dist, v)) = heap.pop() {
            if done[v] {
                continue;
            }
            done[v] = true;
            for &e in self.links_from(v, reverse) {
                let w = self.other(e, v);
                let through = dist + weights[e];
                if !done[w] && d[w].is_none_or(|old| through < old) {
                    d[w] = Some(through);
                    heap.push(Near(through, w));
                }
            }
        }
        d
    }

    /// For each turtle, the turtles one link nearer to `to` on its shortest paths there (by
    /// links, or by weight), each once. The search goes out from `to` along links backward,
    /// taking the turtles waiting to be reached in the order a binary heap ordered by distance
    /// alone gives them (where distances tie, the order the heap's sifting leaves), and each
    /// list has the turtle found last first. That order reproduces the paths NetLogo 7.0.4's
    /// `nw` chooses among tied ones by links (`crates/logos-native-bridge/tests/nw_ties.rs`).
    fn toward(&self, to: usize, weights: Option<&[f64]>) -> Vec<Vec<usize>> {
        let mut d: Vec<Option<f64>> = vec![None; self.n];
        let mut toward: Vec<Vec<usize>> = vec![Vec::new(); self.n];
        let mut done = vec![false; self.n];
        let mut heap = SiftHeap::default();
        d[to] = Some(0.0);
        heap.offer(0.0, to);
        while let Some((dist, v)) = heap.poll() {
            if done[v] {
                continue;
            }
            done[v] = true;
            for &e in self.links_from(v, true) {
                let w = self.other(e, v);
                if done[w] {
                    continue;
                }
                let through = dist + weights.map_or(1.0, |ws| ws[e]);
                match d[w] {
                    Some(old) if through > old => {}
                    Some(old) if through == old => {
                        if !toward[w].contains(&v) {
                            toward[w].insert(0, v);
                        }
                    }
                    _ => {
                        d[w] = Some(through);
                        toward[w] = vec![v];
                        heap.offer(through, w);
                    }
                }
            }
        }
        toward
    }

    /// A shortest path from `from` to `to`, as its turtles, by links or by weight; `None` when
    /// there is none. From `from`, each step draws one of the turtles one link nearer to `to`
    /// on a shortest path, in the order [`Graph::toward`] gives them: a draw for each link of
    /// the path.
    pub fn path(
        &self,
        from: usize,
        to: usize,
        weights: Option<&[f64]>,
        rng: &mut dyn Draws,
    ) -> Option<Vec<usize>> {
        let toward = self.toward(to, weights);
        if from != to && toward[from].is_empty() {
            return None;
        }
        let mut path = vec![from];
        let mut v = from;
        while v != to {
            let choices = &toward[v];
            let i = rng.next_int(choices.len() as i32) as usize;
            v = choices[i];
            path.push(v);
        }
        Some(path)
    }

    /// The mean length of the shortest paths between every two distinct turtles, by links or
    /// by weight; `None` when some turtle can't reach another (the extension reports false).
    pub fn mean_path_length(&self, weights: Option<&[f64]>) -> Option<f64> {
        if self.n < 2 {
            return None;
        }
        let mut sum = 0.0;
        let mut count = 0u64;
        for s in 0..self.n {
            let d: Vec<Option<f64>> = match weights {
                Some(w) => self.weighted_distances(s, w, false),
                None => self
                    .distances(s, false)
                    .into_iter()
                    .map(|d| d.map(f64::from))
                    .collect(),
            };
            for (t, dist) in d.into_iter().enumerate() {
                if t != s {
                    sum += dist?;
                    count += 1;
                }
            }
        }
        Some(sum / count as f64)
    }

    /// The weakly connected components, each in turtle order, the components in the order of
    /// their first turtle.
    pub fn weak_components(&self) -> Vec<Vec<usize>> {
        let mut seen = vec![false; self.n];
        let mut out = Vec::new();
        for s in 0..self.n {
            if seen[s] {
                continue;
            }
            let mut members = vec![s];
            seen[s] = true;
            let mut queue = VecDeque::from([s]);
            while let Some(v) = queue.pop_front() {
                for w in self.neighbors(v, false).chain(self.neighbors(v, true)) {
                    if !seen[w] {
                        seen[w] = true;
                        members.push(w);
                        queue.push_back(w);
                    }
                }
            }
            members.sort_unstable();
            out.push(members);
        }
        out
    }

    /// The undirected degree distribution: at index `k`, the number of turtles with `k`
    /// distinct neighbors. Directed links are treated as undirected, and parallel links count
    /// once because the distribution is over neighbors; a link from a turtle to itself is not a
    /// neighbor and is ignored. The values are counts, not fractions (Newman 2010, *Networks*,
    /// section 8.3).
    pub fn degree_distribution(&self) -> Vec<usize> {
        let degrees: Vec<usize> = self.adjacency().iter().map(Vec::len).collect();
        let Some(&maximum) = degrees.iter().max() else {
            return Vec::new();
        };
        let mut distribution = vec![0; maximum + 1];
        for degree in degrees {
            distribution[degree] += 1;
        }
        distribution
    }

    /// Each turtle's eigenvector centrality as the extension computes it (research into its
    /// source): in each weakly connected component, starting from each turtle's number
    /// of links in, 100 times a turtle's score becomes its own plus its in-neighbors' (once per
    /// link), divided by the component's highest score (or 1 for all when that is 0).
    pub fn eigenvector_centrality(&self) -> Vec<f64> {
        let mut score = vec![0.0; self.n];
        for component in self.weak_components() {
            let mut last: Vec<f64> = component
                .iter()
                .map(|&v| self.inn[v].len() as f64)
                .collect();
            let place = |v: usize| component.binary_search(&v).expect("in the component");
            for _ in 0..100 {
                let next: Vec<f64> = component
                    .iter()
                    .enumerate()
                    .map(|(i, &v)| {
                        last[i] + self.neighbors(v, true).map(|u| last[place(u)]).sum::<f64>()
                    })
                    .collect();
                let max = next.iter().copied().fold(f64::NEG_INFINITY, f64::max);
                last = if max > 0.0 {
                    next.iter().map(|s| s / max).collect()
                } else {
                    vec![1.0; next.len()]
                };
            }
            for (i, &v) in component.iter().enumerate() {
                score[v] = last[i];
            }
        }
        score
    }

    /// A turtle's clustering coefficient as the extension computes it (research into its
    /// source): of the turtle's neighbors out (once per link), how many of each one's
    /// neighbors out are among them, over k times k - 1; 0 with fewer than two.
    pub fn clustering_coefficient(&self, v: usize) -> f64 {
        let around: Vec<usize> = self.neighbors(v, false).collect();
        let k = around.len();
        if k < 2 {
            return 0.0;
        }
        let links: usize = around
            .iter()
            .map(|&t| {
                self.neighbors(t, false)
                    .filter(|u| around.contains(u))
                    .count()
            })
            .sum();
        links as f64 / (k * (k - 1)) as f64
    }

    /// Betweenness centrality of each turtle and each link (Brandes's method), by links or by
    /// weight: for every two turtles, the share of their shortest paths through it. In a graph
    /// without directed links each pair counts once (the sums are halved).
    pub fn betweenness(&self, weights: Option<&[f64]>) -> (Vec<f64>, Vec<f64>) {
        let mut nodes = vec![0.0; self.n];
        let mut links = vec![0.0; self.edges.len()];
        for s in 0..self.n {
            // The turtles in order of distance, how many shortest paths reach each, and the
            // links by which they do.
            let mut order = Vec::new();
            let mut sigma = vec![0.0f64; self.n];
            let mut before: Vec<Vec<(usize, usize)>> = vec![Vec::new(); self.n];
            sigma[s] = 1.0;
            match weights {
                None => {
                    let mut d: Vec<Option<u32>> = vec![None; self.n];
                    d[s] = Some(0);
                    let mut queue = VecDeque::from([s]);
                    while let Some(v) = queue.pop_front() {
                        order.push(v);
                        let next = d[v].unwrap() + 1;
                        for &e in &self.out[v] {
                            let w = self.other(e, v);
                            if d[w].is_none() {
                                d[w] = Some(next);
                                queue.push_back(w);
                            }
                            if d[w] == Some(next) {
                                sigma[w] += sigma[v];
                                before[w].push((v, e));
                            }
                        }
                    }
                }
                Some(wt) => {
                    let mut d: Vec<Option<f64>> = vec![None; self.n];
                    let mut done = vec![false; self.n];
                    let mut heap = BinaryHeap::new();
                    d[s] = Some(0.0);
                    heap.push(Near(0.0, s));
                    while let Some(Near(dist, v)) = heap.pop() {
                        if done[v] {
                            continue;
                        }
                        done[v] = true;
                        order.push(v);
                        for &e in &self.out[v] {
                            let w = self.other(e, v);
                            let through = dist + wt[e];
                            match d[w] {
                                Some(old) if through > old => {}
                                Some(old) if through == old => {
                                    sigma[w] += sigma[v];
                                    before[w].push((v, e));
                                }
                                _ => {
                                    d[w] = Some(through);
                                    sigma[w] = sigma[v];
                                    before[w] = vec![(v, e)];
                                    heap.push(Near(through, w));
                                }
                            }
                        }
                    }
                }
            }
            let mut delta = vec![0.0f64; self.n];
            for &w in order.iter().rev() {
                for &(v, e) in &before[w] {
                    let share = sigma[v] / sigma[w] * (1.0 + delta[w]);
                    links[e] += share;
                    delta[v] += share;
                }
                if w != s {
                    nodes[w] += delta[w];
                }
            }
        }
        if !self.is_directed() {
            for x in nodes.iter_mut().chain(links.iter_mut()) {
                *x /= 2.0;
            }
        }
        (nodes, links)
    }

    /// Closeness centrality: the number of other turtles a turtle reaches over the sum of the
    /// distances to them, by links or by weight; 0 for a turtle that reaches none.
    pub fn closeness(&self, v: usize, weights: Option<&[f64]>) -> f64 {
        let d: Vec<Option<f64>> = match weights {
            Some(w) => self.weighted_distances(v, w, false),
            None => self
                .distances(v, false)
                .into_iter()
                .map(|d| d.map(f64::from))
                .collect(),
        };
        let reached: Vec<f64> = d
            .iter()
            .enumerate()
            .filter(|(t, _)| *t != v)
            .filter_map(|(_, d)| *d)
            .collect();
        let sum: f64 = reached.iter().sum();
        if reached.is_empty() || sum == 0.0 {
            0.0
        } else {
            // One over the mean distance, as NetLogo 7.0.4 works it out: the count over the sum
            // differs in the last digit for some graphs (`tests/nw.rs` in the native bridge).
            1.0 / (sum / reached.len() as f64)
        }
    }

    /// PageRank over the graph with its links taken as undirected, with a chance of 0.15 of
    /// jumping to any turtle. In each step a turtle's score is what its neighbors pass along
    /// its links (each its score over its number of links) times 0.85, plus 0.15 over the
    /// number of turtles; the scores of turtles without links are shared out among all. It
    /// takes 100 steps, or as many as leave every score as it was.
    ///
    /// The sums' order decides their last digits. A turtle's links are added in this order: the
    /// directed ones that lead to it, those that lead from it, then the undirected ones, each
    /// in the order `sort` puts links in (by the first end, then the second). This order and
    /// this many steps give NetLogo 7.0.4's values to the last digit (measured on 250 random
    /// graphs, `tests/measured.rs` in the native bridge).
    pub fn page_rank(&self) -> Vec<f64> {
        let n = self.n;
        if n == 0 {
            return Vec::new();
        }
        let (alpha, prior) = (0.15, 1.0 / n as f64);
        let mut incident: Vec<Vec<usize>> = vec![Vec::new(); n];
        for (i, e) in self.edges.iter().enumerate() {
            incident[e.b].push(i);
            if e.a != e.b {
                incident[e.a].push(i);
            }
        }
        for (v, links) in incident.iter_mut().enumerate() {
            links.sort_by_key(|&i| {
                let e = &self.edges[i];
                (!e.directed, e.directed && e.b != v, e.a, e.b)
            });
        }
        let degree: Vec<f64> = incident.iter().map(|l| l.len() as f64).collect();
        let mut score = vec![prior; n];
        for _ in 0..100 {
            let mut next = vec![0.0; n];
            let (mut lost, mut change) = (0.0, 0.0);
            for v in 0..n {
                if incident[v].is_empty() {
                    lost += score[v];
                }
                let mut input = 0.0;
                for &e in &incident[v] {
                    let w = self.other(e, v);
                    input += score[w] * (1.0 / degree[w]);
                }
                let value = input * (1.0 - alpha) + prior * alpha;
                change += (score[v] - value).abs();
                next[v] = value;
            }
            if lost > 0.0 {
                for x in &mut next {
                    *x += (1.0 - alpha) * (lost * prior);
                }
            }
            score = next;
            if change == 0.0 {
                break;
            }
        }
        score
    }

    /// The undirected neighbors of each turtle, each once, in turtle order.
    fn adjacency(&self) -> Vec<Vec<usize>> {
        let mut adj: Vec<Vec<usize>> = vec![Vec::new(); self.n];
        for e in &self.edges {
            if e.a != e.b {
                adj[e.a].push(e.b);
                adj[e.b].push(e.a);
            }
        }
        for a in &mut adj {
            a.sort_unstable();
            a.dedup();
        }
        adj
    }

    /// The maximal cliques, with links taken as undirected (Bron and Kerbosch's method, without
    /// a pivot, choosing turtles in turtle order), each in turtle order.
    pub fn maximal_cliques(&self) -> Vec<Vec<usize>> {
        let adj = self.adjacency();
        let mut out = Vec::new();
        let candidates: Vec<usize> = (0..self.n).collect();
        cliques(&adj, &mut Vec::new(), candidates, Vec::new(), &mut out);
        out
    }

    /// The biconnected components (Hopcroft and Tarjan's method, from each turtle in turtle
    /// order), with links taken as undirected, each in turtle order; a turtle without links
    /// is a component of its own.
    pub fn bicomponents(&self) -> Vec<Vec<usize>> {
        let adj = self.adjacency();
        let mut state = Bicomponents {
            adj: &adj,
            number: vec![0; self.n],
            low: vec![0; self.n],
            counter: 0,
            stack: Vec::new(),
            out: Vec::new(),
        };
        for (v, near) in adj.iter().enumerate() {
            if state.number[v] == 0 {
                if near.is_empty() {
                    state.out.push(vec![v]);
                    state.counter += 1;
                    state.number[v] = state.counter;
                } else {
                    state.visit(v, None);
                }
            }
        }
        state.out
    }

    /// Modularity of a division of the turtles into communities, each link counting once from
    /// each end it leads out of (research into the extension's source).
    pub fn modularity(&self, communities: &[Vec<usize>]) -> f64 {
        let total: f64 = (0..self.n).map(|v| self.out[v].len() as f64).sum();
        if total == 0.0 {
            return 0.0;
        }
        communities
            .iter()
            .map(|c| {
                let (mut inside, mut total_in, mut total_out) = (0.0, 0.0, 0.0);
                for &v in c {
                    for &e in &self.out[v] {
                        if c.contains(&self.other(e, v)) {
                            inside += 1.0;
                        }
                        total_out += 1.0;
                    }
                    total_in += self.inn[v].len() as f64;
                }
                (inside - total_in * total_out / total) / total
            })
            .sum()
    }
}

fn cliques(
    adj: &[Vec<usize>],
    clique: &mut Vec<usize>,
    candidates: Vec<usize>,
    excluded: Vec<usize>,
    out: &mut Vec<Vec<usize>>,
) {
    if candidates.is_empty() {
        if excluded.is_empty() && !clique.is_empty() {
            let mut c = clique.clone();
            c.sort_unstable();
            out.push(c);
        }
        return;
    }
    let mut candidates = candidates;
    let mut excluded = excluded;
    while let Some(&v) = candidates.first() {
        let near = &adj[v];
        clique.push(v);
        cliques(
            adj,
            clique,
            candidates
                .iter()
                .copied()
                .filter(|u| near.contains(u))
                .collect(),
            excluded
                .iter()
                .copied()
                .filter(|u| near.contains(u))
                .collect(),
            out,
        );
        clique.pop();
        candidates.remove(0);
        excluded.push(v);
    }
}

struct Bicomponents<'a> {
    adj: &'a [Vec<usize>],
    number: Vec<usize>,
    low: Vec<usize>,
    counter: usize,
    stack: Vec<(usize, usize)>,
    out: Vec<Vec<usize>>,
}

impl Bicomponents<'_> {
    fn visit(&mut self, v: usize, parent: Option<usize>) {
        self.counter += 1;
        self.number[v] = self.counter;
        self.low[v] = self.counter;
        let adj = self.adj;
        for &w in &adj[v] {
            if self.number[w] == 0 {
                self.stack.push((v, w));
                self.visit(w, Some(v));
                self.low[v] = self.low[v].min(self.low[w]);
                if self.low[w] >= self.number[v] {
                    let mut component = Vec::new();
                    while let Some((a, b)) = self.stack.pop() {
                        component.push(a);
                        component.push(b);
                        if (a, b) == (v, w) {
                            break;
                        }
                    }
                    component.sort_unstable();
                    component.dedup();
                    self.out.push(component);
                }
            } else if Some(w) != parent && self.number[w] < self.number[v] {
                self.stack.push((v, w));
                self.low[v] = self.low[v].min(self.number[w]);
            }
        }
    }
}

/// A turtle with its distance, for the queue of Dijkstra's method: the nearest first, then
/// the lower turtle.
#[derive(Debug, Clone, Copy, PartialEq)]
struct Near(f64, usize);

impl Eq for Near {}

impl PartialOrd for Near {
    fn partial_cmp(&self, other: &Near) -> Option<Ordering> {
        Some(self.cmp(other))
    }
}

impl Ord for Near {
    fn cmp(&self, other: &Near) -> Ordering {
        other
            .0
            .total_cmp(&self.0)
            .then_with(|| other.1.cmp(&self.1))
    }
}

/// A binary heap of turtles by distance, the nearest first, with ties left where sifting
/// leaves them: a new turtle rises while it is strictly nearer than its parent, and the last
/// turtle, moved to the top when the nearest leaves, sinks while it is strictly farther than
/// its nearer child (the left one when they tie).
#[derive(Default)]
struct SiftHeap {
    items: Vec<(f64, usize)>,
}

impl SiftHeap {
    fn offer(&mut self, dist: f64, v: usize) {
        let q = &mut self.items;
        q.push((dist, v));
        let mut k = q.len() - 1;
        while k > 0 {
            let parent = (k - 1) / 2;
            if dist >= q[parent].0 {
                break;
            }
            q[k] = q[parent];
            k = parent;
        }
        q[k] = (dist, v);
    }

    fn poll(&mut self) -> Option<(f64, usize)> {
        let q = &mut self.items;
        let last = q.pop()?;
        if q.is_empty() {
            return Some(last);
        }
        let top = q[0];
        let n = q.len();
        let mut k = 0;
        while k < n / 2 {
            let mut c = 2 * k + 1;
            if c + 1 < n && q[c].0 > q[c + 1].0 {
                c += 1;
            }
            if last.0 <= q[c].0 {
                break;
            }
            q[k] = q[c];
            k = c;
        }
        q[k] = last;
        Some(top)
    }
}

/// Shuffles a list as the extension shuffles its lists of turtlesets (research into its
/// source): from the last place down to the second, each swaps with a place drawn below
/// it, one draw each.
pub fn shuffle<T>(items: &mut [T], rng: &mut dyn Draws) {
    for n in (2..=items.len()).rev() {
        let k = rng.next_int(n as i32) as usize;
        items.swap(n - 1, k);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The manual's example graph: 0-1, 1-2, 0-3, 3-4, 4-2, undirected.
    fn example() -> Graph {
        let e = |a, b| Edge {
            a,
            b,
            directed: false,
        };
        Graph::new(5, vec![e(0, 1), e(1, 2), e(0, 3), e(3, 4), e(2, 4)])
    }

    struct Fixed(Vec<i32>);
    impl Draws for Fixed {
        fn next_int(&mut self, bound: i32) -> i32 {
            self.0.remove(0).min(bound - 1)
        }
        fn next_double(&mut self) -> f64 {
            0.5
        }
        fn next_boolean(&mut self) -> bool {
            false
        }
    }

    #[test]
    fn the_manuals_examples() {
        let g = example();
        assert_eq!(g.distances(0, false)[2], Some(2));
        assert_eq!(g.in_radius(0, 1.0, false), [0, 1, 3]);
        let w = [2.0, 2.0, 0.5, 0.5, 0.5];
        assert_eq!(g.weighted_distances(0, &w, false)[2], Some(1.5));
        assert_eq!(
            g.path(0, 2, None, &mut Fixed(vec![0, 0])),
            Some(vec![0, 1, 2])
        );
        assert_eq!(
            g.path(0, 2, Some(&w), &mut Fixed(vec![0, 0, 0])),
            Some(vec![0, 3, 4, 2])
        );
        assert_eq!(g.weak_components(), [vec![0, 1, 2, 3, 4]]);
    }

    #[test]
    fn cliques_and_bicomponents() {
        let e = |a, b| Edge {
            a,
            b,
            directed: false,
        };
        // A triangle 0-1-2 with a tail 2-3, and 4 alone.
        let g = Graph::new(5, vec![e(0, 1), e(1, 2), e(0, 2), e(2, 3)]);
        assert_eq!(g.maximal_cliques(), [vec![0, 1, 2], vec![2, 3], vec![4]]);
        let mut b = g.bicomponents();
        b.sort();
        assert_eq!(b, [vec![0, 1, 2], vec![2, 3], vec![4]]);
    }

    #[test]
    fn standard_graph_measures_on_a_ring() {
        let e = |a, b| Edge {
            a,
            b,
            directed: false,
        };
        let g = Graph::new(4, vec![e(0, 1), e(1, 2), e(2, 3), e(3, 0)]);

        // A four-node ring has four degree-2 nodes, zero triangles, and mean distance
        // (1 + 2 + 1 + 1 + 2 + 1) / 6 = 4/3 over unordered pairs (local clustering per Watts
        // and Strogatz 1998; mean distance per Newman 2010, section 6.10).
        assert_eq!(g.degree_distribution(), [0, 0, 4]);
        assert_eq!(
            (0..4)
                .map(|v| g.clustering_coefficient(v))
                .collect::<Vec<_>>(),
            [0.0; 4]
        );
        assert_eq!(g.mean_path_length(None), Some(4.0 / 3.0));
        assert_eq!(g.weak_components(), [vec![0, 1, 2, 3]]);
    }

    #[test]
    fn standard_graph_measures_on_a_star() {
        let e = |a, b| Edge {
            a,
            b,
            directed: false,
        };
        let g = Graph::new(5, vec![e(0, 1), e(0, 2), e(0, 3), e(0, 4)]);

        // A five-node star has one degree-4 hub, four degree-1 leaves, no triangles, and
        // pairwise distances summing to 16 over 10 unordered pairs.
        assert_eq!(g.degree_distribution(), [0, 4, 0, 0, 1]);
        assert_eq!(g.clustering_coefficient(0), 0.0);
        assert_eq!(g.clustering_coefficient(1), 0.0);
        assert_eq!(g.mean_path_length(None), Some(1.6));
        assert_eq!(g.weak_components(), [vec![0, 1, 2, 3, 4]]);
    }

    #[test]
    fn standard_graph_measures_on_a_complete_graph() {
        let e = |a, b| Edge {
            a,
            b,
            directed: false,
        };
        let g = Graph::new(
            4,
            vec![e(0, 1), e(0, 2), e(0, 3), e(1, 2), e(1, 3), e(2, 3)],
        );

        // In K4 every node has degree 3, every neighbor pair is linked, and every pair is
        // one step apart.
        assert_eq!(g.degree_distribution(), [0, 0, 0, 4]);
        assert_eq!(
            (0..4)
                .map(|v| g.clustering_coefficient(v))
                .collect::<Vec<_>>(),
            [1.0; 4]
        );
        assert_eq!(g.mean_path_length(None), Some(1.0));
        assert_eq!(g.weak_components(), [vec![0, 1, 2, 3]]);
    }

    #[test]
    fn degree_distribution_counts_distinct_undirected_neighbors() {
        let e = |a, b, directed| Edge { a, b, directed };
        // Parallel links 0-1 count once; the directed link 1 -> 2 counts as a neighbor both
        // ways; the self-link on 2 is ignored. Degrees: node 0 has 1, node 1 has 2, node 2
        // has 1, so two nodes have degree 1 and one has degree 2.
        let g = Graph::new(
            3,
            vec![
                e(0, 1, false),
                e(0, 1, false),
                e(1, 2, true),
                e(2, 2, false),
            ],
        );
        assert_eq!(g.degree_distribution(), [0, 2, 1]);
    }

    #[test]
    fn disconnected_empty_and_single_node_graphs() {
        let e = |a, b| Edge {
            a,
            b,
            directed: false,
        };
        // Two disjoint links: two components, and no mean path length (NetLogo's
        // nw:mean-path-length reports false when some pair is unreachable).
        let g = Graph::new(4, vec![e(0, 1), e(2, 3)]);
        assert_eq!(g.weak_components(), [vec![0, 1], vec![2, 3]]);
        assert_eq!(g.degree_distribution(), [0, 4]);
        assert_eq!(g.mean_path_length(None), None);
        // No nodes: an empty distribution; one node: one node of degree 0, clustering 0.
        let empty = Graph::new(0, vec![]);
        assert_eq!(empty.degree_distribution(), Vec::<usize>::new());
        assert_eq!(empty.mean_path_length(None), None);
        let single = Graph::new(1, vec![]);
        assert_eq!(single.degree_distribution(), [1]);
        assert_eq!(single.clustering_coefficient(0), 0.0);
    }
}

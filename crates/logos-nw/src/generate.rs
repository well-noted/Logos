//! The extension's generators. Each makes its turtles and links through a [`Builder`], in the
//! order the extension makes them, so the random draws come in NetLogo's order: a turtle made
//! the usual way draws its color and then its heading, as `create-turtles` does, and the
//! draws that choose the links come between, where the extension makes them (research into
//! the extension's source).

use std::collections::VecDeque;

use crate::Draws;
use crate::jvm::{java_hash_map_order, scala_hash_map_order, vertex_hash};

/// What a generator needs from the world, which also draws from NetLogo's generator.
pub trait Builder: Draws {
    /// Makes a turtle of the generator's breed with a color and a heading drawn as
    /// `create-turtles` draws them; its place among the turtles made so far.
    fn turtle(&mut self) -> usize;
    /// Makes a turtle with this color and heading, drawing nothing.
    fn turtle_with(&mut self, color: f64, heading: f64) -> usize;
    /// Makes a link of the generator's breed from turtle `a` to turtle `b` (by their places),
    /// unless there is one already.
    fn link(&mut self, a: usize, b: usize);
}

/// `nw:generate-random`: each pair of turtles is linked with this probability, in order of the
/// first turtle and then the second (every other turtle for a directed breed, the later ones
/// for an undirected one), one draw per pair.
pub fn random(b: &mut dyn Builder, n: usize, p: f64, directed: bool) {
    let turtles: Vec<usize> = (0..n).map(|_| b.turtle()).collect();
    for i in 0..n {
        let others: Vec<usize> = if directed {
            (0..n).filter(|&j| j != i).collect()
        } else {
            (i + 1..n).collect()
        };
        for j in others {
            if b.next_double() < p {
                b.link(turtles[i], turtles[j]);
            }
        }
    }
}

/// `nw:generate-preferential-attachment`: `min_degree + 1` turtles all linked to each other,
/// then each new turtle links to `min_degree` turtles, each the end (drawn) of a link drawn
/// from all the links made so far.
pub fn preferential_attachment(b: &mut dyn Builder, n: usize, min_degree: usize) {
    let mut turtles: Vec<usize> = (0..=min_degree).map(|_| b.turtle()).collect();
    // Each link by its ends.
    let mut links: Vec<(usize, usize)> = Vec::new();
    for i in 0..turtles.len() {
        for j in i + 1..turtles.len() {
            b.link(turtles[i], turtles[j]);
            links.push((turtles[i], turtles[j]));
        }
    }
    while turtles.len() < n {
        let s = b.turtle();
        let mut chosen: Vec<(usize, usize)> = Vec::new();
        while chosen.len() < min_degree {
            let (a, z) = links[b.next_int(links.len() as i32) as usize];
            let t = if b.next_boolean() { a } else { z };
            b.link(s, t);
            if !chosen.contains(&(s, t)) {
                chosen.push((s, t));
            }
        }
        links.extend(chosen);
        turtles.push(s);
    }
}

/// `nw:generate-watts-strogatz`: a ring where each turtle links to the next `k`, each link
/// rewired with probability `p` to a turtle drawn by a partial shuffle of all of them,
/// skipping the turtle itself and the turtles it is linked with either way. The turtles take
/// the base colors in turn and headings spread around the circle, drawing nothing.
pub fn watts_strogatz(b: &mut dyn Builder, n: usize, k: usize, p: f64) {
    let turtles: Vec<usize> = (0..n)
        .map(|i| b.turtle_with((i % 14) as f64 * 10.0 + 5.0, 360.0 * i as f64 / n as f64))
        .collect();
    let mut avail: Vec<usize> = (0..n).collect();
    // Each turtle's targets so far, by place.
    let mut targets: Vec<Vec<usize>> = (0..n)
        .map(|i| (1..=k).map(|j| (i + j) % n).collect())
        .collect();
    for i in 0..n {
        for j in 1..=k {
            let target = (i + j) % n;
            let real = if b.next_double() < p {
                targets[i].retain(|&t| t != target);
                let mut step = 0;
                let chosen = loop {
                    let pick = b.next_int((n - step) as i32) as usize + step;
                    avail.swap(pick, step);
                    let t = avail[step];
                    step += 1;
                    if t != i && !targets[i].contains(&t) && !targets[t].contains(&i) {
                        break t;
                    }
                };
                targets[i].push(chosen);
                chosen
            } else {
                target
            };
            b.link(turtles[i], turtles[real]);
        }
    }
}

/// `nw:generate-ring`: each turtle linked to the next, and the last to the first.
pub fn ring(b: &mut dyn Builder, n: usize) {
    let turtles: Vec<usize> = (0..n).map(|_| b.turtle()).collect();
    for i in 0..n {
        b.link(turtles[i], turtles[(i + 1) % n]);
    }
}

/// `nw:generate-star`: the center first, then the others, each linked to the center.
pub fn star(b: &mut dyn Builder, n: usize) {
    let turtles: Vec<usize> = (0..n).map(|_| b.turtle()).collect();
    for &t in &turtles[1..] {
        b.link(t, turtles[0]);
    }
}

/// `nw:generate-wheel`: a ring of `n - 1` turtles, then the hub, with a spoke to each turtle
/// of the ring (or from each, `inward`).
pub fn wheel(b: &mut dyn Builder, n: usize, inward: bool) {
    let rim: Vec<usize> = (0..n - 1).map(|_| b.turtle()).collect();
    let m = rim.len();
    for i in 0..m {
        b.link(rim[i], rim[(i + 1) % m]);
    }
    let hub = b.turtle();
    for &t in &rim {
        if inward {
            b.link(t, hub);
        } else {
            b.link(hub, t);
        }
    }
}

/// `nw:generate-lattice-2d`: `rows` by `columns` turtles, row by row, each linked to the next
/// in its row and in its column (and around, `wrap`). The order in which the new turtles run
/// the commands, by their places (see [`asking_order`]).
///
/// The extension's library numbers the vertices of its lattices and small worlds, through the
/// model's whole run (research into the extension's source, and NetLogo's recorded
/// lattices); `first` is the number of the first vertex of this one.
pub fn lattice_2d(
    b: &mut dyn Builder,
    rows: usize,
    columns: usize,
    wrap: bool,
    first: u64,
) -> Vec<usize> {
    let turtles: Vec<usize> = (0..rows * columns).map(|_| b.turtle()).collect();
    for (from, to) in lattice_pairs(rows, columns, wrap) {
        b.link(turtles[from], turtles[to]);
    }
    asking_order(first, turtles.len())
}

/// A lattice's links, by the turtles' places: each to the next in its row and in its column
/// (and around, `wrap`, when that next isn't the turtle before).
fn lattice_pairs(rows: usize, columns: usize, wrap: bool) -> Vec<(usize, usize)> {
    let at = |r: usize, c: usize| r * columns + c;
    let mut pairs = Vec::new();
    for r in 0..rows {
        for c in 0..columns {
            if c + 1 < columns || (wrap && columns > 2) {
                pairs.push((at(r, c), at(r, (c + 1) % columns)));
            }
            if r + 1 < rows || (wrap && rows > 2) {
                pairs.push((at(r, c), at((r + 1) % rows, c)));
            }
        }
    }
    pairs
}

/// The order in which the turtles a lattice or a small world made run the commands, before
/// `ask`'s shuffle: as the extension holds them, in a Scala map keyed by its library's vertices
/// (research into the extension's source), so in the order made up to four, else in the
/// map's order of the vertices' hashes.
fn asking_order(first: u64, count: usize) -> Vec<usize> {
    if count <= 4 {
        return (0..count).collect();
    }
    let hashes: Vec<i32> = (0..count as u64).map(|i| vertex_hash(first + i)).collect();
    scala_hash_map_order(&hashes)
}

/// `nw:generate-small-world`: Kleinberg's small world on the lattice of `lattice_2d` (the
/// extension makes it with its library's generator, always undirected; research into the
/// extension's source, and NetLogo's recorded small worlds): from each turtle in turn,
/// one more link to a turtle at least two steps away (around the edges, `wrap`), chosen with a
/// weight of its distance to the power of `-exponent` (in single precision), unless the two
/// are linked already. The choices come before any turtle is made; each is the library's
/// weighted choice over the candidates in `java.util.HashMap`'s order of their vertices.
/// On a grid that isn't square the library measures from the wrong row (see below), so a
/// turtle may pick a neighbor, or itself, and get a link to itself, as in NetLogo.
/// `first` numbers the first vertex, as for [`lattice_2d`].
pub fn small_world(
    b: &mut dyn Builder,
    rows: usize,
    columns: usize,
    exponent: f64,
    wrap: bool,
    first: u64,
) -> Vec<usize> {
    let n = rows * columns;
    let mut pairs = lattice_pairs(rows, columns, wrap);
    let (h, w) = (rows as i64, columns as i64);
    for source in 0..n {
        // The library takes a vertex's row as its place over the number of rows, not of
        // columns: on a grid that isn't square, the distances are measured from elsewhere
        // than the turtle (NetLogo's recorded small worlds).
        let (row, col) = ((source / rows) as i64, (source % columns) as i64);
        let row_offset = if row < h / 2 { -h } else { h };
        let col_offset = if col < w / 2 { -w } else { w };
        let mut candidates: Vec<(usize, f64)> = Vec::new();
        for r in 0..h {
            for c in 0..w {
                if (r, c) == (row, col) {
                    continue;
                }
                let (mut down, mut across) = ((r - row).abs(), (c - col).abs());
                if wrap {
                    down = down.min((r - row + row_offset).abs());
                    across = across.min((c - col + col_offset).abs());
                }
                let distance = down + across;
                if distance >= 2 {
                    let weight = (distance as f64).powf(-exponent) as f32;
                    candidates.push(((r * w + c) as usize, f64::from(weight)));
                }
            }
        }
        if candidates.is_empty() {
            continue;
        }
        let hashes: Vec<i32> = candidates
            .iter()
            .map(|(v, _)| vertex_hash(first + *v as u64))
            .collect();
        let candidates: Vec<(usize, f64)> = java_hash_map_order(&hashes)
            .into_iter()
            .map(|i| candidates[i])
            .collect();
        let target = weighted_choice(&candidates, b);
        let linked = pairs
            .iter()
            .any(|&(a, z)| (a, z) == (source, target) || (a, z) == (target, source));
        if !linked {
            pairs.push((source, target));
        }
    }
    let turtles: Vec<usize> = (0..n).map(|_| b.turtle()).collect();
    for (from, to) in pairs {
        b.link(turtles[from], turtles[to]);
    }
    asking_order(first, n)
}

/// One choice by weight, as the extension's library makes it (the alias method): the items
/// sorted into buckets of an even share, each bucket an item light of the share and the item
/// that tops it up, filled in turn from the queues of light and heavy items; then a bucket
/// drawn evenly, and its light item if a second draw falls under its share, else its heavy one.
fn weighted_choice(items: &[(usize, f64)], rng: &mut dyn Draws) -> usize {
    let count = items.len();
    let sum = items.iter().fold(0.0, |s, (_, w)| s + w);
    let share = 1.0 / count as f64;
    let mut light: VecDeque<(usize, f64)> = VecDeque::new();
    let mut heavy: VecDeque<(usize, f64)> = VecDeque::new();
    let sort = |item: (usize, f64), light: &mut VecDeque<_>, heavy: &mut VecDeque<_>| {
        if item.1 >= share {
            heavy.push_back(item);
        } else {
            light.push_back(item);
        }
    };
    for &(item, w) in items {
        sort((item, w / sum), &mut light, &mut heavy);
    }
    let mut buckets: Vec<(Option<usize>, Option<usize>, f64)> = Vec::new();
    while !heavy.is_empty() || !light.is_empty() {
        let top = heavy.pop_front();
        let low = light.pop_front();
        let low_weight = low.map_or(0.0, |(_, w)| w);
        if let Some((item, w)) = top {
            let rest = w - (share - low_weight);
            if rest > 1e-11 {
                sort((item, rest), &mut light, &mut heavy);
            }
        }
        buckets.push((
            low.map(|l| l.0),
            top.map(|t| t.0),
            low_weight * count as f64,
        ));
    }
    let (low, top, weight) = buckets[rng.next_int(buckets.len() as i32) as usize];
    let pick = if rng.next_double() < weight { low } else { top };
    pick.or(low).or(top).expect("a bucket holds an item")
}

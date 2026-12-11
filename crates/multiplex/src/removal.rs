//! Removing nodes, layers and groups of layers, the cascades that follow, and ranking targets.
//!
//! An [`Experiment`] is a private copy of a multiplex on which removals are tried. The
//! context's own removals ([`Multiplex::remove_nodes`] and the others) run one and keep what
//! it leaves; a robustness curve (`crate::curve`) runs many and keeps only the numbers.
//!
//! *The cascades.** A removal takes a node's links in every layer, or a layer's links. What
//! else goes depends on the cascade:
//! - `"none"`: nothing else. Every other node keeps its copy in each layer it had one in when
//!   the experiment began, even where the removal took all its links there.
//! - `"activity"`: a node left with no links in a layer (in the activity direction) has no
//!   copy there.
//! - `"flow"`: as `"activity"`, and resources stop flowing. A layer with a `resource`
//!   attribute carries that resource. Its `role` attribute is `produce` (a link is a source of
//!   the resource for both its ends: a cooperative harvest) or `redistribute`, which a layer
//!   without a role is taken to be (a link is a source for the node it leads to, and for both
//!   ends when the layer is undirected). When a node that had a source of a resource as the
//!   experiment began has none left, its links leading out in that resource's redistributing
//!   layers are removed; that can leave other nodes without a source, and so on until nothing
//!   changes. A node with no source of a resource at the start is taken to harvest it itself
//!   and keeps its links. Layers without a `resource` attribute, and layers with any other
//!   role (a contribution of fuel or equipment, say, which is not a flow of the resource), are
//!   left alone. A link from a node to itself is a source only in a producing layer. The links
//!   that remain are the largest set in which every redistributing link's giver still has a
//!   source, or never had one, so the order of removal within the cascade doesn't change the
//!   result.

use std::rc::Rc;

use crate::network::{Cascade, Direction, Error, Multiplex, Snapshot, counted};
use crate::node::participation_coefficient;

/// How targets are ranked: the best target first.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Criterion {
    /// The weight a node gives, summed over the layers.
    OutStrength,
    /// The weight a node receives.
    InStrength,
    /// The weight of all a node's links.
    TotalStrength,
    /// The number of layers a node has a copy in; for a group, the number of its layers.
    LayerCount,
    /// The overlapping degree: a node's links, summed over the layers.
    Degree,
    /// The participation coefficient. Nodes only.
    Participation,
    /// The number of nodes with a copy in each layer, summed over a group's layers (the
    /// ranking of Baggio et al. 2016, SI Table 3). Groups only.
    NodeCount,
    /// The target whose removal lowers the interconnectedness most, then the one that lowers
    /// it most once that one is gone, and so on.
    InterconnectednessLoss,
}

impl Criterion {
    pub fn parse(word: &str) -> Result<Criterion, Error> {
        match word {
            "out-strength" => Ok(Criterion::OutStrength),
            "in-strength" => Ok(Criterion::InStrength),
            "total-strength" => Ok(Criterion::TotalStrength),
            "layer-count" => Ok(Criterion::LayerCount),
            "degree" => Ok(Criterion::Degree),
            "participation" => Ok(Criterion::Participation),
            "node-count" => Ok(Criterion::NodeCount),
            "interconnectedness-loss" => Ok(Criterion::InterconnectednessLoss),
            other => Err(Error::Argument(format!(
                "a ranking criterion is \"out-strength\", \"in-strength\", \"total-strength\", \
                 \"layer-count\", \"degree\", \"participation\", \"node-count\" or \
                 \"interconnectedness-loss\", not \"{other}\""
            ))),
        }
    }

    pub fn word(self) -> &'static str {
        match self {
            Criterion::OutStrength => "out-strength",
            Criterion::InStrength => "in-strength",
            Criterion::TotalStrength => "total-strength",
            Criterion::LayerCount => "layer-count",
            Criterion::Degree => "degree",
            Criterion::Participation => "participation",
            Criterion::NodeCount => "node-count",
            Criterion::InterconnectednessLoss => "interconnectedness-loss",
        }
    }
}

/// What stays the same through an experiment.
struct Plan {
    nodes: usize,
    cascade: Cascade,
    activity: Direction,
    /// Each node's links, as (layer, place in the layer's links), layer by layer.
    links: Vec<Vec<(u32, u32)>>,
    /// Each layer's resource, as a number, when the cascade is `"flow"` and the layer has one.
    resource: Vec<Option<u32>>,
    /// Whether the layer's role is `produce`.
    produce: Vec<bool>,
    /// By resource, then node: whether the node had a source of it at the start.
    had_source: Vec<bool>,
}

/// A private copy of a multiplex on which removals are tried.
#[derive(Clone)]
pub struct Experiment<'a> {
    net: &'a Multiplex,
    plan: Rc<Plan>,
    /// By layer: whether each link is still there.
    alive: Vec<Vec<bool>>,
    /// By layer, then node: the node's links there in the activity direction.
    links_in: Vec<u32>,
    /// By layer, then node: whether the node has a copy there.
    copy: Vec<bool>,
    /// By node: the number of layers it has a copy in.
    k: Vec<u32>,
    /// The sum of k (k − 1), now and at the start.
    sum: u64,
    start: u64,
    /// By resource, then node: the node's sources of it.
    sources: Vec<u32>,
    removed: Vec<bool>,
    removed_layers: Vec<bool>,
    links_removed: usize,
    /// (resource, node) pairs that have just lost their last source.
    dry: Vec<(u32, u32)>,
}

impl<'a> Experiment<'a> {
    /// An experiment on the multiplex as it is, by its own cascade and activity direction.
    pub fn new(net: &'a Multiplex) -> Experiment<'a> {
        Experiment::with_rules(net, net.cascade, net.activity)
    }

    /// An experiment by a cascade and an activity direction of the caller's choosing.
    ///
    /// Under `"none"` the copies at the start are the context's own when its cascade is
    /// `"none"` too (the reference's, less the removed nodes and layers); otherwise they are
    /// read from the links.
    pub fn with_rules(net: &'a Multiplex, cascade: Cascade, activity: Direction) -> Experiment<'a> {
        let n = net.who.len();
        let layers = net.layers.len();
        let mut links: Vec<Vec<(u32, u32)>> = vec![Vec::new(); n];
        let mut links_in = vec![0u32; n * layers];
        for (l, layer) in net.layers.iter().enumerate() {
            for (e, edge) in layer.edges.iter().enumerate() {
                links[edge.from].push((l as u32, e as u32));
                if edge.to != edge.from {
                    links[edge.to].push((l as u32, e as u32));
                }
                let (first, second) = counted(edge, layer.directed, activity);
                links_in[l * n + first] += 1;
                if let Some(second) = second {
                    links_in[l * n + second] += 1;
                }
            }
        }
        let copy: Vec<bool> = if cascade == Cascade::None && net.cascade == Cascade::None {
            net.copies(activity)
        } else {
            links_in.iter().map(|&count| count > 0).collect()
        };
        let mut k = vec![0u32; n];
        for (place, &flag) in copy.iter().enumerate() {
            if flag {
                k[place % n] += 1;
            }
        }
        let sum: u64 = k
            .iter()
            .map(|&k| u64::from(k) * u64::from(k.saturating_sub(1)))
            .sum();

        // The flow rule's resources and sources.
        let mut names: Vec<&str> = Vec::new();
        let mut resource = vec![None; layers];
        let mut produce = vec![false; layers];
        if cascade == Cascade::Flow {
            for (l, layer) in net.layers.iter().enumerate() {
                // A role that is neither of the two the rule knows takes the layer out of it.
                let role = layer.attribute("role");
                if !matches!(role, None | Some("produce") | Some("redistribute")) {
                    continue;
                }
                if let Some(name) = layer.attribute("resource") {
                    let number = names.iter().position(|&r| r == name).unwrap_or_else(|| {
                        names.push(name);
                        names.len() - 1
                    });
                    resource[l] = Some(number as u32);
                    produce[l] = role == Some("produce");
                }
            }
        }
        let mut sources = vec![0u32; names.len() * n];
        for (l, layer) in net.layers.iter().enumerate() {
            let Some(r) = resource[l] else { continue };
            for edge in &layer.edges {
                let (first, second) = fed(edge.from, edge.to, layer.directed, produce[l]);
                for node in [first, second].into_iter().flatten() {
                    sources[r as usize * n + node] += 1;
                }
            }
        }
        let had_source = sources.iter().map(|&count| count > 0).collect();

        Experiment {
            net,
            plan: Rc::new(Plan {
                nodes: n,
                cascade,
                activity,
                links,
                resource,
                produce,
                had_source,
            }),
            alive: net
                .layers
                .iter()
                .map(|l| vec![true; l.edges.len()])
                .collect(),
            links_in,
            copy,
            k,
            sum,
            start: sum,
            sources,
            removed: net.removed.clone(),
            removed_layers: net.removed_layers.clone(),
            links_removed: 0,
            dry: Vec::new(),
        }
    }

    /// The sum over the nodes of k (k − 1), as the experiment stands.
    pub fn interlayer_links(&self) -> u64 {
        self.sum
    }

    /// The interconnectedness over its value when the experiment began; NaN when that was 0.
    pub fn relative_interconnectedness(&self) -> f64 {
        if self.start == 0 {
            return f64::NAN;
        }
        self.sum as f64 / self.start as f64
    }

    /// The number of links removed so far, those the cascade took included.
    pub fn links_removed(&self) -> usize {
        self.links_removed
    }

    /// Whether the node has been removed.
    pub fn is_removed(&self, node: usize) -> bool {
        self.removed[node]
    }

    /// Whether the layer has been removed.
    pub fn is_layer_removed(&self, layer: usize) -> bool {
        self.removed_layers[layer]
    }

    /// Whether a link is still there.
    pub fn is_alive(&self, layer: usize, link: usize) -> bool {
        self.alive[layer][link]
    }

    /// The number of layers the node has a copy in.
    pub fn layer_count(&self, node: usize) -> usize {
        self.k[node] as usize
    }

    /// Removes a node: its links in every layer and its copies, then the cascade. A node
    /// already removed has none of either, unless the model has given it links again.
    pub fn remove_node(&mut self, node: usize) {
        self.removed[node] = true;
        let plan = Rc::clone(&self.plan);
        for &(layer, link) in &plan.links[node] {
            self.cut(layer as usize, link as usize);
        }
        for layer in 0..self.alive.len() {
            self.drop_copy(layer, node);
        }
        self.run_dry();
    }

    /// Removes a layer: its links and every node's copy in it, then the cascade.
    pub fn remove_layer(&mut self, layer: usize) {
        self.removed_layers[layer] = true;
        for link in 0..self.alive[layer].len() {
            self.cut(layer, link);
        }
        for node in 0..self.plan.nodes {
            self.drop_copy(layer, node);
        }
        self.run_dry();
    }

    /// Removes every layer whose attribute has the value.
    pub fn remove_group(&mut self, attribute: &str, value: &str) {
        for layer in 0..self.alive.len() {
            if self.net.layers[layer].attribute(attribute) == Some(value) {
                self.remove_layer(layer);
            }
        }
    }

    fn drop_copy(&mut self, layer: usize, node: usize) {
        let place = layer * self.plan.nodes + node;
        if self.copy[place] {
            self.copy[place] = false;
            // k (k − 1) falls by 2 (k − 1) when k falls by one.
            self.sum -= 2 * (u64::from(self.k[node]) - 1);
            self.k[node] -= 1;
        }
    }

    /// Takes one link out, and with it what the cascade says its ends lose.
    fn cut(&mut self, layer: usize, link: usize) {
        if !self.alive[layer][link] {
            return;
        }
        self.alive[layer][link] = false;
        self.links_removed += 1;
        let n = self.plan.nodes;
        let edge = &self.net.layers[layer].edges[link];
        let directed = self.net.layers[layer].directed;
        let (first, second) = counted(edge, directed, self.plan.activity);
        for node in [Some(first), second].into_iter().flatten() {
            self.links_in[layer * n + node] -= 1;
            if self.links_in[layer * n + node] == 0 && self.plan.cascade != Cascade::None {
                self.drop_copy(layer, node);
            }
        }
        if let Some(r) = self.plan.resource[layer] {
            let (first, second) = fed(edge.from, edge.to, directed, self.plan.produce[layer]);
            for node in [first, second].into_iter().flatten() {
                let place = r as usize * n + node;
                self.sources[place] -= 1;
                if self.sources[place] == 0 && !self.removed[node] {
                    self.dry.push((r, node as u32));
                }
            }
        }
    }

    /// The flow cascade: every node that has just lost its last source of a resource stops
    /// passing it on, which may leave others without one.
    fn run_dry(&mut self) {
        let plan = Rc::clone(&self.plan);
        while let Some((r, node)) = self.dry.pop() {
            let node = node as usize;
            if !plan.had_source[r as usize * plan.nodes + node] {
                continue;
            }
            for &(layer, link) in &plan.links[node] {
                let (layer, link) = (layer as usize, link as usize);
                if plan.resource[layer] != Some(r) || plan.produce[layer] {
                    continue;
                }
                let leads_out = !self.net.layers[layer].directed
                    || self.net.layers[layer].edges[link].from == node;
                if leads_out {
                    self.cut(layer, link);
                }
            }
        }
    }

    /// Each node's score by a criterion, on the links that are left.
    fn node_scores(&self, criterion: Criterion) -> Result<Vec<f64>, Error> {
        let n = self.plan.nodes;
        let direction = match criterion {
            Criterion::OutStrength => Direction::Out,
            Criterion::InStrength => Direction::In,
            _ => Direction::Any,
        };
        match criterion {
            Criterion::OutStrength | Criterion::InStrength | Criterion::TotalStrength => {
                let mut scores = vec![0.0; n];
                for layer in 0..self.alive.len() {
                    let strengths = self.layer_strengths(layer, direction);
                    for (score, s) in scores.iter_mut().zip(strengths) {
                        *score += s;
                    }
                }
                Ok(scores)
            }
            Criterion::LayerCount => Ok(self.k.iter().map(|&k| f64::from(k)).collect()),
            Criterion::Degree => {
                let mut scores = vec![0.0; n];
                for layer in 0..self.alive.len() {
                    for (score, k) in scores.iter_mut().zip(self.layer_degrees(layer)) {
                        *score += k;
                    }
                }
                Ok(scores)
            }
            Criterion::Participation => {
                let by_layer: Vec<Vec<f64>> = (0..self.alive.len())
                    .map(|layer| self.layer_degrees(layer))
                    .collect();
                Ok((0..n)
                    .map(|node| {
                        let degrees: Vec<f64> = by_layer.iter().map(|layer| layer[node]).collect();
                        participation_coefficient(&degrees)
                    })
                    .collect())
            }
            Criterion::NodeCount => Err(Error::Argument(
                "\"node-count\" ranks groups of layers, not nodes".to_string(),
            )),
            Criterion::InterconnectednessLoss => {
                unreachable!("ranked by trial removals, not by a score")
            }
        }
    }

    /// Each node's strength in a layer on the links that are left, summed in link order.
    fn layer_strengths(&self, layer: usize, direction: Direction) -> Vec<f64> {
        let mut sums = vec![0.0; self.plan.nodes];
        let net_layer = &self.net.layers[layer];
        for (link, edge) in net_layer.edges.iter().enumerate() {
            if self.alive[layer][link] {
                let (first, second) = counted(edge, net_layer.directed, direction);
                sums[first] += edge.weight;
                if let Some(second) = second {
                    sums[second] += edge.weight;
                }
            }
        }
        sums
    }

    /// Each node's number of links in a layer, whichever way they lead, on the links left.
    fn layer_degrees(&self, layer: usize) -> Vec<f64> {
        let mut counts = vec![0.0; self.plan.nodes];
        let net_layer = &self.net.layers[layer];
        for (link, edge) in net_layer.edges.iter().enumerate() {
            if self.alive[layer][link] {
                let (first, second) = counted(edge, net_layer.directed, Direction::Any);
                counts[first] += 1.0;
                if let Some(second) = second {
                    counts[second] += 1.0;
                }
            }
        }
        counts
    }

    /// The candidates in removal order, the best target first; of two with the same score, the
    /// one with the smaller who. The candidates are nodes not yet removed, in who order.
    pub fn rank_nodes(
        &self,
        criterion: Criterion,
        candidates: &[usize],
    ) -> Result<Vec<usize>, Error> {
        if criterion == Criterion::InterconnectednessLoss {
            let mut trial = self.clone();
            let mut left = candidates.to_vec();
            let mut order = Vec::with_capacity(left.len());
            while !left.is_empty() {
                let mut best = (0, 0u64);
                for (place, &node) in left.iter().enumerate() {
                    let mut without = trial.clone();
                    without.remove_node(node);
                    let loss = trial.sum - without.sum;
                    if place == 0 || loss > best.1 {
                        best = (place, loss);
                    }
                }
                let node = left.remove(best.0);
                trial.remove_node(node);
                order.push(node);
            }
            return Ok(order);
        }
        let scores = self.node_scores(criterion)?;
        let mut order = candidates.to_vec();
        // A stable sort keeps who order among equal scores.
        order.sort_by(|&a, &b| {
            scores[b]
                .partial_cmp(&scores[a])
                .expect("scores are numbers")
        });
        Ok(order)
    }

    /// The values of an attribute that still have a layer, in sorted order: the groups that
    /// can be removed.
    pub fn groups_left(&self, attribute: &str) -> Result<Vec<String>, Error> {
        let mut values = self.net.groups(attribute)?;
        values.retain(|value| {
            (0..self.alive.len()).any(|l| {
                !self.removed_layers[l] && self.net.layers[l].attribute(attribute) == Some(value)
            })
        });
        Ok(values)
    }

    /// One group's score: the criterion summed over its layers, in layer order, and within a
    /// layer over the nodes, in who order.
    fn group_score(
        &self,
        attribute: &str,
        value: &str,
        criterion: Criterion,
    ) -> Result<f64, Error> {
        let n = self.plan.nodes;
        let mut score = 0.0;
        for layer in 0..self.alive.len() {
            if self.removed_layers[layer]
                || self.net.layers[layer].attribute(attribute) != Some(value)
            {
                continue;
            }
            score += match criterion {
                Criterion::OutStrength => self.layer_strengths(layer, Direction::Out).iter().sum(),
                Criterion::InStrength => self.layer_strengths(layer, Direction::In).iter().sum(),
                Criterion::TotalStrength => {
                    self.layer_strengths(layer, Direction::Any).iter().sum()
                }
                Criterion::LayerCount => 1.0,
                Criterion::Degree => self.layer_degrees(layer).iter().sum(),
                Criterion::NodeCount => self.copy[layer * n..(layer + 1) * n]
                    .iter()
                    .filter(|&&flag| flag)
                    .count() as f64,
                Criterion::Participation => {
                    return Err(Error::Argument(
                        "\"participation\" ranks nodes, not groups of layers".to_string(),
                    ));
                }
                Criterion::InterconnectednessLoss => {
                    unreachable!("ranked by trial removals, not by a score")
                }
            };
        }
        Ok(score)
    }

    /// The groups in removal order, the best target first; of two with the same score, the one
    /// that comes first in sorted order. The candidates are values of the attribute, sorted.
    pub fn rank_groups(
        &self,
        attribute: &str,
        criterion: Criterion,
        candidates: &[String],
    ) -> Result<Vec<String>, Error> {
        if criterion == Criterion::InterconnectednessLoss {
            let mut trial = self.clone();
            let mut left = candidates.to_vec();
            let mut order = Vec::with_capacity(left.len());
            while !left.is_empty() {
                let mut best = (0, 0u64);
                for (place, value) in left.iter().enumerate() {
                    let mut without = trial.clone();
                    without.remove_group(attribute, value);
                    let loss = trial.sum - without.sum;
                    if place == 0 || loss > best.1 {
                        best = (place, loss);
                    }
                }
                let value = left.remove(best.0);
                trial.remove_group(attribute, &value);
                order.push(value);
            }
            return Ok(order);
        }
        let mut scored: Vec<(f64, String)> = Vec::with_capacity(candidates.len());
        for value in candidates {
            scored.push((
                self.group_score(attribute, value, criterion)?,
                value.clone(),
            ));
        }
        scored.sort_by(|a, b| b.0.partial_cmp(&a.0).expect("scores are numbers"));
        Ok(scored.into_iter().map(|(_, value)| value).collect())
    }

    /// The nodes not yet removed, in who order.
    pub fn nodes_left(&self) -> Vec<usize> {
        (0..self.plan.nodes).filter(|&i| !self.removed[i]).collect()
    }

    fn finish(self) -> Outcome {
        Outcome {
            alive: self.alive,
            removed: self.removed,
            removed_layers: self.removed_layers,
            links_removed: self.links_removed,
        }
    }
}

/// The nodes for which a link is a source of its layer's resource: both ends in a producing
/// layer; otherwise the node it leads to (both ends when undirected), and nobody when it leads
/// from a node to itself.
fn fed(from: usize, to: usize, directed: bool, produce: bool) -> (Option<usize>, Option<usize>) {
    if produce {
        return (Some(from), (to != from).then_some(to));
    }
    if from == to {
        return (None, None);
    }
    if directed {
        (Some(to), None)
    } else {
        (Some(from), Some(to))
    }
}

/// What an experiment leaves for the context to keep.
struct Outcome {
    alive: Vec<Vec<bool>>,
    removed: Vec<bool>,
    removed_layers: Vec<bool>,
    links_removed: usize,
}

impl Multiplex {
    fn keep(&mut self, outcome: Outcome) -> usize {
        for (layer, alive) in self.layers.iter_mut().zip(&outcome.alive) {
            let mut flags = alive.iter();
            layer
                .edges
                .retain(|_| *flags.next().expect("one flag per link"));
        }
        self.removed = outcome.removed;
        self.removed_layers = outcome.removed_layers;
        outcome.links_removed
    }

    /// `multiplex:remove-nodes`: removes the nodes' links in every layer, marks the nodes
    /// removed, then runs the context's cascade. Reports the number of links removed, those
    /// the cascade took included.
    pub fn remove_nodes(&mut self, nodes: &[usize]) -> usize {
        let mut experiment = Experiment::new(self);
        for &node in nodes {
            experiment.remove_node(node);
        }
        let outcome = experiment.finish();
        self.keep(outcome)
    }

    /// `multiplex:remove-layers`: removes every link of the layers, marks the layers removed,
    /// then runs the cascade. Reports the number of links removed.
    pub fn remove_layers(&mut self, layers: &[usize]) -> usize {
        let mut experiment = Experiment::new(self);
        for &layer in layers {
            experiment.remove_layer(layer);
        }
        let outcome = experiment.finish();
        self.keep(outcome)
    }

    /// `multiplex:remove-group`: [`Multiplex::remove_layers`] on the layers whose attribute
    /// has the value. An attribute no layer has is an error; a value no layer has removes
    /// nothing.
    pub fn remove_group(&mut self, attribute: &str, value: &str) -> Result<usize, Error> {
        let layers = self.layers_where(attribute, value)?;
        Ok(self.remove_layers(&layers))
    }

    /// `multiplex:rank-nodes`: the nodes not removed, in removal order, the best target first,
    /// ties by smallest who.
    pub fn rank_nodes(&self, criterion: Criterion) -> Result<Vec<usize>, Error> {
        let experiment = Experiment::new(self);
        experiment.rank_nodes(criterion, &experiment.nodes_left())
    }

    /// `multiplex:rank-groups`: the attribute's values that still have a layer, in removal
    /// order, the best target first, ties in sorted order.
    pub fn rank_groups(&self, attribute: &str, criterion: Criterion) -> Result<Vec<String>, Error> {
        let experiment = Experiment::new(self);
        experiment.rank_groups(attribute, criterion, &experiment.groups_left(attribute)?)
    }

    /// `multiplex:snapshot`: records the links and the marks under a name (replacing an
    /// earlier snapshot of that name) and makes the network as it is the reference.
    pub fn snapshot(&mut self, name: &str) {
        self.reference = self.take_reference();
        let snapshot = Snapshot {
            edges: self.layers.iter().map(|l| l.edges.clone()).collect(),
            removed: self.removed.clone(),
            removed_layers: self.removed_layers.clone(),
            reference: self.reference.clone(),
        };
        match self.snapshots.iter_mut().find(|(n, _)| n == name) {
            Some(entry) => entry.1 = snapshot,
            None => self.snapshots.push((name.to_string(), snapshot)),
        }
    }

    /// `multiplex:restore`: puts the links, the marks and the reference back as the snapshot
    /// has them.
    pub fn restore(&mut self, name: &str) -> Result<(), Error> {
        let snapshot = self
            .snapshots
            .iter()
            .find(|(n, _)| n == name)
            .map(|(_, s)| s.clone())
            .ok_or_else(|| Error::UnknownSnapshot(name.to_string()))?;
        for (layer, edges) in self.layers.iter_mut().zip(snapshot.edges) {
            layer.edges = edges;
        }
        self.removed = snapshot.removed;
        self.removed_layers = snapshot.removed_layers;
        self.reference = snapshot.reference;
        Ok(())
    }
}

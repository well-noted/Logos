//! The multiplex: nodes, layers of links, each layer's attributes, the settings, the marks
//! removals leave and the reference the relative measures compare with.

use std::fmt;

/// What a primitive can't do; the text is for the model's author. The engine adds the
/// primitive's name.
#[derive(Debug, Clone, PartialEq)]
pub enum Error {
    /// A name that is not a layer of the context.
    UnknownLayer(String),
    /// An attribute that no layer has.
    UnknownAttribute(String),
    /// A node that is not in the context.
    UnknownNode(i64),
    /// A snapshot that was never taken.
    UnknownSnapshot(String),
    /// An argument that is not one of the words a primitive takes, or is out of range.
    Argument(String),
    /// A value with no definition on this network; the text says why.
    Undefined(String),
}

impl fmt::Display for Error {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Error::UnknownLayer(name) => write!(f, "\"{name}\" is not a layer of the context"),
            Error::UnknownAttribute(name) => write!(f, "no layer has an attribute \"{name}\""),
            Error::UnknownNode(who) => write!(f, "turtle {who} is not a node of the context"),
            Error::UnknownSnapshot(name) => write!(f, "there is no snapshot \"{name}\""),
            Error::Argument(text) | Error::Undefined(text) => f.write_str(text),
        }
    }
}

impl std::error::Error for Error {}

/// A link: its ends, by their place among the context's nodes (who order), and its weight.
/// In a directed layer it leads from `from` to `to`.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Edge {
    pub from: usize,
    pub to: usize,
    pub weight: f64,
}

/// A layer: one link breed. Its links are in link order, which is the order of every sum over
/// them. `attributes` are its group attributes, name and value, such as `resource` and
/// `caribou`.
#[derive(Debug, Clone, PartialEq)]
pub struct Layer {
    pub name: String,
    pub directed: bool,
    pub edges: Vec<Edge>,
    pub attributes: Vec<(String, String)>,
}

impl Layer {
    pub fn new(name: &str, directed: bool, edges: Vec<Edge>) -> Layer {
        Layer {
            name: name.to_string(),
            directed,
            edges,
            attributes: Vec::new(),
        }
    }

    /// The value of one attribute, when the layer has it.
    pub fn attribute(&self, name: &str) -> Option<&str> {
        self.attributes
            .iter()
            .find(|(n, _)| n == name)
            .map(|(_, v)| v.as_str())
    }
}

/// Which of a node's links a measure counts: those leading in, those leading out, or all of
/// them. An undirected link counts both ways. A link from a node to itself (NetLogo has none,
/// an edge list can) counts as leading in and as leading out, and once among all.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Direction {
    In,
    Out,
    Any,
}

impl Direction {
    pub const ALL: [Direction; 3] = [Direction::In, Direction::Out, Direction::Any];

    /// `"in"`, `"out"` or `"any"`; `"total"`, the word the correlations use, is `"any"`.
    pub fn parse(word: &str) -> Result<Direction, Error> {
        match word {
            "in" => Ok(Direction::In),
            "out" => Ok(Direction::Out),
            "any" | "total" => Ok(Direction::Any),
            other => Err(Error::Argument(format!(
                "a direction is \"in\", \"out\" or \"any\" (\"total\" for a correlation), not \"{other}\""
            ))),
        }
    }

    pub fn word(self) -> &'static str {
        match self {
            Direction::In => "in",
            Direction::Out => "out",
            Direction::Any => "any",
        }
    }

    pub(crate) fn place(self) -> usize {
        match self {
            Direction::In => 0,
            Direction::Out => 1,
            Direction::Any => 2,
        }
    }
}

/// How ties are handled in the Spearman correlation. Ranks are average ranks either way.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Method {
    /// Pearson's correlation of the ranks: the usual Spearman coefficient with ties.
    PearsonOnRanks,
    /// 1 − 6 Σ d² / (N (N² − 1)) on the average ranks: the article's equation 1 as written,
    /// which is exact only without ties.
    NoTiesFormula,
}

impl Method {
    pub fn parse(word: &str) -> Result<Method, Error> {
        match word {
            "pearson-on-ranks" => Ok(Method::PearsonOnRanks),
            "no-ties-formula" => Ok(Method::NoTiesFormula),
            other => Err(Error::Argument(format!(
                "a correlation method is \"pearson-on-ranks\" or \"no-ties-formula\", not \"{other}\""
            ))),
        }
    }

    pub fn word(self) -> &'static str {
        match self {
            Method::PearsonOnRanks => "pearson-on-ranks",
            Method::NoTiesFormula => "no-ties-formula",
        }
    }
}

/// What a removal takes with it, and so which copies of a node the interconnectedness counts
/// afterwards.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Cascade {
    /// Only the removed parts go: a removed node's place in every layer, and every node's
    /// place in a removed layer. Every other node keeps the layers it was active in at the
    /// reference (when the context was set, or the last snapshot), even where the removal took
    /// all its links.
    None,
    /// A node left with no links in a layer is inactive there: activity is read from the links
    /// as they are now.
    Activity,
    /// `Activity`, and a node that has lost every source of a resource stops passing that
    /// resource on, and so on down the chain (`removal::Experiment`).
    Flow,
}

impl Cascade {
    pub fn parse(word: &str) -> Result<Cascade, Error> {
        match word {
            "none" => Ok(Cascade::None),
            "activity" => Ok(Cascade::Activity),
            "flow" => Ok(Cascade::Flow),
            other => Err(Error::Argument(format!(
                "a cascade is \"none\", \"activity\" or \"flow\", not \"{other}\""
            ))),
        }
    }

    pub fn word(self) -> &'static str {
        match self {
            Cascade::None => "none",
            Cascade::Activity => "activity",
            Cascade::Flow => "flow",
        }
    }
}

/// The nodes a link counts for in one direction: its first end, and its second when that is a
/// different node and the direction takes both ends.
pub(crate) fn counted(edge: &Edge, directed: bool, direction: Direction) -> (usize, Option<usize>) {
    let other = (edge.to != edge.from).then_some(edge.to);
    if !directed {
        return (edge.from, other);
    }
    match direction {
        Direction::Out => (edge.from, None),
        Direction::In => (edge.to, None),
        Direction::Any => (edge.from, other),
    }
}

/// The reference the relative measures compare with: which node was active in which layer, in
/// each direction, and the sum of k (k − 1) over the nodes.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct Reference {
    /// By [`Direction::place`], then layer by layer, one flag per node.
    pub(crate) active: [Vec<bool>; 3],
    pub(crate) sums: [u64; 3],
}

/// What a snapshot keeps: the links, the marks and the reference.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct Snapshot {
    pub(crate) edges: Vec<Vec<Edge>>,
    pub(crate) removed: Vec<bool>,
    pub(crate) removed_layers: Vec<bool>,
    pub(crate) reference: Reference,
}

/// A multiplex network: the context a model sets.
///
/// Nodes are numbered by their place in who order; `who` gives each one's who number. Layers
/// are in the order the model named them, which is the order of every list of layers. The node
/// and layer counts never change: a removed node stays, without links and marked, and a removed
/// layer stays, empty and marked, so every measure divides by the counts the context began with.
#[derive(Debug, Clone, PartialEq)]
pub struct Multiplex {
    pub(crate) who: Vec<i64>,
    pub(crate) layers: Vec<Layer>,
    pub(crate) removed: Vec<bool>,
    pub(crate) removed_layers: Vec<bool>,
    pub(crate) activity: Direction,
    pub(crate) method: Method,
    pub(crate) cascade: Cascade,
    pub(crate) reference: Reference,
    pub(crate) snapshots: Vec<(String, Snapshot)>,
}

impl Multiplex {
    /// `multiplex:set-context`: the nodes' who numbers, in rising order, and the layers. The
    /// network as given is the reference for the relative measures until a snapshot is taken.
    pub fn new(who: Vec<i64>, layers: Vec<Layer>) -> Result<Multiplex, Error> {
        if let Some(pair) = who.windows(2).find(|pair| pair[0] >= pair[1]) {
            return Err(Error::Argument(format!(
                "the nodes are to be in who order, each once: {} is followed by {}",
                pair[0], pair[1]
            )));
        }
        for (place, layer) in layers.iter().enumerate() {
            if layers[..place].iter().any(|l| l.name == layer.name) {
                return Err(Error::Argument(format!(
                    "the layer \"{}\" is named twice",
                    layer.name
                )));
            }
            check_edges(&layer.name, &layer.edges, who.len())?;
        }
        let mut net = Multiplex {
            removed: vec![false; who.len()],
            removed_layers: vec![false; layers.len()],
            who,
            layers,
            activity: Direction::Any,
            method: Method::PearsonOnRanks,
            cascade: Cascade::Activity,
            reference: Reference {
                active: [Vec::new(), Vec::new(), Vec::new()],
                sums: [0; 3],
            },
            snapshots: Vec::new(),
        };
        net.reference = net.take_reference();
        Ok(net)
    }

    /// The number of nodes, N₀.
    pub fn nodes(&self) -> usize {
        self.who.len()
    }

    /// The nodes' who numbers, in order.
    pub fn who(&self) -> &[i64] {
        &self.who
    }

    /// The place of the node with this who number.
    pub fn node(&self, who: i64) -> Result<usize, Error> {
        self.who
            .binary_search(&who)
            .map_err(|_| Error::UnknownNode(who))
    }

    /// The layers, in order; L₀ is their number.
    pub fn layers(&self) -> &[Layer] {
        &self.layers
    }

    /// `multiplex:layers`: the layer names, in order.
    pub fn layer_names(&self) -> Vec<String> {
        self.layers.iter().map(|l| l.name.clone()).collect()
    }

    /// The place of the layer with this name.
    pub fn layer(&self, name: &str) -> Result<usize, Error> {
        self.layers
            .iter()
            .position(|l| l.name == name)
            .ok_or_else(|| Error::UnknownLayer(name.to_string()))
    }

    /// `multiplex:set-layer-attributes`: the layer's group attributes, replacing earlier ones.
    /// A name given twice keeps its last value.
    pub fn set_layer_attributes(&mut self, layer: usize, pairs: &[(&str, &str)]) {
        let mut attributes: Vec<(String, String)> = Vec::new();
        for (name, value) in pairs {
            match attributes.iter_mut().find(|(n, _)| n == name) {
                Some(entry) => entry.1 = value.to_string(),
                None => attributes.push((name.to_string(), value.to_string())),
            }
        }
        self.layers[layer].attributes = attributes;
    }

    /// `multiplex:layers-where`: the places of the layers whose attribute has this value, in
    /// order. An attribute no layer has is an error; a value no layer has gives no layers.
    pub fn layers_where(&self, attribute: &str, value: &str) -> Result<Vec<usize>, Error> {
        self.groups(attribute)?;
        Ok((0..self.layers.len())
            .filter(|&l| self.layers[l].attribute(attribute) == Some(value))
            .collect())
    }

    /// `multiplex:groups`: the distinct values of an attribute, sorted.
    pub fn groups(&self, attribute: &str) -> Result<Vec<String>, Error> {
        let mut values: Vec<String> = self
            .layers
            .iter()
            .filter_map(|l| l.attribute(attribute))
            .map(str::to_string)
            .collect();
        if values.is_empty() {
            return Err(Error::UnknownAttribute(attribute.to_string()));
        }
        values.sort();
        values.dedup();
        Ok(values)
    }

    /// `multiplex:set-activity`: the direction in which a node has to have a link in a layer to
    /// count as active there, for the interconnectedness and the experiments.
    pub fn set_activity(&mut self, direction: Direction) {
        self.activity = direction;
    }

    pub fn activity(&self) -> Direction {
        self.activity
    }

    /// `multiplex:set-correlation-method`.
    pub fn set_correlation_method(&mut self, method: Method) {
        self.method = method;
    }

    pub fn correlation_method(&self) -> Method {
        self.method
    }

    /// `multiplex:set-cascade`.
    pub fn set_cascade(&mut self, cascade: Cascade) {
        self.cascade = cascade;
    }

    pub fn cascade(&self) -> Cascade {
        self.cascade
    }

    /// `multiplex:info`: the settings, as names and values. The engine adds which
    /// implementation it is.
    pub fn info(&self) -> Vec<(String, String)> {
        vec![
            ("nodes".to_string(), self.who.len().to_string()),
            ("layers".to_string(), self.layers.len().to_string()),
            ("activity".to_string(), self.activity.word().to_string()),
            (
                "correlation-method".to_string(),
                self.method.word().to_string(),
            ),
            ("cascade".to_string(), self.cascade.word().to_string()),
        ]
    }

    /// Gives every layer its links anew, as the model has them now, keeping the settings, the
    /// marks, the reference and the snapshots: what the engine does before a primitive reads
    /// a model whose links have changed.
    pub fn replace_links(&mut self, edges: Vec<Vec<Edge>>) -> Result<(), Error> {
        if edges.len() != self.layers.len() {
            return Err(Error::Argument(format!(
                "{} lists of links for {} layers",
                edges.len(),
                self.layers.len()
            )));
        }
        for (layer, list) in self.layers.iter().zip(&edges) {
            check_edges(&layer.name, list, self.who.len())?;
        }
        for (layer, list) in self.layers.iter_mut().zip(edges) {
            layer.edges = list;
        }
        Ok(())
    }

    /// Whether a removal took the layer out.
    pub fn is_layer_removed(&self, layer: usize) -> bool {
        self.removed_layers[layer]
    }

    /// Each node's number of links in one layer, in one direction.
    pub fn degrees(&self, layer: usize, direction: Direction) -> Vec<u64> {
        let layer = &self.layers[layer];
        let mut counts = vec![0u64; self.who.len()];
        for edge in &layer.edges {
            let (first, second) = counted(edge, layer.directed, direction);
            counts[first] += 1;
            if let Some(second) = second {
                counts[second] += 1;
            }
        }
        counts
    }

    /// Each node's strength in one layer, in one direction: the sum of its links' weights, in
    /// link order.
    pub fn layer_strengths(&self, layer: usize, direction: Direction) -> Vec<f64> {
        let layer = &self.layers[layer];
        let mut sums = vec![0.0; self.who.len()];
        for edge in &layer.edges {
            let (first, second) = counted(edge, layer.directed, direction);
            sums[first] += edge.weight;
            if let Some(second) = second {
                sums[second] += edge.weight;
            }
        }
        sums
    }

    /// Whether each node has a link in each layer, in one direction, as the links are now:
    /// layer by layer, one flag per node.
    pub fn active(&self, direction: Direction) -> Vec<bool> {
        let n = self.who.len();
        let mut flags = vec![false; n * self.layers.len()];
        for (l, layer) in self.layers.iter().enumerate() {
            for edge in &layer.edges {
                let (first, second) = counted(edge, layer.directed, direction);
                flags[l * n + first] = true;
                if let Some(second) = second {
                    flags[l * n + second] = true;
                }
            }
        }
        flags
    }

    /// The copies the interconnectedness counts, under the context's cascade: layer by layer,
    /// one flag per node (the flag of node i in layer α is at α · N + i). Under
    /// [`Cascade::None`] they are the reference's, less the removed nodes and layers;
    /// otherwise a node has a copy where it has a link in the direction given. Every removal
    /// only takes copies away, under every cascade; `tests/properties.rs` checks it.
    pub fn copies(&self, direction: Direction) -> Vec<bool> {
        if self.cascade != Cascade::None {
            return self.active(direction);
        }
        let n = self.who.len();
        let mut flags = self.reference.active[direction.place()].clone();
        for (place, flag) in flags.iter_mut().enumerate() {
            if self.removed[place % n] || self.removed_layers[place / n] {
                *flag = false;
            }
        }
        flags
    }

    pub(crate) fn take_reference(&self) -> Reference {
        let n = self.who.len();
        let active = Direction::ALL.map(|d| self.active(d));
        let sums = [0, 1, 2].map(|d| interlayer_sum(&active[d], n));
        Reference { active, sums }
    }
}

/// The sum over the nodes of k (k − 1), with k the number of layers a node has a copy in.
pub(crate) fn interlayer_sum(copies: &[bool], n: usize) -> u64 {
    let mut k = vec![0u64; n];
    for (place, &flag) in copies.iter().enumerate() {
        if flag {
            k[place % n] += 1;
        }
    }
    k.iter().map(|&k| k * k.saturating_sub(1)).sum()
}

fn check_edges(layer: &str, edges: &[Edge], nodes: usize) -> Result<(), Error> {
    for (place, edge) in edges.iter().enumerate() {
        if edge.from >= nodes || edge.to >= nodes {
            return Err(Error::Argument(format!(
                "link {place} of the layer \"{layer}\" has an end outside the context's {nodes} nodes"
            )));
        }
        if !edge.weight.is_finite() {
            return Err(Error::Argument(format!(
                "link {place} of the layer \"{layer}\" has the weight {}, which is not a number",
                edge.weight
            )));
        }
    }
    Ok(())
}

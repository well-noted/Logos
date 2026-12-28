//! The `multiplex` extension's primitives, run by the
//! `multiplex` crate: a context of nodes and layers, each layer a link breed, the
//! measures across layers, removals with their cascades, snapshots and robustness curves.
//! `multiplex/primitives.toml` says what each primitive does and names the crate's function
//! that does it; this file only hands the model's turtles and links to that function and its
//! result back.
//!
//! The context holds the nodes (the turtles' who numbers when it was set, which never change)
//! and the layers' breeds. Before a primitive reads the network, the layers' links are read
//! from the world anew, in link order, so the measures follow what the model has done to its
//! links. A removal runs in the crate and then takes the same links from the world; a restore
//! puts the links of a snapshot back with every variable they had.

use multiplex::edgelist::EdgeList;
use multiplex::{Cascade, Criterion, Direction, Edge, Layer, Method, Multiplex, Targeting, Unit};

use crate::code::Node;
use crate::eval::{Env, Error, Exec, Flow, Machine, Result};
use crate::rng::{Draws, Generator};
use crate::value::{Agent, AgentKind, AgentSet, BreedId, LinkKey, List, Value, Who};
use crate::world::{LinkVar, World};

use super::Prim;

/// A `multiplex:` primitive the engine runs.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MultiplexOp {
    SetContext,
    SetWeight,
    SetLayerAttributes,
    SetActivity,
    SetCorrelationMethod,
    Layers,
    LayersWhere,
    Groups,
    Info,
    ImportEdgelist,
    ImportReport,
    LastRemoved,
    ExportEdgelist,
    LayerCount,
    LayerCountOf,
    Degree,
    DegreeOf,
    AggregateDegree,
    AggregateDegreeOf,
    Strength,
    StrengthOf,
    Strengths,
    StrengthsOf,
    Participation,
    ParticipationOf,
    WeightedParticipation,
    WeightedParticipationOf,
    Removed,
    RemovedOf,
    PairOverlap,
    LayerOverlap,
    EdgeOverlap,
    LayerCorrelation,
    CorrelationMatrix,
    Interconnectedness,
    RelativeInterconnectedness,
    Components,
    LargestComponentShare,
    SetCascade,
    RemoveNodes,
    RemoveLayers,
    RemoveGroup,
    RankNodes,
    RankGroups,
    Snapshot,
    Restore,
    RobustnessCurve,
}

const NAMES: &[(&str, MultiplexOp)] = &[
    ("multiplex:set-context", MultiplexOp::SetContext),
    ("multiplex:set-weight", MultiplexOp::SetWeight),
    (
        "multiplex:set-layer-attributes",
        MultiplexOp::SetLayerAttributes,
    ),
    ("multiplex:set-activity", MultiplexOp::SetActivity),
    (
        "multiplex:set-correlation-method",
        MultiplexOp::SetCorrelationMethod,
    ),
    ("multiplex:layers", MultiplexOp::Layers),
    ("multiplex:layers-where", MultiplexOp::LayersWhere),
    ("multiplex:groups", MultiplexOp::Groups),
    ("multiplex:info", MultiplexOp::Info),
    ("multiplex:import-edgelist", MultiplexOp::ImportEdgelist),
    ("multiplex:import-report", MultiplexOp::ImportReport),
    ("multiplex:last-removed", MultiplexOp::LastRemoved),
    ("multiplex:export-edgelist", MultiplexOp::ExportEdgelist),
    ("multiplex:layer-count", MultiplexOp::LayerCount),
    ("multiplex:layer-count-of", MultiplexOp::LayerCountOf),
    ("multiplex:degree", MultiplexOp::Degree),
    ("multiplex:degree-of", MultiplexOp::DegreeOf),
    ("multiplex:aggregate-degree", MultiplexOp::AggregateDegree),
    (
        "multiplex:aggregate-degree-of",
        MultiplexOp::AggregateDegreeOf,
    ),
    ("multiplex:strength", MultiplexOp::Strength),
    ("multiplex:strength-of", MultiplexOp::StrengthOf),
    ("multiplex:strengths", MultiplexOp::Strengths),
    ("multiplex:strengths-of", MultiplexOp::StrengthsOf),
    ("multiplex:participation", MultiplexOp::Participation),
    ("multiplex:participation-of", MultiplexOp::ParticipationOf),
    (
        "multiplex:weighted-participation",
        MultiplexOp::WeightedParticipation,
    ),
    (
        "multiplex:weighted-participation-of",
        MultiplexOp::WeightedParticipationOf,
    ),
    ("multiplex:removed?", MultiplexOp::Removed),
    ("multiplex:removed?-of", MultiplexOp::RemovedOf),
    ("multiplex:pair-overlap", MultiplexOp::PairOverlap),
    ("multiplex:layer-overlap", MultiplexOp::LayerOverlap),
    ("multiplex:edge-overlap", MultiplexOp::EdgeOverlap),
    ("multiplex:layer-correlation", MultiplexOp::LayerCorrelation),
    (
        "multiplex:correlation-matrix",
        MultiplexOp::CorrelationMatrix,
    ),
    (
        "multiplex:interconnectedness",
        MultiplexOp::Interconnectedness,
    ),
    (
        "multiplex:relative-interconnectedness",
        MultiplexOp::RelativeInterconnectedness,
    ),
    ("multiplex:components", MultiplexOp::Components),
    (
        "multiplex:largest-component-share",
        MultiplexOp::LargestComponentShare,
    ),
    ("multiplex:set-cascade", MultiplexOp::SetCascade),
    ("multiplex:remove-nodes", MultiplexOp::RemoveNodes),
    ("multiplex:remove-layers", MultiplexOp::RemoveLayers),
    ("multiplex:remove-group", MultiplexOp::RemoveGroup),
    ("multiplex:rank-nodes", MultiplexOp::RankNodes),
    ("multiplex:rank-groups", MultiplexOp::RankGroups),
    ("multiplex:snapshot", MultiplexOp::Snapshot),
    ("multiplex:restore", MultiplexOp::Restore),
    ("multiplex:robustness-curve", MultiplexOp::RobustnessCurve),
];

impl MultiplexOp {
    /// The `multiplex:` primitive with this name (lower case), if the engine has it.
    pub fn from_name(name: &str) -> Option<MultiplexOp> {
        NAMES.iter().find(|(n, _)| *n == name).map(|(_, op)| *op)
    }

    /// The name, upper case as NetLogo writes it in messages.
    pub fn name(self) -> String {
        NAMES
            .iter()
            .find(|(_, op)| *op == self)
            .map(|(n, _)| n.to_ascii_uppercase())
            .unwrap_or_default()
    }

    /// The names the engine runs, as a model writes them: `multiplex/primitives.toml` lists
    /// the same ones (`tests/multiplex.rs`).
    pub fn names() -> Vec<&'static str> {
        NAMES.iter().map(|(n, _)| *n).collect()
    }

    /// Whether this is a node reporter, in its turtle form or its observer form.
    fn is_node_reporter(self) -> bool {
        use MultiplexOp::*;
        matches!(
            self,
            LayerCount
                | Degree
                | AggregateDegree
                | Strength
                | Strengths
                | Participation
                | WeightedParticipation
                | Removed
        ) || self.takes_node()
    }

    /// Whether the answer depends on the links as the model has them, so the extension's copy
    /// is refreshed before it is asked.
    fn reads_links(self) -> bool {
        use MultiplexOp::*;
        !matches!(
            self,
            Layers | LayersWhere | Groups | Info | ImportReport | LastRemoved
        )
    }

    /// Whether this is the observer form of a node reporter, which takes the node first.
    fn takes_node(self) -> bool {
        use MultiplexOp::*;
        matches!(
            self,
            LayerCountOf
                | DegreeOf
                | AggregateDegreeOf
                | StrengthOf
                | StrengthsOf
                | ParticipationOf
                | WeightedParticipationOf
                | RemovedOf
        )
    }
}

/// The extension's state in a model: the weight variable, the context, and what the last
/// import found.
#[derive(Debug, Default)]
pub struct MultiplexState {
    /// The link variable that holds weights, upper case; `WEIGHT` when none was set.
    weight: Option<String>,
    context: Option<Context>,
    import: Option<Import>,
    /// How many links the last removal command took, the cascade's included: what
    /// `multiplex:last-removed` reports. 0 before a removal, and after a new context or a restore.
    last_removed: usize,
}

/// The context `multiplex:set-context` made.
#[derive(Debug)]
struct Context {
    net: Multiplex,
    /// The nodes, in who order: the same turtles as `net.who()`.
    who: Vec<Who>,
    /// Each layer's link breed, in layer order.
    breeds: Vec<BreedId>,
    /// What each snapshot holds of the world: every link of the layers, with its variables.
    saved: Vec<(String, Vec<SavedLink>)>,
}

/// One link of a snapshot: its ends and breed, and every variable it can be given back.
#[derive(Debug, Clone)]
struct SavedLink {
    key: LinkKey,
    values: Vec<(LinkVar, Value)>,
}

/// What `multiplex:import-edgelist` found in its file and made of it.
#[derive(Debug, Clone, Copy, Default)]
struct Import {
    rows: usize,
    links: usize,
    turtles: usize,
    interlayer_rows: usize,
    interlayer_weight: f64,
    self_links: usize,
    repeated_rows: usize,
}

/// An error of the extension, which NetLogo shows with this prefix.
fn failed(message: impl std::fmt::Display) -> Error {
    Error::runtime(format!("Extension exception: {message}"))
}

fn no_context() -> Error {
    failed("multiplex:set-context has not been run")
}

/// The model's generator as the crate's random removals draw from it.
struct Rng<'g>(&'g mut Generator);

impl multiplex::Draws for Rng<'_> {
    fn next_int(&mut self, bound: i32) -> i32 {
        self.0.next_int(bound)
    }
}

/// Each layer's links, in link order: the world's keys, and the same links as the crate's edges.
type LayerLinks = (Vec<Vec<LinkKey>>, Vec<Vec<Edge>>);

/// The layers' links as the world has them now, among the context's nodes: each layer's links
/// in link order, as the world's keys and as the crate's edges. A layer's weight is the weight
/// variable of its breed, or 1 for a breed without it.
fn links_now(world: &World, who: &[Who], breeds: &[BreedId], weight: &str) -> Result<LayerLinks> {
    let variables: Vec<Option<LinkVar>> = breeds
        .iter()
        .map(|&breed| world.link_var(breed, weight))
        .collect();
    let mut keys = vec![Vec::new(); breeds.len()];
    let mut edges = vec![Vec::new(); breeds.len()];
    // One pass over the world's links, which are in link order, so each layer's are too.
    for agent in world.members(&AgentSet::Links) {
        let Agent::Link(key) = agent else { continue };
        let Some(layer) = breeds.iter().position(|&breed| breed == key.breed) else {
            continue;
        };
        let (Ok(from), Ok(to)) = (who.binary_search(&key.end1), who.binary_search(&key.end2))
        else {
            continue;
        };
        let weight = match variables[layer] {
            None => 1.0,
            Some(variable) => match world.get_link(key, variable)? {
                Value::Number(n) => n,
                other => {
                    return Err(failed(format!(
                        "the weight of {} is {}, which is not a number",
                        crate::dump::dump(world, &Value::Link(key), true),
                        crate::dump::dump(world, &other, true)
                    )));
                }
            },
        };
        keys[layer].push(key);
        edges[layer].push(Edge { from, to, weight });
    }
    Ok((keys, edges))
}

/// The place of a layer by its name, whatever its case (NetLogo's names have none).
fn layer_named(net: &Multiplex, name: &str) -> Result<usize> {
    net.layers()
        .iter()
        .position(|l| l.name.eq_ignore_ascii_case(name))
        .ok_or_else(|| failed(multiplex::Error::UnknownLayer(name.to_string())))
}

fn strings(items: impl IntoIterator<Item = String>) -> Value {
    Value::list(items.into_iter().map(|s| Value::string(&s)).collect())
}

fn numbers(items: impl IntoIterator<Item = f64>) -> Value {
    Value::list(items.into_iter().map(Value::Number).collect())
}

fn pair(name: &str, value: Value) -> Value {
    Value::list(vec![Value::string(name), value])
}

impl Context {
    fn node(&self, who: Who) -> Result<usize> {
        self.who
            .binary_search(&who)
            .map_err(|_| failed(multiplex::Error::UnknownNode(i64::from(who.0))))
    }

    fn turtles(&self, nodes: &[usize]) -> Value {
        Value::list(nodes.iter().map(|&n| Value::Turtle(self.who[n])).collect())
    }
}

impl Machine<'_> {
    /// The weight variable's name, upper case.
    fn mux_weight(&self) -> String {
        self.io
            .multiplex
            .weight
            .clone()
            .unwrap_or_else(|| "WEIGHT".to_string())
    }

    /// The context, with its layers' links read from the world anew; and the world's keys of
    /// those links, layer by layer in link order.
    fn mux_sync(&mut self) -> Result<(&mut Context, Vec<Vec<LinkKey>>)> {
        let weight = self.mux_weight();
        let ctx = self.io.multiplex.context.as_mut().ok_or_else(no_context)?;
        let (keys, edges) = links_now(self.world, &ctx.who, &ctx.breeds, &weight)?;
        ctx.net.replace_links(edges).map_err(failed)?;
        Ok((ctx, keys))
    }

    fn mux_string(&mut self, prim: Prim, args: &[Node], i: usize, env: Env) -> Result<String> {
        Ok(self.string_arg(prim, args, i, env)?.to_string())
    }

    /// A list of strings.
    fn mux_strings(&self, prim: Prim, list: &List) -> Result<Vec<String>> {
        list.iter()
            .map(|v| match v {
                Value::String(s) => Ok(s.to_string()),
                other => Err(self.type_error(prim, "a string", other)),
            })
            .collect()
    }

    fn mux_direction(
        &mut self,
        prim: Prim,
        args: &[Node],
        i: usize,
        env: Env,
    ) -> Result<Direction> {
        let word = self.string_arg(prim, args, i, env)?;
        Direction::parse(&word).map_err(failed)
    }

    /// A link breed by its name, as a layer: `links` is not one.
    fn mux_breed(&self, name: &str) -> Result<BreedId> {
        self.world
            .layout()
            .breed_id(name)
            .filter(|&b| b != BreedId::LINKS && self.world.layout().breed(b).is_link)
            .ok_or_else(|| failed(format!("\"{name}\" is not a link breed")))
    }

    /// The nodes of a turtleset, as places in the context, in who order.
    fn mux_nodes(&self, ctx: &Context, set: &AgentSet) -> Result<Vec<usize>> {
        if set.kind() != AgentKind::Turtles {
            return Err(failed("expected a turtleset"));
        }
        let mut nodes = Vec::new();
        for who in self.world.turtle_members(set) {
            nodes.push(ctx.node(who)?);
        }
        nodes.sort_unstable();
        nodes.dedup();
        Ok(nodes)
    }

    pub(crate) fn exec_multiplex(&mut self, op: MultiplexOp, args: &[Node], env: Env) -> Exec {
        use MultiplexOp::*;
        let prim = Prim::Multiplex(op);
        match op {
            SetContext => {
                let nodes = self.agentset_arg(prim, args, 0, env)?;
                if nodes.kind() != AgentKind::Turtles {
                    return Err(failed(
                        "multiplex:set-context expects a turtleset and a list of link breed names",
                    ));
                }
                let names = self.list_arg(prim, args, 1, env)?;
                let names = self.mux_strings(prim, &names)?;
                let mut who = self.world.turtle_members(&nodes);
                who.sort_unstable();
                who.dedup();
                let mut breeds = Vec::with_capacity(names.len());
                for name in &names {
                    let breed = self.mux_breed(name)?;
                    if breeds.contains(&breed) {
                        return Err(failed(format!("the layer \"{name}\" is named twice")));
                    }
                    breeds.push(breed);
                }
                let (_, edges) = links_now(self.world, &who, &breeds, &self.mux_weight())?;
                let layers = names
                    .iter()
                    .zip(&breeds)
                    .zip(edges)
                    .map(|((name, &breed), edges)| {
                        Layer::new(name, self.world.layout().breed(breed).directed, edges)
                    })
                    .collect();
                let net = Multiplex::new(who.iter().map(|w| i64::from(w.0)).collect(), layers)
                    .map_err(failed)?;
                self.io.multiplex.context = Some(Context {
                    net,
                    who,
                    breeds,
                    saved: Vec::new(),
                });
                self.io.multiplex.last_removed = 0;
            }
            SetWeight => {
                let variable = self.string_arg(prim, args, 0, env)?;
                self.io.multiplex.weight = Some(variable.to_ascii_uppercase());
            }
            SetLayerAttributes => {
                let layer = self.string_arg(prim, args, 0, env)?;
                let list = self.list_arg(prim, args, 1, env)?;
                let mut pairs: Vec<(String, String)> = Vec::new();
                for item in list.iter() {
                    let words = match item {
                        Value::List(words) if words.len() == 2 => self.mux_strings(prim, words)?,
                        other => {
                            return Err(self.type_error(prim, "a list of [name value]", other));
                        }
                    };
                    pairs.push((words[0].clone(), words[1].clone()));
                }
                let ctx = self.io.multiplex.context.as_mut().ok_or_else(no_context)?;
                let layer = layer_named(&ctx.net, &layer)?;
                let pairs: Vec<(&str, &str)> = pairs
                    .iter()
                    .map(|(n, v)| (n.as_str(), v.as_str()))
                    .collect();
                ctx.net.set_layer_attributes(layer, &pairs);
            }
            SetActivity => {
                let direction = self.mux_direction(prim, args, 0, env)?;
                let ctx = self.io.multiplex.context.as_mut().ok_or_else(no_context)?;
                ctx.net.set_activity(direction);
            }
            SetCorrelationMethod => {
                let word = self.string_arg(prim, args, 0, env)?;
                let method = Method::parse(&word).map_err(failed)?;
                let ctx = self.io.multiplex.context.as_mut().ok_or_else(no_context)?;
                ctx.net.set_correlation_method(method);
            }
            SetCascade => {
                let word = self.string_arg(prim, args, 0, env)?;
                let cascade = Cascade::parse(&word).map_err(failed)?;
                let ctx = self.io.multiplex.context.as_mut().ok_or_else(no_context)?;
                ctx.net.set_cascade(cascade);
            }
            ImportEdgelist => self.mux_import(args, env)?,
            ExportEdgelist => {
                let name = self.string_arg(prim, args, 0, env)?;
                let path = self.path(&name);
                let (ctx, _) = self.mux_sync()?;
                let text = EdgeList::of(&ctx.net).write();
                std::fs::write(&path, text)
                    .map_err(|e| failed(format!("{} can't be written: {e}", path.display())))?;
            }
            Snapshot => {
                let name = self.mux_string(prim, args, 0, env)?;
                let weight = self.mux_weight();
                let world = &*self.world;
                let ctx = self.io.multiplex.context.as_mut().ok_or_else(no_context)?;
                let (keys, edges) = links_now(world, &ctx.who, &ctx.breeds, &weight)?;
                ctx.net.replace_links(edges).map_err(failed)?;
                let mut links = Vec::new();
                for key in keys.into_iter().flatten() {
                    let mut values = Vec::new();
                    for variable in world.link_var_names(key.breed) {
                        if matches!(variable, "END1" | "END2" | "BREED") {
                            continue;
                        }
                        if let Some(var) = world.link_var(key.breed, variable) {
                            values.push((var, world.get_link(key, var)?));
                        }
                    }
                    links.push(SavedLink { key, values });
                }
                ctx.net.snapshot(&name);
                match ctx.saved.iter_mut().find(|(n, _)| *n == name) {
                    Some(entry) => entry.1 = links,
                    None => ctx.saved.push((name, links)),
                }
            }
            RemoveNodes | RemoveLayers | RemoveGroup => {
                let removed = self.mux_remove(op, args, env)?;
                self.io.multiplex.last_removed = removed;
            }
            Restore => {
                self.io.multiplex.last_removed = 0;
                let name = self.mux_string(prim, args, 0, env)?;
                let weight = self.mux_weight();
                let ctx = self.io.multiplex.context.as_mut().ok_or_else(no_context)?;
                ctx.net.restore(&name).map_err(failed)?;
                let saved = ctx
                    .saved
                    .iter()
                    .find(|(n, _)| *n == name)
                    .map(|(_, links)| links.clone())
                    .unwrap_or_default();
                // The links the layers have now and the snapshot doesn't go; those it has come
                // back, each with the variables it had. A link whose end has died since can't.
                let (now, _) = links_now(self.world, &ctx.who, &ctx.breeds, &weight)?;
                let ends = |k: LinkKey| (k.end1, k.end2, k.breed);
                let kept: std::collections::HashSet<(Who, Who, BreedId)> =
                    saved.iter().map(|link| ends(link.key)).collect();
                for key in now.into_iter().flatten() {
                    if !kept.contains(&ends(key)) {
                        self.world.kill_link(key);
                    }
                }
                for link in saved {
                    let SavedLink { key, values } = link;
                    let (end1, end2, breed) = ends(key);
                    // The link there now, which may have been made again since the snapshot.
                    let key = match self.world.link_named(end1, end2, breed) {
                        Some(key) => key,
                        None => {
                            if !self.world.turtle_alive(end1) || !self.world.turtle_alive(end2) {
                                continue;
                            }
                            let directed = self.world.layout().breed(breed).directed;
                            let made =
                                self.world.create_loaded_link(end1, end2, breed, directed)?;
                            let Some(key) = made else { continue };
                            key
                        }
                    };
                    for (variable, value) in values {
                        self.world.set_link(key, variable, value)?;
                    }
                }
            }
            _ => {
                return Err(Error::runtime(format!(
                    "{} is a reporter, not a command",
                    prim.name()
                )));
            }
        }
        Ok(Flow::Next)
    }

    /// `multiplex:import-edgelist`: the file's rows within layers as links of the breeds the
    /// map gives, between the turtles whose who numbers are the node numbers.
    fn mux_import(&mut self, args: &[Node], env: Env) -> Result<()> {
        let prim = Prim::Multiplex(MultiplexOp::ImportEdgelist);
        let name = self.string_arg(prim, args, 0, env)?;
        let map_list = self.list_arg(prim, args, 1, env)?;
        let mut map: Vec<(i64, BreedId)> = Vec::new();
        for item in map_list.iter() {
            let entry = match item {
                Value::List(entry) if entry.len() == 2 => entry,
                other => return Err(self.type_error(prim, "a list of [number name]", other)),
            };
            let (Some(Value::Number(number)), Some(Value::String(breed))) =
                (entry.get(0), entry.get(1))
            else {
                return Err(self.type_error(prim, "a list of [number name]", item));
            };
            if number.fract() != 0.0 {
                return Err(failed(format!(
                    "a layer number is a whole number, not {number}"
                )));
            }
            map.push((*number as i64, self.mux_breed(breed)?));
        }
        let path = self.path(&name);
        let text = logos_platform_fs::read_to_string(&path)
            .map_err(|e| failed(format!("{} can't be read: {e}", path.display())))?;
        let list = EdgeList::parse(&text).map_err(failed)?;
        let breed_of = |layer: i64| map.iter().find(|(n, _)| *n == layer).map(|(_, b)| *b);

        // Everything is checked before anything is made.
        let next = self.world.next_who();
        let mut most: Option<u64> = None;
        for row in &list.rows {
            for node in [row.from, row.to] {
                let Ok(node) = u64::try_from(node) else {
                    return Err(failed(format!(
                        "the node number {node} can't be a who number"
                    )));
                };
                if node < next && !self.world.turtle_alive(Who(node as u32)) {
                    return Err(failed(format!(
                        "the file has a node {node}, and turtle {node} has died"
                    )));
                }
                most = Some(most.map_or(node, |m| m.max(node)));
            }
            if !row.is_interlayer() && breed_of(row.layer_from).is_none() {
                return Err(failed(format!(
                    "the file has a layer {} that the map gives no breed",
                    row.layer_from
                )));
            }
        }
        let missing = most.map_or(0, |most| (most + 1).saturating_sub(next));
        if missing > 10_000_000 {
            return Err(failed(format!(
                "the file's largest node number is {}, which would make {missing} turtles",
                most.unwrap_or(0)
            )));
        }

        // The links must be able to be made and their weights kept: NetLogo keeps links with
        // and without a breed apart, and a weight is a number.
        let weight = self.mux_weight();
        let makes_links = list
            .rows
            .iter()
            .any(|row| !row.is_interlayer() && row.from != row.to);
        if makes_links
            && !self
                .world
                .members(&AgentSet::LinkBreed(BreedId::LINKS))
                .is_empty()
        {
            return Err(failed(
                "the model has links of no breed, and a world can't hold links with and without \
                 a breed",
            ));
        }
        for &(_, breed) in &map {
            let holds_numbers = match self.world.link_var(breed, &weight) {
                None => true,
                Some(variable) => matches!(
                    variable,
                    LinkVar::Own(_) | LinkVar::BreedOwn(_) | LinkVar::Thickness | LinkVar::Label
                ),
            };
            if !holds_numbers {
                return Err(failed(format!(
                    "the weight variable {} can't hold a weight",
                    weight.to_ascii_lowercase()
                )));
            }
        }
        for agent in self.world.members(&AgentSet::Links) {
            let Agent::Link(key) = agent else { continue };
            if !map.iter().any(|&(_, breed)| breed == key.breed) {
                continue;
            }
            let Some(variable) = self.world.link_var(key.breed, &weight) else {
                continue;
            };
            let value = self.world.get_link(key, variable)?;
            if !matches!(value, Value::Number(_)) {
                return Err(failed(format!(
                    "the weight of {} is {}, which is not a number",
                    crate::dump::dump(self.world, &Value::Link(key), true),
                    crate::dump::dump(self.world, &value, true)
                )));
            }
        }

        let mut found = Import {
            rows: list.rows.len(),
            turtles: missing as usize,
            ..Import::default()
        };
        self.world
            .create_turtles(missing as usize, BreedId::TURTLES);
        // The rows between layers: their one weight when they all have the same, else the mean.
        let mut interlayer_sum = 0.0;
        let mut interlayer_same: Option<f64> = None;
        for row in &list.rows {
            if row.is_interlayer() {
                found.interlayer_rows += 1;
                interlayer_sum += row.weight;
                if found.interlayer_rows == 1 {
                    interlayer_same = Some(row.weight);
                } else if interlayer_same != Some(row.weight) {
                    interlayer_same = None;
                }
                continue;
            }
            if row.from == row.to {
                found.self_links += 1;
                continue;
            }
            let breed = breed_of(row.layer_from).expect("checked above");
            let directed = self.world.layout().breed(breed).directed;
            let (a, b) = (Who(row.from as u32), Who(row.to as u32));
            let variable = self.world.link_var(breed, &weight);
            match self.world.create_link(a, b, breed, directed)? {
                Some(key) => {
                    found.links += 1;
                    if let Some(variable) = variable {
                        self.world
                            .set_link(key, variable, Value::Number(row.weight))?;
                    }
                }
                // The link is there already: the row's weight is added to it.
                None => {
                    found.repeated_rows += 1;
                    let Some(variable) = variable else { continue };
                    let key = [(a, b), (b, a)]
                        .into_iter()
                        .find_map(|(end1, end2)| self.world.link_named(end1, end2, breed));
                    let Some(key) = key else { continue };
                    match self.world.get_link(key, variable)? {
                        Value::Number(n) => {
                            self.world
                                .set_link(key, variable, Value::Number(n + row.weight))?
                        }
                        other => {
                            return Err(failed(format!(
                                "the weight of {} is {}, which is not a number",
                                crate::dump::dump(self.world, &Value::Link(key), true),
                                crate::dump::dump(self.world, &other, true)
                            )));
                        }
                    }
                }
            }
        }
        if found.interlayer_rows > 0 {
            found.interlayer_weight =
                interlayer_same.unwrap_or(interlayer_sum / found.interlayer_rows as f64);
        }
        self.io.multiplex.import = Some(found);
        Ok(())
    }

    /// A reporter of the extension. What needs the machine happens here: evaluating the inputs
    /// and finding the turtle that asks, and refreshing the extension's copy of the links. Then
    /// [`measure`] answers from a [`Reading`], which holds the world and the extension's state
    /// to READ: a reporter can't change the model, because the type it is given doesn't let it
    /// (no reporter may change the model, since a monitor or a plot pen asks again
    /// and again). The one thing it is lent to change is a copy of the model's generator, for
    /// `multiplex:robustness-curve`'s random orders; the copy is put back after.
    pub(crate) fn eval_multiplex(
        &mut self,
        op: MultiplexOp,
        args: &[Node],
        env: Env,
    ) -> Result<Value> {
        let prim = Prim::Multiplex(op);
        let mut values = Vec::with_capacity(args.len());
        for i in 0..args.len() {
            values.push(self.arg(args, i, env)?);
        }
        let me = if op.is_node_reporter() && !op.takes_node() {
            Some(self.turtle(prim, env)?)
        } else {
            None
        };
        if op.reads_links() {
            self.mux_refresh()?;
        }
        let mut rng = (op == MultiplexOp::RobustnessCurve).then(|| self.world.rng().clone());
        let reading = Reading {
            world: &*self.world,
            state: &self.io.multiplex,
        };
        let answer = measure(&reading, op, &values, me, rng.as_mut());
        // The copy goes back whole, the count of draws included, as if the reporter had drawn
        // from the model's generator itself.
        if let Some(rng) = rng {
            *self.world.rng() = rng;
        }
        answer
    }

    /// Gives the context's network the links the model has now: the extension's own copy, which
    /// no model can see.
    fn mux_refresh(&mut self) -> Result<()> {
        let weight = self.mux_weight();
        let Some(ctx) = self.io.multiplex.context.as_mut() else {
            return Ok(());
        };
        let (_, edges) = links_now(&*self.world, &ctx.who, &ctx.breeds, &weight)?;
        ctx.net.replace_links(edges).map_err(failed)
    }

    /// `multiplex:remove-nodes`, `multiplex:remove-layers` and `multiplex:remove-group`: the
    /// removal runs in the crate, and the links it took are then taken from the world. They are
    /// commands, as NetLogo's style has it (a command changes things, a reporter only answers),
    /// and the count of links they took is read afterwards with `multiplex:last-removed`
    /// (a reporter must not change the model, which a monitor or a plot pen could run again and
    /// again).
    fn mux_remove(&mut self, op: MultiplexOp, args: &[Node], env: Env) -> Result<usize> {
        let prim = Prim::Multiplex(op);
        let first = self.arg(args, 0, env)?;
        let second = match op {
            MultiplexOp::RemoveGroup => Some(self.string_arg(prim, args, 1, env)?),
            _ => None,
        };
        let names = match (op, &first) {
            (MultiplexOp::RemoveLayers, Value::List(list)) => self.mux_strings(prim, list)?,
            (MultiplexOp::RemoveLayers, other) => {
                return Err(self.type_error(prim, "a list", other));
            }
            _ => Vec::new(),
        };
        let nodes = match (op, &first) {
            (MultiplexOp::RemoveNodes, Value::AgentSet(set)) => {
                let ctx = self.io.multiplex.context.as_ref().ok_or_else(no_context)?;
                self.mux_nodes(ctx, set)?
            }
            (MultiplexOp::RemoveNodes, other) => {
                return Err(self.type_error(prim, "a turtleset", other));
            }
            _ => Vec::new(),
        };
        let (ctx, keys) = self.mux_sync()?;
        let before: Vec<Vec<Edge>> = ctx.net.layers().iter().map(|l| l.edges.clone()).collect();
        let removed = match op {
            MultiplexOp::RemoveNodes => ctx.net.remove_nodes(&nodes),
            MultiplexOp::RemoveLayers => {
                let mut layers = Vec::with_capacity(names.len());
                for name in &names {
                    layers.push(layer_named(&ctx.net, name)?);
                }
                ctx.net.remove_layers(&layers)
            }
            _ => {
                let attribute = match &first {
                    Value::String(attribute) => attribute,
                    other => return Err(self.type_error(prim, "a string", other)),
                };
                ctx.net
                    .remove_group(attribute, &second.expect("read above"))
                    .map_err(failed)?
            }
        };
        // A removal keeps a layer's links in order, and no two links of a layer have the same
        // ends in the same order, so the links left are found by walking the two lists together.
        let mut gone = Vec::new();
        for ((keys, before), layer) in keys.iter().zip(&before).zip(ctx.net.layers()) {
            let mut left = layer.edges.iter().peekable();
            for (key, edge) in keys.iter().zip(before) {
                if left.peek() == Some(&edge) {
                    left.next();
                } else {
                    gone.push(*key);
                }
            }
        }
        debug_assert_eq!(gone.len(), removed);
        for key in gone {
            self.world.kill_link(key);
        }
        Ok(removed)
    }
}

/// What a reporter may use: the world and the extension's state, to read. Nothing here can be
/// written through.
struct Reading<'a> {
    world: &'a World,
    state: &'a MultiplexState,
}

/// A type error, in the words the extension's inputs give.
fn type_err(world: &World, prim: Prim, expected: &str, got: &Value) -> Error {
    let _ = prim;
    Error::runtime(format!(
        "Extension exception: Expected this input to be {expected} but got {} instead.",
        crate::dump::describe(world, got)
    ))
}

fn input(values: &[Value], i: usize) -> Result<&Value> {
    values.get(i).ok_or_else(|| Error::runtime("missing input"))
}

fn string_in(r: &Reading, prim: Prim, values: &[Value], i: usize) -> Result<String> {
    match input(values, i)? {
        Value::String(s) => Ok(s.to_string()),
        other => Err(type_err(r.world, prim, "a string", other)),
    }
}

fn direction_in(r: &Reading, prim: Prim, values: &[Value], i: usize) -> Result<Direction> {
    Direction::parse(&string_in(r, prim, values, i)?).map_err(failed)
}

fn turtle_in(r: &Reading, prim: Prim, values: &[Value], i: usize) -> Result<Who> {
    match input(values, i)? {
        Value::Turtle(who) => Ok(*who),
        other => Err(type_err(r.world, prim, "a turtle", other)),
    }
}

fn strings_of(r: &Reading, prim: Prim, list: &List) -> Result<Vec<String>> {
    list.iter()
        .map(|v| match v {
            Value::String(s) => Ok(s.to_string()),
            other => Err(type_err(r.world, prim, "a string", other)),
        })
        .collect()
}

fn context<'a>(r: &Reading<'a>) -> Result<&'a Context> {
    r.state.context.as_ref().ok_or_else(no_context)
}

/// The nodes of a turtleset, as places in the context, in who order.
fn nodes_in(r: &Reading, ctx: &Context, set: &AgentSet) -> Result<Vec<usize>> {
    if set.kind() != AgentKind::Turtles {
        return Err(failed("expected a turtleset"));
    }
    let mut nodes = Vec::new();
    for who in r.world.turtle_members(set) {
        nodes.push(ctx.node(who)?);
    }
    nodes.sort_unstable();
    nodes.dedup();
    Ok(nodes)
}

/// The answer of a reporter. `me` is the turtle that asks, for the node reporters; `rng` is a
/// copy of the model's generator, for the one reporter that draws from it.
fn measure(
    r: &Reading,
    op: MultiplexOp,
    values: &[Value],
    me: Option<Who>,
    rng: Option<&mut Generator>,
) -> Result<Value> {
    use MultiplexOp::*;
    let prim = Prim::Multiplex(op);
    let count = |n: usize| Value::Number(n as f64);
    Ok(match op {
        Layers => strings(context(r)?.net.layer_names()),
        LayersWhere => {
            let attribute = string_in(r, prim, values, 0)?;
            let value = string_in(r, prim, values, 1)?;
            let ctx = context(r)?;
            let layers = ctx.net.layers_where(&attribute, &value).map_err(failed)?;
            strings(layers.iter().map(|&l| ctx.net.layers()[l].name.clone()))
        }
        Groups => {
            let attribute = string_in(r, prim, values, 0)?;
            strings(context(r)?.net.groups(&attribute).map_err(failed)?)
        }
        Info => {
            let mut pairs = Vec::new();
            if let Some(ctx) = &r.state.context {
                for (name, value) in ctx.net.info() {
                    // The counts are numbers; the settings are their words.
                    let value = match value.parse::<f64>() {
                        Ok(n) if matches!(name.as_str(), "nodes" | "layers") => Value::Number(n),
                        _ => Value::string(&value),
                    };
                    pairs.push(pair(&name, value));
                }
            }
            let weight = r
                .state
                .weight
                .clone()
                .unwrap_or_else(|| "WEIGHT".to_string());
            pairs.push(pair("weight", Value::string(&weight.to_ascii_lowercase())));
            pairs.push(pair("implementation", Value::string("native")));
            Value::list(pairs)
        }
        LastRemoved => Value::Number(r.state.last_removed as f64),
        ImportReport => {
            let Some(found) = r.state.import else {
                return Err(failed("multiplex:import-edgelist has not been run"));
            };
            Value::list(vec![
                pair("rows", count(found.rows)),
                pair("links", count(found.links)),
                pair("turtles", count(found.turtles)),
                pair("interlayer-rows", count(found.interlayer_rows)),
                pair("interlayer-weight", Value::Number(found.interlayer_weight)),
                pair("self-links", count(found.self_links)),
                pair("repeated-rows", count(found.repeated_rows)),
            ])
        }
        LayerCount
        | LayerCountOf
        | Degree
        | DegreeOf
        | AggregateDegree
        | AggregateDegreeOf
        | Strength
        | StrengthOf
        | Strengths
        | StrengthsOf
        | Participation
        | ParticipationOf
        | WeightedParticipation
        | WeightedParticipationOf
        | Removed
        | RemovedOf => {
            // The node: the turtle running the code, or the first input of an `-of` form.
            let (who, at) = if op.takes_node() {
                (turtle_in(r, prim, values, 0)?, 1)
            } else {
                (
                    me.ok_or_else(|| Error::runtime("a node reporter is asked by a turtle"))?,
                    0,
                )
            };
            let layer = match op {
                Strength | StrengthOf => Some(string_in(r, prim, values, at)?),
                _ => None,
            };
            let direction = match op {
                Removed | RemovedOf => Direction::Any,
                Strength | StrengthOf => direction_in(r, prim, values, at + 1)?,
                _ => direction_in(r, prim, values, at)?,
            };
            let ctx = context(r)?;
            let node = ctx.node(who)?;
            let net = &ctx.net;
            match op {
                LayerCount | LayerCountOf => count(net.layer_count(node, direction)),
                Degree | DegreeOf => Value::Number(net.degree(node, direction) as f64),
                AggregateDegree | AggregateDegreeOf => count(net.aggregate_degree(node, direction)),
                Strength | StrengthOf => {
                    let layer = layer_named(net, &layer.expect("read above"))?;
                    Value::Number(net.strength(node, layer, direction))
                }
                Strengths | StrengthsOf => numbers(net.strengths(node, direction)),
                Participation | ParticipationOf => {
                    Value::Number(net.participation(node, direction))
                }
                WeightedParticipation | WeightedParticipationOf => {
                    Value::Number(net.weighted_participation(node, direction))
                }
                _ => Value::Boolean(net.is_removed(node)),
            }
        }
        PairOverlap => {
            let ends = [
                turtle_in(r, prim, values, 0)?,
                turtle_in(r, prim, values, 1)?,
            ];
            let ctx = context(r)?;
            count(ctx.net.pair_overlap(ctx.node(ends[0])?, ctx.node(ends[1])?))
        }
        LayerOverlap => {
            let alpha = string_in(r, prim, values, 0)?;
            let beta = string_in(r, prim, values, 1)?;
            let ctx = context(r)?;
            let (alpha, beta) = (
                layer_named(&ctx.net, &alpha)?,
                layer_named(&ctx.net, &beta)?,
            );
            Value::Number(ctx.net.layer_overlap(alpha, beta))
        }
        EdgeOverlap => Value::Number(context(r)?.net.edge_overlap()),
        LayerCorrelation => {
            let alpha = string_in(r, prim, values, 0)?;
            let beta = string_in(r, prim, values, 1)?;
            let p = direction_in(r, prim, values, 2)?;
            let q = direction_in(r, prim, values, 3)?;
            let ctx = context(r)?;
            let (alpha, beta) = (
                layer_named(&ctx.net, &alpha)?,
                layer_named(&ctx.net, &beta)?,
            );
            Value::Number(
                ctx.net
                    .layer_correlation(alpha, beta, p, q)
                    .map_err(failed)?,
            )
        }
        CorrelationMatrix => {
            let p = direction_in(r, prim, values, 0)?;
            let q = direction_in(r, prim, values, 1)?;
            Value::list(
                context(r)?
                    .net
                    .correlation_matrix(p, q)
                    .into_iter()
                    .map(numbers)
                    .collect(),
            )
        }
        Interconnectedness => Value::Number(context(r)?.net.interconnectedness()),
        RelativeInterconnectedness => Value::Number(
            context(r)?
                .net
                .relative_interconnectedness()
                .map_err(failed)?,
        ),
        Components => {
            let ctx = context(r)?;
            Value::list(
                ctx.net
                    .components()
                    .iter()
                    .map(|nodes| ctx.turtles(nodes))
                    .collect(),
            )
        }
        LargestComponentShare => Value::Number(context(r)?.net.largest_component_share()),
        RankNodes => {
            let criterion = input(values, 0)?;
            let ctx = context(r)?;
            let order = match criterion {
                Value::String(word) => {
                    let criterion = Criterion::parse(word).map_err(failed)?;
                    ctx.net.rank_nodes(criterion).map_err(failed)?
                }
                // The model's own order: its nodes that are not removed, each once.
                Value::List(list) => {
                    let mut order = Vec::new();
                    for item in list.iter() {
                        let Value::Turtle(who) = item else {
                            return Err(failed("an order of nodes is a list of turtles"));
                        };
                        let node = ctx.node(*who)?;
                        if !ctx.net.is_removed(node) && !order.contains(&node) {
                            order.push(node);
                        }
                    }
                    order
                }
                other => {
                    return Err(failed(format!(
                        "a ranking is a criterion or a list of turtles, not {}",
                        crate::dump::dump(r.world, other, true)
                    )));
                }
            };
            ctx.turtles(&order)
        }
        RankGroups => {
            let attribute = string_in(r, prim, values, 0)?;
            let criterion = input(values, 1)?;
            let listed = match criterion {
                Value::List(list) => Some(strings_of(r, prim, list)?),
                _ => None,
            };
            let ctx = context(r)?;
            match (criterion, listed) {
                (Value::String(word), _) => {
                    let criterion = Criterion::parse(word).map_err(failed)?;
                    strings(ctx.net.rank_groups(&attribute, criterion).map_err(failed)?)
                }
                // The model's own order: its values that still have a layer, each once.
                (_, Some(listed)) => {
                    let groups = ctx.net.groups(&attribute).map_err(failed)?;
                    let mut order: Vec<String> = Vec::new();
                    for value in listed {
                        if !groups.contains(&value) {
                            return Err(failed(format!(
                                "no layer's \"{attribute}\" is \"{value}\""
                            )));
                        }
                        let layers = ctx.net.layers_where(&attribute, &value).map_err(failed)?;
                        let left = layers.iter().any(|&l| !ctx.net.is_layer_removed(l));
                        if left && !order.contains(&value) {
                            order.push(value);
                        }
                    }
                    strings(order)
                }
                _ => return Err(failed("a ranking is a criterion or a list of group values")),
            }
        }
        RobustnessCurve => curve(r, values, rng)?,
        _ => {
            return Err(Error::runtime(format!(
                "{} is a command, not a reporter",
                prim.name()
            )));
        }
    })
}

/// `multiplex:robustness-curve`: the experiment runs on the crate's private copy, with a copy
/// of the model's generator for the random orders.
fn curve(r: &Reading, values: &[Value], rng: Option<&mut Generator>) -> Result<Value> {
    let prim = Prim::Multiplex(MultiplexOp::RobustnessCurve);
    let unit = input(values, 0)?;
    let targeting = input(values, 1)?;
    let steps = match input(values, 2)? {
        Value::List(list) => list,
        other => return Err(type_err(r.world, prim, "a list", other)),
    };
    let runs = match input(values, 3)? {
        Value::Number(n) => *n,
        other => return Err(type_err(r.world, prim, "a number", other)),
    };
    if runs.fract() != 0.0 || !(0.0..=1.0e6).contains(&runs) {
        return Err(failed(format!(
            "the number of runs is a whole number up to 1000000, not {runs}"
        )));
    }
    let mut fractions = Vec::with_capacity(steps.len());
    for step in steps.iter() {
        match step {
            Value::Number(n) => fractions.push(*n),
            other => return Err(type_err(r.world, prim, "a number", other)),
        }
    }
    let ctx = context(r)?;
    let groups = match targeting {
        Value::List(list) if list.iter().all(|v| matches!(v, Value::String(_))) => {
            Some(strings_of(r, prim, list)?)
        }
        _ => None,
    };
    let among = match unit {
        Value::AgentSet(set) => Some(nodes_in(r, ctx, set)?),
        _ => None,
    };
    let unit = match (unit, among) {
        (_, Some(nodes)) => Unit::Among(nodes),
        (Value::String(word), _) if &**word == "nodes" => Unit::Nodes,
        (Value::String(attribute), _) => Unit::Groups(attribute.to_string()),
        _ => {
            return Err(failed(
                "a curve removes \"nodes\", a turtleset of nodes, or the groups of an attribute",
            ));
        }
    };
    let of_groups = matches!(unit, Unit::Groups(_));
    // An attribute may have a value "adaptive": a list that starts with it is then an order.
    let adaptive_is_a_group = match &unit {
        Unit::Groups(attribute) => ctx
            .net
            .groups(attribute)
            .is_ok_and(|values| values.iter().any(|value| value == "adaptive")),
        _ => false,
    };
    let targeting = match (targeting, groups) {
        (Value::String(word), _) if &**word == "random" => Targeting::Random,
        (Value::String(word), _) => Targeting::Ranked(Criterion::parse(word).map_err(failed)?),
        // `["adaptive" criterion]` ranks again after each removal.
        (_, Some(words)) if words.len() == 2 && words[0] == "adaptive" && !adaptive_is_a_group => {
            Targeting::Adaptive(Criterion::parse(&words[1]).map_err(failed)?)
        }
        (Value::List(list), _) if list.is_empty() && !of_groups => Targeting::Nodes(Vec::new()),
        (_, Some(_)) if !of_groups => {
            return Err(failed("an order of nodes is a list of turtles"));
        }
        (_, Some(words)) => Targeting::Groups(words),
        (Value::List(list), _) => {
            let mut order = Vec::with_capacity(list.len());
            for item in list.iter() {
                let Value::Turtle(who) = item else {
                    return Err(failed(
                        "an order is a list of turtles or a list of group values",
                    ));
                };
                order.push(ctx.node(*who)?);
            }
            Targeting::Nodes(order)
        }
        _ => {
            return Err(failed(
                "a targeting is \"random\", a criterion, [\"adaptive\" criterion] or an order",
            ));
        }
    };
    let rng = rng.ok_or_else(|| failed("the curve is given no generator"))?;
    let points = ctx
        .net
        .robustness_curve(&unit, &targeting, &fractions, runs as usize, &mut Rng(rng))
        .map_err(failed)?;
    Ok(Value::list(
        points
            .iter()
            .map(|p| numbers([p.fraction, p.mean, p.sd]))
            .collect(),
    ))
}

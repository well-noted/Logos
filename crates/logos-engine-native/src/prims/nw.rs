//! The `nw` extension's primitives, run by the `logos-nw` crate: the
//! context, paths and distances, clusters, cliques, centralities, the generators, and network
//! files read and written. What each does is the extension's documentation and the values and
//! files NetLogo 7.0.4 with `nw` 4.1.1 reports and writes
//! (`crates/logos-native-bridge/tests/nw.rs` and `tests/nw_files.rs`); where the extension's
//! source, or its graph library's, was read for a fact, the place says so.

use logos_nw::generate::{self, Builder};
use logos_nw::{Edge, Graph};

use crate::code::Node;
use crate::eval::{Env, Error, Exec, Flow, Machine, Result, commands};
use crate::rng::{Draws, Generator};
use crate::value::{Agent, AgentKind, AgentSet, BreedId, LinkKey, Value, Who};

use super::Prim;
use super::agents::fixed_set;

/// An `nw:` primitive the engine runs.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum NwOp {
    SetContext,
    GetContext,
    WithContext,
    TurtlesInRadius,
    TurtlesInReverseRadius,
    DistanceTo,
    WeightedDistanceTo,
    PathTo,
    TurtlesOnPathTo,
    WeightedPathTo,
    TurtlesOnWeightedPathTo,
    MeanPathLength,
    MeanWeightedPathLength,
    WeakComponentClusters,
    BicomponentClusters,
    MaximalCliques,
    BiggestMaximalCliques,
    BetweennessCentrality,
    EigenvectorCentrality,
    ClosenessCentrality,
    WeightedClosenessCentrality,
    PageRank,
    ClusteringCoefficient,
    Modularity,
    LouvainCommunities,
    GenerateRandom,
    GeneratePreferentialAttachment,
    GenerateWattsStrogatz,
    GenerateRing,
    GenerateStar,
    GenerateWheel,
    GenerateWheelInward,
    GenerateWheelOutward,
    GenerateLattice2d,
    GenerateSmallWorld,
    SaveMatrix,
    LoadMatrix,
    SaveGraphml,
    LoadGraphml,
    Save,
    SaveGml,
    SaveGexf,
    SaveGdf,
    SaveDl,
    SaveVna,
    Load,
    LoadGml,
    LoadGexf,
    LoadGdf,
    LoadDl,
    LoadVna,
}

const NAMES: &[(&str, NwOp)] = &[
    ("nw:set-context", NwOp::SetContext),
    ("nw:get-context", NwOp::GetContext),
    ("nw:with-context", NwOp::WithContext),
    ("nw:turtles-in-radius", NwOp::TurtlesInRadius),
    ("nw:turtles-in-reverse-radius", NwOp::TurtlesInReverseRadius),
    ("nw:distance-to", NwOp::DistanceTo),
    ("nw:weighted-distance-to", NwOp::WeightedDistanceTo),
    ("nw:path-to", NwOp::PathTo),
    ("nw:turtles-on-path-to", NwOp::TurtlesOnPathTo),
    ("nw:weighted-path-to", NwOp::WeightedPathTo),
    (
        "nw:turtles-on-weighted-path-to",
        NwOp::TurtlesOnWeightedPathTo,
    ),
    ("nw:mean-path-length", NwOp::MeanPathLength),
    ("nw:mean-weighted-path-length", NwOp::MeanWeightedPathLength),
    ("nw:weak-component-clusters", NwOp::WeakComponentClusters),
    ("nw:bicomponent-clusters", NwOp::BicomponentClusters),
    ("nw:maximal-cliques", NwOp::MaximalCliques),
    ("nw:biggest-maximal-cliques", NwOp::BiggestMaximalCliques),
    ("nw:betweenness-centrality", NwOp::BetweennessCentrality),
    ("nw:eigenvector-centrality", NwOp::EigenvectorCentrality),
    ("nw:closeness-centrality", NwOp::ClosenessCentrality),
    (
        "nw:weighted-closeness-centrality",
        NwOp::WeightedClosenessCentrality,
    ),
    ("nw:page-rank", NwOp::PageRank),
    ("nw:clustering-coefficient", NwOp::ClusteringCoefficient),
    ("nw:modularity", NwOp::Modularity),
    ("nw:louvain-communities", NwOp::LouvainCommunities),
    ("nw:generate-random", NwOp::GenerateRandom),
    (
        "nw:generate-preferential-attachment",
        NwOp::GeneratePreferentialAttachment,
    ),
    ("nw:generate-watts-strogatz", NwOp::GenerateWattsStrogatz),
    ("nw:generate-ring", NwOp::GenerateRing),
    ("nw:generate-star", NwOp::GenerateStar),
    ("nw:generate-wheel", NwOp::GenerateWheel),
    ("nw:generate-wheel-inward", NwOp::GenerateWheelInward),
    ("nw:generate-wheel-outward", NwOp::GenerateWheelOutward),
    ("nw:generate-lattice-2d", NwOp::GenerateLattice2d),
    ("nw:generate-small-world", NwOp::GenerateSmallWorld),
    ("nw:save-matrix", NwOp::SaveMatrix),
    ("nw:load-matrix", NwOp::LoadMatrix),
    ("nw:save-graphml", NwOp::SaveGraphml),
    ("nw:load-graphml", NwOp::LoadGraphml),
    ("nw:save", NwOp::Save),
    ("nw:save-gml", NwOp::SaveGml),
    ("nw:save-gexf", NwOp::SaveGexf),
    ("nw:save-gdf", NwOp::SaveGdf),
    ("nw:save-dl", NwOp::SaveDl),
    ("nw:save-vna", NwOp::SaveVna),
    ("nw:load", NwOp::Load),
    ("nw:load-gml", NwOp::LoadGml),
    ("nw:load-gexf", NwOp::LoadGexf),
    ("nw:load-gdf", NwOp::LoadGdf),
    ("nw:load-dl", NwOp::LoadDl),
    ("nw:load-vna", NwOp::LoadVna),
];

impl NwOp {
    /// The `nw:` primitive with this name (lower case), if the engine has it.
    pub fn from_name(name: &str) -> Option<NwOp> {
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
}

/// The model's generator as the `logos-nw` crate draws from it.
struct Rng<'g>(&'g mut Generator);

impl logos_nw::Draws for Rng<'_> {
    fn next_int(&mut self, bound: i32) -> i32 {
        self.0.next_int(bound)
    }
    fn next_double(&mut self) -> f64 {
        self.0.next_double()
    }
    fn next_boolean(&mut self) -> bool {
        // Java's `nextBoolean`: the top bit of one output.
        self.0.next_bits(1) == 1
    }
}

/// The graph of the current context: its turtles in who order, its links in link order (those
/// with both ends among the turtles), and the graph `logos-nw` works on.
struct Context {
    turtles: Vec<Who>,
    links: Vec<LinkKey>,
    graph: Graph,
}

impl Context {
    fn place(&self, who: Who) -> Option<usize> {
        self.turtles.binary_search(&who).ok()
    }

    fn turtle_set(&self, places: &[usize]) -> Value {
        Value::AgentSet(fixed_set(
            AgentKind::Turtles,
            places
                .iter()
                .map(|&p| Agent::Turtle(self.turtles[p]))
                .collect(),
        ))
    }
}

/// An error of the extension, which NetLogo shows with this prefix.
fn failed(message: impl Into<String>) -> Error {
    Error::runtime(format!("Extension exception: {}", message.into()))
}

impl Machine<'_> {
    /// The context's turtle set and link set: `turtles` and `links` until `nw:set-context`.
    fn nw_sets(&self) -> (AgentSet, AgentSet) {
        self.io
            .nw_context
            .clone()
            .unwrap_or((AgentSet::Turtles, AgentSet::Links))
    }

    fn nw_context(&mut self) -> Context {
        let (turtle_set, link_set) = self.nw_sets();
        let mut turtles: Vec<Who> = self
            .world
            .members(&turtle_set)
            .into_iter()
            .filter_map(|a| match a {
                Agent::Turtle(w) => Some(w),
                _ => None,
            })
            .collect();
        turtles.sort_unstable();
        turtles.dedup();
        let mut links = Vec::new();
        let mut edges = Vec::new();
        for a in self.world.members(&link_set) {
            let Agent::Link(k) = a else { continue };
            let (Ok(ia), Ok(ib)) = (
                turtles.binary_search(&k.end1),
                turtles.binary_search(&k.end2),
            ) else {
                continue;
            };
            edges.push(Edge {
                a: ia,
                b: ib,
                directed: self.world.link_directed(k),
            });
            links.push(k);
        }
        let graph = Graph::new(turtles.len(), edges);
        Context {
            turtles,
            links,
            graph,
        }
    }

    /// Each link's weight from a link variable, by name: "Weights must be numbers." otherwise
    /// (the extension's message).
    fn nw_weights(&mut self, ctx: &Context, variable: &str) -> Result<Vec<f64>> {
        let name = variable.to_ascii_uppercase();
        ctx.links
            .iter()
            .map(|&k| {
                let var = self
                    .world
                    .link_var(k.breed, &name)
                    .ok_or_else(|| failed(format!("{name} is not a link variable")))?;
                match self.world.get_link(k, var)? {
                    Value::Number(n) => Ok(n),
                    _ => Err(failed("Weights must be numbers.")),
                }
            })
            .collect()
    }

    fn nw_turtle_in(&self, prim: Prim, ctx: &Context, env: Env) -> Result<usize> {
        let me = self.turtle(prim, env)?;
        ctx.place(me).ok_or_else(|| {
            failed(format!(
                "{} is not a member of the current graph context.",
                crate::dump::dump(self.world, &Value::Turtle(me), true)
            ))
        })
    }

    fn nw_target(
        &mut self,
        prim: Prim,
        ctx: &Context,
        args: &[Node],
        env: Env,
    ) -> Result<Option<usize>> {
        match self.arg(args, 0, env)? {
            Value::Turtle(w) if self.world.turtle_alive(w) => Ok(ctx.place(w)),
            Value::Turtle(_) => Err(crate::eval::dead("turtle")),
            other => Err(self.type_error(prim, "a turtle", &other)),
        }
    }

    /// A list of turtlesets, shuffled as the extension shuffles them.
    fn nw_clusters(&mut self, ctx: &Context, mut clusters: Vec<Vec<usize>>) -> Value {
        logos_nw::shuffle(&mut clusters, &mut Rng(self.world.rng()));
        Value::list(clusters.iter().map(|c| ctx.turtle_set(c)).collect())
    }

    pub(crate) fn exec_nw(&mut self, op: NwOp, args: &[Node], env: Env) -> Exec {
        let prim = Prim::Nw(op);
        match op {
            NwOp::SetContext => {
                let turtles = self.agentset_arg(prim, args, 0, env)?;
                let links = self.agentset_arg(prim, args, 1, env)?;
                self.nw_set_context(turtles, links)?;
            }
            NwOp::WithContext => {
                let turtles = self.agentset_arg(prim, args, 0, env)?;
                let links = self.agentset_arg(prim, args, 1, env)?;
                let block = commands(args, 2)?;
                let outer = self.io.nw_context.clone();
                self.nw_set_context(turtles, links)?;
                let ran = self.exec_block(block, env);
                self.io.nw_context = outer;
                return ran;
            }
            NwOp::GenerateRandom
            | NwOp::GeneratePreferentialAttachment
            | NwOp::GenerateWattsStrogatz
            | NwOp::GenerateRing
            | NwOp::GenerateStar
            | NwOp::GenerateWheel
            | NwOp::GenerateWheelInward
            | NwOp::GenerateWheelOutward
            | NwOp::GenerateLattice2d
            | NwOp::GenerateSmallWorld => self.nw_generate(op, args, env)?,
            NwOp::SaveMatrix => self.nw_save_matrix(args, env)?,
            NwOp::LoadMatrix => self.nw_load_matrix(args, env)?,
            NwOp::SaveGraphml => self.nw_save_graphml(args, env)?,
            NwOp::LoadGraphml => self.nw_load_graphml(args, env)?,
            NwOp::Save
            | NwOp::SaveGml
            | NwOp::SaveGexf
            | NwOp::SaveGdf
            | NwOp::SaveDl
            | NwOp::SaveVna => self.nw_save_gephi(op, args, env)?,
            NwOp::Load
            | NwOp::LoadGml
            | NwOp::LoadGexf
            | NwOp::LoadGdf
            | NwOp::LoadDl
            | NwOp::LoadVna => self.nw_load_gephi(op, args, env)?,
            _ => {
                return Err(failed(format!(
                    "{} is a reporter, not a command",
                    op.name()
                )));
            }
        }
        Ok(Flow::Next)
    }

    fn nw_set_context(&mut self, turtles: AgentSet, links: AgentSet) -> Result<()> {
        if turtles.kind() != AgentKind::Turtles || links.kind() != AgentKind::Links {
            return Err(failed("nw:set-context expects a turtleset and a linkset"));
        }
        self.io.nw_context = Some((turtles, links));
        Ok(())
    }

    pub(crate) fn eval_nw(&mut self, op: NwOp, args: &[Node], env: Env) -> Result<Value> {
        let prim = Prim::Nw(op);
        if op == NwOp::GetContext {
            let (t, l) = self.nw_sets();
            return Ok(Value::list(vec![Value::AgentSet(t), Value::AgentSet(l)]));
        }
        let ctx = self.nw_context();
        Ok(match op {
            NwOp::TurtlesInRadius | NwOp::TurtlesInReverseRadius => {
                let me = self.nw_turtle_in(prim, &ctx, env)?;
                let radius = self.number_arg(prim, args, 0, env)?;
                let reverse = op == NwOp::TurtlesInReverseRadius;
                ctx.turtle_set(&ctx.graph.in_radius(me, radius, reverse))
            }
            NwOp::DistanceTo | NwOp::WeightedDistanceTo => {
                let me = self.nw_turtle_in(prim, &ctx, env)?;
                let Some(target) = self.nw_target(prim, &ctx, args, env)? else {
                    return Ok(Value::Boolean(false));
                };
                if op == NwOp::DistanceTo {
                    match ctx.graph.distances(me, false)[target] {
                        Some(d) => Value::Number(f64::from(d)),
                        None => Value::Boolean(false),
                    }
                } else {
                    let var = self.string_arg(prim, args, 1, env)?;
                    let w = self.nw_weights(&ctx, &var)?;
                    match ctx.graph.weighted_distances(me, &w, false)[target] {
                        Some(d) => Value::Number(d),
                        None => Value::Boolean(false),
                    }
                }
            }
            NwOp::PathTo
            | NwOp::TurtlesOnPathTo
            | NwOp::WeightedPathTo
            | NwOp::TurtlesOnWeightedPathTo => {
                let me = self.nw_turtle_in(prim, &ctx, env)?;
                let Some(target) = self.nw_target(prim, &ctx, args, env)? else {
                    return Ok(Value::Boolean(false));
                };
                let weighted = matches!(op, NwOp::WeightedPathTo | NwOp::TurtlesOnWeightedPathTo);
                let weights = if weighted {
                    let var = self.string_arg(prim, args, 1, env)?;
                    Some(self.nw_weights(&ctx, &var)?)
                } else {
                    None
                };
                let path =
                    ctx.graph
                        .path(me, target, weights.as_deref(), &mut Rng(self.world.rng()));
                let Some(path) = path else {
                    return Ok(Value::Boolean(false));
                };
                if matches!(op, NwOp::TurtlesOnPathTo | NwOp::TurtlesOnWeightedPathTo) {
                    Value::list(
                        path.iter()
                            .map(|&p| Value::Turtle(ctx.turtles[p]))
                            .collect(),
                    )
                } else {
                    // The links between each two turtles of the path, one drawn when there are
                    // several, as the extension draws (research into its source).
                    let mut out = Vec::new();
                    for pair in path.windows(2) {
                        let choices: Vec<usize> = ctx
                            .graph
                            .links_from(pair[0], false)
                            .iter()
                            .copied()
                            .filter(|&e| ctx.graph.other(e, pair[0]) == pair[1])
                            .collect();
                        let i = self.world.rng().next_int(choices.len() as i32) as usize;
                        out.push(Value::Link(ctx.links[choices[i]]));
                    }
                    Value::list(out)
                }
            }
            NwOp::MeanPathLength | NwOp::MeanWeightedPathLength => {
                let weights = if op == NwOp::MeanWeightedPathLength {
                    let var = self.string_arg(prim, args, 0, env)?;
                    Some(self.nw_weights(&ctx, &var)?)
                } else {
                    None
                };
                match ctx.graph.mean_path_length(weights.as_deref()) {
                    Some(m) => Value::Number(m),
                    None => Value::Boolean(false),
                }
            }
            NwOp::WeakComponentClusters => {
                let c = ctx.graph.weak_components();
                self.nw_clusters(&ctx, c)
            }
            NwOp::BicomponentClusters => {
                let c = ctx.graph.bicomponents();
                self.nw_clusters(&ctx, c)
            }
            NwOp::MaximalCliques | NwOp::BiggestMaximalCliques => {
                if ctx.graph.is_directed() {
                    return Err(failed("Current graph must be undirected"));
                }
                let mut c = ctx.graph.maximal_cliques();
                if op == NwOp::BiggestMaximalCliques {
                    let most = c.iter().map(Vec::len).max().unwrap_or(0);
                    c.retain(|k| k.len() == most);
                }
                self.nw_clusters(&ctx, c)
            }
            NwOp::BetweennessCentrality => match env.agent {
                Agent::Link(k) => {
                    let i = ctx.links.iter().position(|&l| l == k).ok_or_else(|| {
                        failed("the link is not a member of the current graph context.")
                    })?;
                    Value::Number(ctx.graph.betweenness(None).1[i])
                }
                _ => {
                    let me = self.nw_turtle_in(prim, &ctx, env)?;
                    Value::Number(ctx.graph.betweenness(None).0[me])
                }
            },
            NwOp::EigenvectorCentrality => {
                let me = self.nw_turtle_in(prim, &ctx, env)?;
                Value::Number(ctx.graph.eigenvector_centrality()[me])
            }
            NwOp::ClosenessCentrality | NwOp::WeightedClosenessCentrality => {
                let me = self.nw_turtle_in(prim, &ctx, env)?;
                let weights = if op == NwOp::WeightedClosenessCentrality {
                    let var = self.string_arg(prim, args, 0, env)?;
                    Some(self.nw_weights(&ctx, &var)?)
                } else {
                    None
                };
                Value::Number(ctx.graph.closeness(me, weights.as_deref()))
            }
            NwOp::PageRank => {
                let me = self.nw_turtle_in(prim, &ctx, env)?;
                Value::Number(ctx.graph.page_rank()[me])
            }
            NwOp::ClusteringCoefficient => {
                let me = self.nw_turtle_in(prim, &ctx, env)?;
                Value::Number(ctx.graph.clustering_coefficient(me))
            }
            NwOp::Modularity => {
                let items = self.list_arg(prim, args, 0, env)?;
                let mut communities = Vec::new();
                for item in items.iter() {
                    let Value::AgentSet(set) = item else {
                        return Err(failed(format!(
                            "Expected the items of this list to be turtlesets, but got {}.",
                            crate::dump::dump(self.world, item, true)
                        )));
                    };
                    let members: Vec<usize> = self
                        .world
                        .members(set)
                        .into_iter()
                        .filter_map(|a| match a {
                            Agent::Turtle(w) => ctx.place(w),
                            _ => None,
                        })
                        .collect();
                    communities.push(members);
                }
                Value::Number(ctx.graph.modularity(&communities))
            }
            NwOp::LouvainCommunities => {
                let found = logos_nw::louvain::louvain(&ctx.graph, &mut Rng(self.world.rng()));
                Value::list(found.iter().map(|c| ctx.turtle_set(c)).collect())
            }
            _ => {
                return Err(failed(format!(
                    "{} is a command, not a reporter",
                    op.name()
                )));
            }
        })
    }

    /// Numbers for `count` new vertices of the extension's library: the first of them.
    fn nw_vertex_numbers(&mut self, count: usize) -> u64 {
        let first = self.io.nw_vertices + 1;
        self.io.nw_vertices += count as u64;
        first
    }

    /// Runs a generator, then the optional commands for every new turtle in a shuffled order,
    /// as `ask` does: the extension asks them even without commands, so the shuffle's draws
    /// are made either way (research into its source).
    fn nw_generate(&mut self, op: NwOp, args: &[Node], env: Env) -> Result<()> {
        let prim = Prim::Nw(op);
        let breed = self.nw_turtle_breed(prim, args, 0, env)?;
        let link_breed = self.nw_link_breed(prim, args, 1, env)?;
        let directed = if link_breed == BreedId::LINKS {
            matches!(op, NwOp::GenerateWheelInward | NwOp::GenerateWheelOutward)
        } else {
            self.world.layout().breed(link_breed).directed
        };
        let count = |m: &mut Self, i: usize, least: f64, what: &str| -> Result<usize> {
            let n = m.number_arg(prim, args, i, env)?.trunc();
            if n < least {
                return Err(failed(format!(
                    "The number of {what} in the generated network must be at least {least}."
                )));
            }
            Ok(n as usize)
        };
        let mut b = Maker {
            m: self,
            breed,
            link_breed,
            directed,
            made: Vec::new(),
            error: None,
        };
        let mut order = None;
        let block_at = match op {
            NwOp::GenerateRandom => {
                let n = count(b.m, 2, 1.0, "nodes")?;
                let p = b.m.number_arg(prim, args, 3, env)?;
                if !(0.0..=1.0).contains(&p) {
                    return Err(failed("The connexion probability must be between 0 and 1."));
                }
                generate::random(&mut b, n, p, directed);
                4
            }
            NwOp::GeneratePreferentialAttachment => {
                let n = count(b.m, 2, 1.0, "nodes")?;
                let m = count(b.m, 3, 1.0, "nodes")?;
                if n <= m {
                    return Err(failed(
                        "The number of turtles must be larger than the minimum degree.",
                    ));
                }
                generate::preferential_attachment(&mut b, n, m);
                4
            }
            NwOp::GenerateWattsStrogatz => {
                let n = count(b.m, 2, 1.0, "nodes")?;
                let k = b.m.number_arg(prim, args, 3, env)?.trunc();
                if k < 0.0 || k > (n as f64 / 2.0 - 1.0).ceil() {
                    return Err(failed(
                        "Neighborhood size must be less than half the number of turtles.",
                    ));
                }
                let p = b.m.number_arg(prim, args, 4, env)?;
                if !(0.0..=1.0).contains(&p) {
                    return Err(failed("The rewire probability must be between 0 and 1."));
                }
                generate::watts_strogatz(&mut b, n, k as usize, p);
                5
            }
            NwOp::GenerateRing => {
                let n = count(b.m, 2, 3.0, "nodes")?;
                generate::ring(&mut b, n);
                3
            }
            NwOp::GenerateStar => {
                let n = count(b.m, 2, 1.0, "nodes")?;
                generate::star(&mut b, n);
                3
            }
            NwOp::GenerateWheel | NwOp::GenerateWheelInward | NwOp::GenerateWheelOutward => {
                let n = count(b.m, 2, 4.0, "nodes")?;
                // The plain wheel's spokes run from the rim to the hub, as the inward one's.
                generate::wheel(&mut b, n, op != NwOp::GenerateWheelOutward);
                3
            }
            NwOp::GenerateLattice2d => {
                let rows = count(b.m, 2, 2.0, "rows")?;
                let columns = count(b.m, 3, 2.0, "columns")?;
                let wrap = b.m.bool_arg(prim, args, 4, env)?;
                let first = b.m.nw_vertex_numbers(rows * columns);
                order = Some(generate::lattice_2d(&mut b, rows, columns, wrap, first));
                5
            }
            NwOp::GenerateSmallWorld => {
                let rows = count(b.m, 2, 2.0, "rows")?;
                let columns = count(b.m, 3, 2.0, "columns")?;
                let exponent = b.m.number_arg(prim, args, 4, env)?;
                let wrap = b.m.bool_arg(prim, args, 5, env)?;
                let first = b.m.nw_vertex_numbers(rows * columns);
                order = Some(generate::small_world(
                    &mut b, rows, columns, exponent, wrap, first,
                ));
                6
            }
            _ => unreachable!("{op:?} is not a generator"),
        };
        if let Some(e) = b.error {
            return Err(e);
        }
        // The turtles in the order the extension holds them, before `ask` shuffles them.
        let made: Vec<Agent> = match order {
            Some(order) => order.iter().map(|&i| Agent::Turtle(b.made[i])).collect(),
            None => b.made.iter().map(|&w| Agent::Turtle(w)).collect(),
        };
        let block: &[crate::code::Stmt] = match args.get(block_at) {
            Some(Node::Commands(block)) => block,
            _ => &[],
        };
        self.ask_members(made, block, env)
    }
}

/// The world as the generators make turtles and links in it.
struct Maker<'a, 'm> {
    m: &'a mut Machine<'m>,
    breed: BreedId,
    link_breed: BreedId,
    directed: bool,
    made: Vec<Who>,
    error: Option<Error>,
}

impl Builder for Maker<'_, '_> {
    fn turtle(&mut self) -> usize {
        let (color, heading) = crate::random::new_turtle_color_and_heading(self.m.world.rng());
        self.turtle_with(color, heading)
    }

    fn turtle_with(&mut self, color: f64, heading: f64) -> usize {
        let who = self
            .m
            .world
            .create_turtle(self.breed, Value::Number(color), heading, (0.0, 0.0));
        self.made.push(who);
        self.made.len() - 1
    }

    fn link(&mut self, a: usize, b: usize) {
        let (from, to) = (self.made[a], self.made[b]);
        if let Err(e) = self
            .m
            .world
            .create_generated_link(from, to, self.link_breed, self.directed)
        {
            self.error.get_or_insert(e.into());
        }
    }
}

impl logos_nw::Draws for Maker<'_, '_> {
    fn next_int(&mut self, bound: i32) -> i32 {
        self.m.world.rng().next_int(bound)
    }
    fn next_double(&mut self) -> f64 {
        self.m.world.rng().next_double()
    }
    fn next_boolean(&mut self) -> bool {
        self.m.world.rng().next_bits(1) == 1
    }
}

impl Machine<'_> {
    /// A new turtle of a breed for a loaded network, its color and heading drawn as the
    /// extension draws them.
    fn nw_new_turtle(&mut self, breed: BreedId) -> Who {
        let (color, heading) = crate::random::new_turtle_color_and_heading(self.world.rng());
        self.world
            .create_turtle(breed, Value::Number(color), heading, (0.0, 0.0))
    }

    /// Whether new links of a breed are directed: the breed's, or for `links` what the world's
    /// links are, else `default` (the extension sets an unbreeded world's links so).
    fn nw_directed(&self, breed: BreedId, default: bool) -> bool {
        if breed == BreedId::LINKS {
            self.world.links_directed().unwrap_or(default)
        } else {
            self.world.layout().breed(breed).directed
        }
    }

    /// The turtle breed a generating or loading primitive gives the turtles it makes, with the
    /// extension's message for another agentset.
    fn nw_turtle_breed(
        &mut self,
        prim: Prim,
        args: &[Node],
        i: usize,
        env: Env,
    ) -> Result<BreedId> {
        match self.agentset_arg(prim, args, i, env)? {
            AgentSet::Turtles => Ok(BreedId::TURTLES),
            AgentSet::TurtleBreed(b) => Ok(b),
            _ => Err(failed("Expected input to be a turtle breed")),
        }
    }

    /// The link breed such a primitive gives the links it makes (NetLogo's message for
    /// another agentset).
    fn nw_link_breed(&mut self, prim: Prim, args: &[Node], i: usize, env: Env) -> Result<BreedId> {
        match self.agentset_arg(prim, args, i, env)? {
            AgentSet::Links => Ok(BreedId::LINKS),
            AgentSet::LinkBreed(b) => Ok(b),
            _ => Err(failed("Expected the last input to be a link breed.")),
        }
    }

    /// `nw:save-matrix` (`logos_nw::files`).
    fn nw_save_matrix(&mut self, args: &[Node], env: Env) -> Result<()> {
        let prim = Prim::Nw(NwOp::SaveMatrix);
        let name = self.string_arg(prim, args, 0, env)?;
        let ctx = self.nw_context();
        let n = ctx.graph.len();
        let arcs: Vec<(usize, usize)> = (0..n)
            .flat_map(|v| ctx.graph.neighbors(v, false).map(move |w| (v, w)))
            .collect();
        let text = logos_nw::files::matrix_text(n, arcs.into_iter());
        let path = self.path(&name);
        std::fs::write(&path, text).map_err(|e| failed(java_file_error(&path, &e)))
    }

    /// `nw:load-matrix`: a new turtle for each row, and a link for each number that isn't 0,
    /// from the row's turtle to the column's (an undirected breed's once for the two). The rows
    /// are matched with the turtles in the order made; the order in which the turtles run the
    /// commands follows the library's vertices, as for a lattice.
    fn nw_load_matrix(&mut self, args: &[Node], env: Env) -> Result<()> {
        let prim = Prim::Nw(NwOp::LoadMatrix);
        let name = self.string_arg(prim, args, 0, env)?;
        let breed = self.nw_turtle_breed(prim, args, 1, env)?;
        let link_breed = self.nw_link_breed(prim, args, 2, env)?;
        let path = self.path(&name);
        let text = logos_platform_fs::read_to_string(&path)
            .map_err(|e| failed(java_file_error(&path, &e)))?;
        let rows = logos_nw::files::parse_matrix(&text).map_err(failed)?;
        let n = rows.len();
        let first = self.nw_vertex_numbers(n);
        let hashes: Vec<i32> = (0..n as u64)
            .map(|i| logos_nw::jvm::vertex_hash(first + i))
            .collect();
        // The library's graph keeps its vertices in a hash map: row k is its k-th vertex.
        let in_map = logos_nw::jvm::java_hash_map_order(&hashes);
        let made: Vec<Who> = (0..n).map(|_| self.nw_new_turtle(breed)).collect();
        let directed = self.nw_directed(link_breed, false);
        let mut pairs: Vec<(usize, usize)> = Vec::new();
        for (i, row) in rows.iter().enumerate() {
            for (j, &value) in row.iter().enumerate() {
                let taken = pairs.contains(&(i, j)) || (!directed && pairs.contains(&(j, i)));
                if value != 0.0 && !taken {
                    pairs.push((i, j));
                }
            }
        }
        for (i, j) in pairs {
            self.world
                .create_generated_link(made[i], made[j], link_breed, directed)?;
        }
        let order: Vec<usize> = if n <= 4 {
            (0..n).collect()
        } else {
            let keys: Vec<i32> = in_map.iter().map(|&v| hashes[v]).collect();
            logos_nw::jvm::scala_hash_map_order(&keys)
        };
        let members = order.iter().map(|&k| Agent::Turtle(made[k])).collect();
        self.ask_members(members, nw_block(args, 3), env)
    }

    /// `nw:save-graphml` (`logos_nw::files`): each turtle's and link's variables as data,
    /// as the extension's library writes them.
    fn nw_save_graphml(&mut self, args: &[Node], env: Env) -> Result<()> {
        let prim = Prim::Nw(NwOp::SaveGraphml);
        let name = self.string_arg(prim, args, 0, env)?;
        let ctx = self.nw_context();
        let world = &*self.world;
        let text_of = |v: &Value| crate::dump::dump(world, v, false);
        let kind_of = |v: &Value| match v {
            Value::Number(_) => "double",
            Value::Boolean(_) => "boolean",
            _ => "string",
        };
        let id_of = |w: Who| {
            let text = text_of(&Value::Turtle(w));
            text.trim_start_matches('(')
                .trim_end_matches(')')
                .to_string()
        };
        // Each turtle variable, the built-in ones and `turtles-own`, then each breed's own (a
        // name owned by more than one breed once), its type from the first turtle's value.
        let mut node_keys: Vec<logos_nw::files::GraphMlKey> = Vec::new();
        let turtle_value = |w: Who, name: &str| -> Option<Value> {
            let breed = world.turtle_breed(w)?;
            let var = world.turtle_var(breed, name)?;
            world.get_turtle(w, var).ok()
        };
        for name in world.turtle_var_names(BreedId::TURTLES) {
            let values = ctx
                .turtles
                .iter()
                .map(|&w| turtle_value(w, name).map(|v| text_of(&v)))
                .collect();
            let kind = ctx
                .turtles
                .first()
                .and_then(|&w| turtle_value(w, name))
                .map(|v| kind_of(&v));
            node_keys.push(logos_nw::files::GraphMlKey {
                name: name.to_string(),
                kind,
                values,
            });
        }
        // The model's breeds of a kind, in declaration order.
        let breeds_of = |links: bool| -> Vec<BreedId> {
            (2..world.layout().breeds.len())
                .filter(|&i| world.layout().breeds[i].is_link == links)
                .map(|i| BreedId(i as u16))
                .collect()
        };
        for breed in breeds_of(false) {
            for name in &world.layout().breed(breed).owns {
                let owns = |w: Who| world.turtle_breed(w) == Some(breed);
                let values = ctx
                    .turtles
                    .iter()
                    .map(|&w| {
                        owns(w)
                            .then(|| turtle_value(w, name))
                            .flatten()
                            .map(|v| text_of(&v))
                    })
                    .collect();
                let kind = ctx
                    .turtles
                    .first()
                    .filter(|&&w| owns(w))
                    .and_then(|&w| turtle_value(w, name))
                    .map(|v| kind_of(&v));
                node_keys.retain(|k| k.name != *name);
                node_keys.push(logos_nw::files::GraphMlKey {
                    name: name.clone(),
                    kind,
                    values,
                });
            }
        }
        let link_value = |k: LinkKey, name: &str| -> Option<Value> {
            let var = world.link_var(k.breed, name)?;
            world.get_link(k, var).ok()
        };
        let mut edge_keys: Vec<logos_nw::files::GraphMlKey> = Vec::new();
        for name in world.link_var_names(BreedId::LINKS) {
            let values = ctx
                .links
                .iter()
                .map(|&k| link_value(k, name).map(|v| text_of(&v)))
                .collect();
            let kind = ctx
                .links
                .first()
                .and_then(|&k| link_value(k, name))
                .map(|v| kind_of(&v));
            edge_keys.push(logos_nw::files::GraphMlKey {
                name: name.to_string(),
                kind,
                values,
            });
        }
        for breed in breeds_of(true) {
            for name in &world.layout().breed(breed).owns {
                let values = ctx
                    .links
                    .iter()
                    .map(|&k| {
                        (k.breed == breed)
                            .then(|| link_value(k, name))
                            .flatten()
                            .map(|v| text_of(&v))
                    })
                    .collect();
                let kind = ctx
                    .links
                    .first()
                    .filter(|k| k.breed == breed)
                    .and_then(|&k| link_value(k, name))
                    .map(|v| kind_of(&v));
                edge_keys.retain(|k| k.name != *name);
                edge_keys.push(logos_nw::files::GraphMlKey {
                    name: name.clone(),
                    kind,
                    values,
                });
            }
        }
        let nodes: Vec<String> = ctx.turtles.iter().map(|&w| id_of(w)).collect();
        let edges: Vec<(usize, usize)> = ctx
            .links
            .iter()
            .map(|k| {
                (
                    ctx.place(k.end1).expect("an end"),
                    ctx.place(k.end2).expect("an end"),
                )
            })
            .collect();
        let text = logos_nw::files::graphml_text(
            &nodes,
            &edges,
            ctx.graph.is_directed(),
            &node_keys,
            &edge_keys,
        );
        let path = self.path(&name);
        std::fs::write(&path, text).map_err(|e| failed(java_file_error(&path, &e)))
    }

    /// `nw:load-graphml` (`logos_nw::files`, the extension's rules from research into its
    /// source): a turtle for each node, in the order of their ids as text, of the breed
    /// its `breed` names if there is one, else a turtle; a link for each edge, likewise. Each
    /// datum goes into the variable of its key's name, as its key's type says (a value that
    /// doesn't fit, or a variable the agent lacks, is passed over).
    fn nw_load_graphml(&mut self, args: &[Node], env: Env) -> Result<()> {
        let prim = Prim::Nw(NwOp::LoadGraphml);
        let name = self.string_arg(prim, args, 0, env)?;
        let path = self.path(&name);
        let text = logos_platform_fs::read_to_string(&path)
            .map_err(|e| failed(java_file_error(&path, &e)))?;
        let doc = logos_nw::files::parse_graphml(&text);
        let keys_for = |domain: &str| -> Vec<logos_nw::files::Key> {
            doc.keys
                .iter()
                .filter(|k| k.domain == domain)
                .cloned()
                .collect()
        };
        let (node_keys, edge_keys) = (keys_for("node"), keys_for("edge"));
        let mut nodes: Vec<&logos_nw::files::Element> = doc.nodes.iter().collect();
        nodes.sort_by(|a, b| a.id.encode_utf16().cmp(b.id.encode_utf16()));
        let mut made: Vec<(String, Who)> = Vec::new();
        for node in &nodes {
            let attributes = graphml_attributes(node, &node_keys);
            let breed = attributes
                .iter()
                .find(|(n, _)| n == "BREED")
                .and_then(|(_, v)| {
                    self.world
                        .layout()
                        .breed_id(&crate::dump::dump(self.world, v, false))
                })
                .filter(|&b| !self.world.layout().breed(b).is_link)
                .unwrap_or(BreedId::TURTLES);
            let who = self.nw_new_turtle(breed);
            for (name, value) in attributes {
                if name == "WHO" || name == "BREED" {
                    continue;
                }
                if let Some(var) = self.world.turtle_var(breed, &name) {
                    let _ = self.set_var(
                        crate::code::AgentVar::Turtle(var),
                        Agent::Turtle(who),
                        value,
                    );
                }
            }
            made.push((node.id.clone(), who));
        }
        for edge in &doc.edges {
            let attributes = graphml_attributes(edge, &edge_keys);
            let breed = attributes
                .iter()
                .find(|(n, _)| n == "BREED")
                .and_then(|(_, v)| {
                    self.world
                        .layout()
                        .breed_id(&crate::dump::dump(self.world, v, false))
                })
                .filter(|&b| self.world.layout().breed(b).is_link)
                .unwrap_or(BreedId::LINKS);
            let end = |id: &str| made.iter().find(|(i, _)| i == id).map(|(_, w)| *w);
            let (Some(a), Some(b)) = (end(&edge.source), end(&edge.target)) else {
                continue;
            };
            let directed = self.nw_directed(breed, doc.directed);
            let Some(key) = self.world.create_loaded_link(a, b, breed, directed)? else {
                continue;
            };
            for (name, value) in attributes {
                if name == "BREED" {
                    continue;
                }
                if let Some(var) = self.world.link_var(breed, &name) {
                    let _ = self.set_var(crate::code::AgentVar::Link(var), Agent::Link(key), value);
                }
            }
        }
        let members = made.iter().map(|&(_, w)| Agent::Turtle(w)).collect();
        self.ask_members(members, nw_block(args, 1), env)
    }
}

/// The commands a primitive's optional block holds, or none.
fn nw_block(args: &[Node], i: usize) -> &[crate::code::Stmt] {
    match args.get(i) {
        Some(Node::Commands(block)) => block,
        _ => &[],
    }
}

/// A GraphML element's attributes as the extension reads them: its id as `ID`, then each key's
/// datum or default, named by the key's name (or id) in upper case, `BREED` first.
fn graphml_attributes(
    el: &logos_nw::files::Element,
    keys: &[logos_nw::files::Key],
) -> Vec<(String, Value)> {
    let mut out = vec![("ID".to_string(), Value::string(&el.id))];
    for k in keys {
        let datum = el
            .data
            .iter()
            .find(|(id, _)| *id == k.id)
            .map(|(_, v)| v.clone())
            .or_else(|| k.default.clone());
        if let Some(text) = datum {
            let name = k
                .name
                .clone()
                .unwrap_or_else(|| k.id.clone())
                .to_uppercase();
            let kind = k.kind.clone().unwrap_or_default().to_uppercase();
            out.push((name, graphml_value(&kind, &text)));
        }
    }
    out.sort_by_key(|(n, _)| n != "BREED");
    out
}

/// A datum's value by its key's type, as the extension reads it: true or false for a
/// boolean, a number for int, long, float and double, text for string; for any other type a
/// number if it reads as one, else true or false, else text; text when it doesn't fit.
fn graphml_value(kind: &str, text: &str) -> Value {
    let number = || java_parse_double(text).map(Value::Number);
    let boolean = || {
        if text.eq_ignore_ascii_case("true") {
            Some(Value::Boolean(true))
        } else if text.eq_ignore_ascii_case("false") {
            Some(Value::Boolean(false))
        } else {
            None
        }
    };
    let found = match kind {
        "BOOLEAN" => boolean(),
        "INT" | "LONG" | "FLOAT" | "DOUBLE" => number(),
        "STRING" => None,
        _ => number().or_else(boolean),
    };
    found.unwrap_or_else(|| Value::string(text))
}

/// Java's `Double.parseDouble` for the numbers files hold: blanks around, a type letter after.
fn java_parse_double(text: &str) -> Option<f64> {
    let t = text.trim_matches(|c: char| c <= ' ');
    let t = t.strip_suffix(['d', 'D', 'f', 'F']).unwrap_or(t);
    match t {
        "NaN" | "+NaN" | "-NaN" => Some(f64::NAN),
        "Infinity" | "+Infinity" => Some(f64::INFINITY),
        "-Infinity" => Some(f64::NEG_INFINITY),
        _ if !t.is_empty() && t.chars().all(|c| c.is_ascii_digit() || "+-.eE".contains(c)) => {
            t.parse().ok()
        }
        _ => None,
    }
}

/// A file error as the extension reports Java's.
fn java_file_error(path: &std::path::Path, e: &std::io::Error) -> String {
    let shown = java_file(path);
    match e.kind() {
        std::io::ErrorKind::NotFound => format!(
            "java.io.FileNotFoundException: {shown} (The system cannot find the file specified)"
        ),
        _ => format!("java.io.IOException: {e}"),
    }
}

/// A path as Java's `File` shows it: on Windows with backslashes.
fn java_file(path: &std::path::Path) -> String {
    let shown = path.display().to_string();
    if cfg!(windows) {
        shown.replace('/', "\\")
    } else {
        shown
    }
}

/// Where a column's values come from.
enum Source {
    /// A variable every turtle (or link) has.
    Own(String),
    /// A breed's variable, for its turtles (or links).
    Breed(BreedId, String),
}

impl Machine<'_> {
    /// `nw:save-gml` and the other formats of the graph library, and `nw:save`, which picks
    /// the format by the file's name (`logos_nw::gephi`).
    fn nw_save_gephi(&mut self, op: NwOp, args: &[Node], env: Env) -> Result<()> {
        use logos_nw::gephi::Format;
        let name = self.string_arg(Prim::Nw(op), args, 0, env)?;
        let path = self.path(&name);
        let format = match op {
            NwOp::SaveGml => Format::Gml,
            NwOp::SaveGexf => Format::Gexf,
            NwOp::SaveGdf => Format::Gdf,
            NwOp::SaveDl => Format::Dl,
            NwOp::SaveVna => Format::Vna,
            _ => {
                let file = path.file_name().map(|f| f.to_string_lossy().into_owned());
                match logos_nw::gephi::writer_for(file.as_deref().unwrap_or("")) {
                    Ok(format) => format,
                    Err("") => {
                        return Err(failed(format!(
                            "Unable to find exporter for {}",
                            java_file(&path)
                        )));
                    }
                    Err(refused) => return Err(failed(refused)),
                }
            }
        };
        let net = self.nw_gephi_network()?;
        let date = crate::platform::local_now().format("%Y-%m-%d").to_string();
        let text = logos_nw::gephi::write(format, &net, &date);
        std::fs::write(&path, text).map_err(|e| failed(java_file_error(&path, &e)))
    }

    /// The context as the extension hands it to the graph library (research into its source): a column for each turtle variable (`label` is the node's label), then for each
    /// breed's own variables, typed by the values of all the world's turtles (or the breed's);
    /// the same for links (`weight` is the edge's weight). A breed's variable named like an
    /// earlier column goes into that column.
    fn nw_gephi_network(&mut self) -> Result<logos_nw::gephi::Network> {
        use logos_nw::gephi::{Column, Edge, Network, Node as GephiNode};
        let ctx = self.nw_context();
        let world = &*self.world;
        let turtle_value = |w: Who, name: &str| -> Option<Value> {
            let var = world.turtle_var(world.turtle_breed(w)?, name)?;
            world.get_turtle(w, var).ok()
        };
        let link_value = |k: LinkKey, name: &str| -> Option<Value> {
            let var = world.link_var(k.breed, name)?;
            world.get_link(k, var).ok()
        };
        let all_turtles = |set: &AgentSet| -> Vec<Who> {
            world
                .members(set)
                .into_iter()
                .filter_map(|a| match a {
                    Agent::Turtle(w) => Some(w),
                    _ => None,
                })
                .collect()
        };
        let all_links = |set: &AgentSet| -> Vec<LinkKey> {
            world
                .members(set)
                .into_iter()
                .filter_map(|a| match a {
                    Agent::Link(k) => Some(k),
                    _ => None,
                })
                .collect()
        };
        let breeds_of = |links: bool| -> Vec<BreedId> {
            (2..world.layout().breeds.len())
                .filter(|&i| world.layout().breeds[i].is_link == links)
                .map(|i| BreedId(i as u16))
                .collect()
        };
        // The library's own columns, which a variable of the same name fills.
        let taken = |name: &str, own: &[&str], columns: &[(Column, Vec<Source>)]| {
            own.iter().any(|o| o.eq_ignore_ascii_case(name))
                || columns
                    .iter()
                    .any(|(c, _)| c.title.eq_ignore_ascii_case(name))
        };
        let mut node_columns: Vec<(Column, Vec<Source>)> = Vec::new();
        let turtles = all_turtles(&AgentSet::Turtles);
        for name in world.turtle_var_names(BreedId::TURTLES) {
            if taken(name, &["id", "label"], &node_columns) {
                continue;
            }
            let kind = gephi_kind(turtles.iter().filter_map(|&w| turtle_value(w, name)));
            node_columns.push((
                Column {
                    title: name.to_string(),
                    kind,
                },
                vec![Source::Own(name.to_string())],
            ));
        }
        for breed in breeds_of(false) {
            let members = all_turtles(&AgentSet::TurtleBreed(breed));
            for name in &world.layout().breed(breed).owns {
                let source = Source::Breed(breed, name.clone());
                if let Some((_, sources)) = node_columns
                    .iter_mut()
                    .find(|(c, _)| c.title.eq_ignore_ascii_case(name))
                {
                    sources.push(source);
                } else if !taken(name, &["id", "label"], &node_columns) {
                    let kind = gephi_kind(members.iter().filter_map(|&w| turtle_value(w, name)));
                    node_columns.push((
                        Column {
                            title: name.clone(),
                            kind,
                        },
                        vec![source],
                    ));
                }
            }
        }
        let mut edge_columns: Vec<(Column, Vec<Source>)> = Vec::new();
        let links = all_links(&AgentSet::Links);
        let mut weights: Vec<Source> = Vec::new();
        for name in world.link_var_names(BreedId::LINKS) {
            if name.eq_ignore_ascii_case("weight") {
                weights.push(Source::Own(name.to_string()));
            }
            if taken(name, &["id", "label", "weight"], &edge_columns) {
                continue;
            }
            let kind = gephi_kind(links.iter().filter_map(|&k| link_value(k, name)));
            edge_columns.push((
                Column {
                    title: name.to_string(),
                    kind,
                },
                vec![Source::Own(name.to_string())],
            ));
        }
        for breed in breeds_of(true) {
            let members = all_links(&AgentSet::LinkBreed(breed));
            for name in &world.layout().breed(breed).owns {
                let source = Source::Breed(breed, name.clone());
                if name.eq_ignore_ascii_case("weight") {
                    weights.push(source);
                } else if let Some((_, sources)) = edge_columns
                    .iter_mut()
                    .find(|(c, _)| c.title.eq_ignore_ascii_case(name))
                {
                    sources.push(source);
                } else if !taken(name, &["id", "label"], &edge_columns) {
                    let kind = gephi_kind(members.iter().filter_map(|&k| link_value(k, name)));
                    edge_columns.push((
                        Column {
                            title: name.clone(),
                            kind,
                        },
                        vec![source],
                    ));
                }
            }
        }
        // A turtle's (or link's) value for a column, if the column's variables include one of
        // its own.
        let applies = |source: &Source, breed: Option<BreedId>| match source {
            Source::Own(_) => true,
            Source::Breed(b, _) => breed == Some(*b),
        };
        let name_of = |source: &Source| match source {
            Source::Own(n) | Source::Breed(_, n) => n.clone(),
        };
        let mut nodes = Vec::with_capacity(ctx.turtles.len());
        for &w in &ctx.turtles {
            let breed = world.turtle_breed(w);
            let mut values = Vec::with_capacity(node_columns.len());
            for (column, sources) in &node_columns {
                let mut value = None;
                for s in sources.iter().filter(|s| applies(s, breed)) {
                    if let Some(v) = turtle_value(w, &name_of(s)) {
                        value = Some(gephi_value(world, &v, column.kind)?);
                    }
                }
                values.push(value);
            }
            let label = turtle_value(w, "LABEL").unwrap_or_else(|| Value::string(""));
            let color = turtle_value(w, "COLOR").unwrap_or(Value::Number(0.0));
            let id = crate::dump::dump(world, &Value::Turtle(w), false);
            nodes.push(GephiNode {
                id: id
                    .trim_start_matches('(')
                    .trim_end_matches(')')
                    .replace(' ', "-"),
                label: gephi_text(world, &label),
                color: gephi_color(&color),
                values,
            });
        }
        let mut edges = Vec::with_capacity(ctx.links.len());
        for &k in &ctx.links {
            let breed = Some(k.breed);
            let mut values = Vec::with_capacity(edge_columns.len());
            for (column, sources) in &edge_columns {
                let mut value = None;
                for s in sources.iter().filter(|s| applies(s, breed)) {
                    if let Some(v) = link_value(k, &name_of(s)) {
                        value = Some(gephi_value(world, &v, column.kind)?);
                    }
                }
                values.push(value);
            }
            let mut weight = 1.0;
            for s in weights.iter().filter(|s| applies(s, breed)) {
                if let Some(v) = link_value(k, &name_of(s)) {
                    match v {
                        Value::Number(n) => weight = n,
                        other => {
                            return Err(failed(format!(
                                "Could not coerce {} to class java.lang.Double",
                                crate::dump::dump(world, &other, true)
                            )));
                        }
                    }
                }
            }
            let label = link_value(k, "LABEL").unwrap_or_else(|| Value::string(""));
            let color = link_value(k, "COLOR").unwrap_or(Value::Number(0.0));
            edges.push(Edge {
                source: ctx.place(k.end1).expect("an end in the context"),
                target: ctx.place(k.end2).expect("an end in the context"),
                directed: world.link_directed(k),
                label: gephi_text(world, &label),
                weight,
                color: gephi_color(&color),
                values,
            });
        }
        Ok(Network {
            node_columns: node_columns.into_iter().map(|(c, _)| c).collect(),
            edge_columns: edge_columns.into_iter().map(|(c, _)| c).collect(),
            nodes,
            edges,
        })
    }
}

impl Machine<'_> {
    /// `nw:load-gml` and the other formats the graph library reads, and `nw:load`, which picks
    /// the reader by the file's extension (`logos_nw::gephi::read`); then the extension's
    /// rules (research into its source). A turtle for each node in the file's order, of
    /// the breed its `breed` value names if the model has one, else of the given breed; its
    /// values set into the variables of their names (a missing value as empty text; one that
    /// doesn't fit, or a variable it lacks, passed over), its label, label color and color
    /// winning over values of those names. A link for each edge, likewise, its weight into
    /// `weight`; an edge the file leaves without a direction makes a link each way when its
    /// breed is directed. `links` take the direction of the first edge (else the file's). The
    /// new turtles then run the commands, in the order made (NetLogo's order for more than four
    /// turtles comes from Java's object hashes, which differ from run to run); after them, the
    /// extension's error if edges had a direction their breed hasn't.
    fn nw_load_gephi(&mut self, op: NwOp, args: &[Node], env: Env) -> Result<()> {
        use logos_nw::gephi::read::{self, Reader};
        let prim = Prim::Nw(op);
        let name = self.string_arg(prim, args, 0, env)?;
        let turtle_breed = self.nw_turtle_breed(prim, args, 1, env)?;
        let link_breed = self.nw_link_breed(prim, args, 2, env)?;
        let path = self.path(&name);
        let shown = java_file(&path);
        if !logos_platform_fs::exists(&path) {
            return Err(failed(format!("The file {shown} cannot be found.")));
        }
        let reader = match op {
            NwOp::LoadGml => Ok(Reader::Gml),
            NwOp::LoadGexf => Ok(Reader::Gexf),
            NwOp::LoadGdf => Ok(Reader::Gdf),
            NwOp::LoadDl => Ok(Reader::Dl),
            NwOp::LoadVna => Ok(Reader::Vna),
            _ => {
                let file = path.file_name().map(|f| f.to_string_lossy().into_owned());
                read::reader_for(file.as_deref().unwrap_or(""))
            }
        };
        let reader = match reader {
            Ok(r) => r,
            Err("") => return Err(failed(format!("Unable to find importer for {shown}"))),
            Err(refused) => return Err(failed(refused)),
        };
        let bytes =
            logos_platform_fs::read(&path).map_err(|e| failed(java_file_error(&path, &e)))?;
        // The library's exception, as NetLogo reports one that isn't the extension's.
        let net = read::read(reader, &String::from_utf8_lossy(&bytes)).map_err(Error::runtime)?;
        let mut made: Vec<Who> = Vec::with_capacity(net.nodes.len());
        for node in &net.nodes {
            let values = nw_loaded_values(&net.node_columns, node, None);
            let breed = nw_breed_named(self.world, &values, false).unwrap_or(turtle_breed);
            let who = self.nw_new_turtle(breed);
            for (name, value) in values {
                if name == "BREED" {
                    continue;
                }
                if let Some(var) = self.world.turtle_var(breed, &name) {
                    let _ = self.set_var(
                        crate::code::AgentVar::Turtle(var),
                        Agent::Turtle(who),
                        value,
                    );
                }
            }
            made.push(who);
        }
        let mut bad: Vec<String> = Vec::new();
        for edge in &net.edges {
            let values = nw_loaded_values(&net.edge_columns, &edge.element, Some(edge.weight));
            let breed = nw_breed_named(self.world, &values, true).unwrap_or(link_breed);
            let directed = if breed == BreedId::LINKS && self.world.links_directed().is_none() {
                let d = edge.directed.unwrap_or(net.directed == Some(true));
                self.world.set_links_directed(Some(d));
                d
            } else {
                let d = self.nw_directed(breed, false);
                // A GDF file's edges come undirected from the library whatever they are.
                if (d && edge.directed == Some(false) && reader != Reader::Gdf)
                    || (!d && edge.directed == Some(true))
                {
                    bad.push(format!(
                        "{}->{}",
                        net.nodes[edge.source].id, net.nodes[edge.target].id
                    ));
                }
                d
            };
            let (a, b) = (made[edge.source], made[edge.target]);
            let mut keys = vec![self.world.create_loaded_link(a, b, breed, directed)?];
            if directed && edge.directed.is_none() {
                keys.push(self.world.create_loaded_link(b, a, breed, directed)?);
            }
            for key in keys.into_iter().flatten() {
                for (name, value) in &values {
                    if name == "BREED" {
                        continue;
                    }
                    if let Some(var) = self.world.link_var(breed, name) {
                        let _ = self.set_var(
                            crate::code::AgentVar::Link(var),
                            Agent::Link(key),
                            value.clone(),
                        );
                    }
                }
            }
        }
        let members = made.iter().map(|&w| Agent::Turtle(w)).collect();
        self.ask_members(members, nw_block(args, 3), env)?;
        if !bad.is_empty() {
            return Err(failed(format!(
                "The following edges had a directedness different than their assigned breed. They have been given the directedness of their breed. If you wish to ignore this error, wrap this command in a CAREFULLY: {}",
                bad.join(", ")
            )));
        }
        Ok(())
    }
}

/// A node's or edge's values by variable name as the extension takes them from the library:
/// each column's (a missing one as empty text), then the label, label color, color and an
/// edge's weight, each replacing a column of its name.
fn nw_loaded_values(
    columns: &[String],
    element: &logos_nw::gephi::read::Element,
    weight: Option<f64>,
) -> Vec<(String, Value)> {
    use logos_nw::gephi::read::Datum;
    let mut out: Vec<(String, Value)> = Vec::new();
    let mut put = |name: &str, v: Value| match out.iter_mut().find(|(n, _)| n == name) {
        Some(slot) => slot.1 = v,
        None => out.push((name.to_string(), v)),
    };
    for (i, c) in columns.iter().enumerate() {
        let name = c.to_uppercase();
        let v = nw_loaded_value(&name, element.values.get(i).and_then(Option::as_ref));
        put(&name, v);
    }
    // Red, green and blue: the extension means to add the alpha when it isn't 255, but the
    // list it adds it to is a new one it drops (research into its source; NetLogo's
    // recorded loads show three numbers).
    let color = |c: logos_nw::gephi::Rgba| {
        Value::list(vec![
            Value::Number(f64::from(c.0)),
            Value::Number(f64::from(c.1)),
            Value::Number(f64::from(c.2)),
        ])
    };
    if let Some(l) = &element.label {
        put(
            "LABEL",
            nw_loaded_value("LABEL", Some(&Datum::Text(l.clone()))),
        );
    }
    if let Some(c) = element.label_color {
        put("LABEL-COLOR", color(c));
    }
    if let Some(c) = element.color {
        put("COLOR", color(c));
    }
    if let Some(w) = weight {
        put("WEIGHT", Value::Number(w));
    }
    out
}

/// A value from the library as the extension makes it NetLogo's, by the variable it goes to:
/// numbers, true or false, text and lists as they are, a missing value as empty text; for the
/// built-in number variables, text read as a number (else 0); for the colors, text read as a
/// number. Where nothing fits, empty text, which no such variable takes.
fn nw_loaded_value(name: &str, raw: Option<&logos_nw::gephi::read::Datum>) -> Value {
    use logos_nw::gephi::read::Datum;
    fn plain(raw: Option<&Datum>) -> Value {
        match raw {
            None => Value::string(""),
            Some(Datum::Number(n)) => Value::Number(*n),
            Some(Datum::Boolean(b)) => Value::Boolean(*b),
            Some(Datum::Text(s)) => Value::string(s),
            Some(Datum::List(items)) => Value::list(items.iter().map(|i| plain(Some(i))).collect()),
        }
    }
    let invalid = || Value::string("");
    match name {
        "XCOR" | "YCOR" | "HEADING" | "PEN-SIZE" | "THICKNESS" | "SIZE" => match raw {
            Some(Datum::Number(n)) => Value::Number(*n),
            Some(Datum::Text(s)) => Value::Number(java_parse_double(s).unwrap_or(0.0)),
            _ => invalid(),
        },
        // The extension's name for `hidden?`, which therefore never matches.
        "HIDDEN" => match raw {
            Some(Datum::Number(n)) => Value::Boolean(*n != 0.0),
            Some(Datum::Boolean(b)) => Value::Boolean(*b),
            Some(Datum::Text(s)) => Value::Boolean(s.eq_ignore_ascii_case("true")),
            _ => invalid(),
        },
        "COLOR" | "LABEL-COLOR" => match raw {
            Some(Datum::Number(n)) => Value::Number(*n),
            Some(Datum::List(_)) => plain(raw),
            Some(Datum::Text(s)) => java_parse_double(s).map_or_else(invalid, Value::Number),
            _ => invalid(),
        },
        _ => plain(raw),
    }
}

/// The breed a loaded node's or edge's `breed` value names, if the model declares it.
fn nw_breed_named(
    world: &crate::world::World,
    values: &[(String, Value)],
    links: bool,
) -> Option<BreedId> {
    let (_, Value::String(name)) = values.iter().find(|(n, _)| n == "BREED")? else {
        return None;
    };
    world
        .layout()
        .breed_id(name)
        .filter(|&b| b != BreedId::TURTLES && b != BreedId::LINKS)
        .filter(|&b| world.layout().breed(b).is_link == links)
}

/// The extension's type for a column with these values: a number if all are numbers (or there
/// are none), else true or false if all are, else text.
fn gephi_kind(values: impl Iterator<Item = Value>) -> logos_nw::gephi::Kind {
    use logos_nw::gephi::Kind;
    let values: Vec<Value> = values.collect();
    if values.iter().all(|v| matches!(v, Value::Number(_))) {
        Kind::Number
    } else if values.iter().all(|v| matches!(v, Value::Boolean(_))) {
        Kind::Boolean
    } else {
        Kind::Text
    }
}

/// A value as text for the library: as `write` shows it, a string without its outer quotes
/// (its escapes kept).
fn gephi_text(world: &crate::world::World, v: &Value) -> String {
    let shown = crate::dump::dump(world, v, true);
    match v {
        Value::String(_) => shown[1..shown.len() - 1].to_string(),
        _ => shown,
    }
}

/// A value in a column of a type, as the library holds it: a number as Java writes it, true or
/// false, or text; the extension's error when it doesn't fit.
fn gephi_value(
    world: &crate::world::World,
    v: &Value,
    kind: logos_nw::gephi::Kind,
) -> Result<String> {
    use logos_nw::gephi::Kind;
    match (v, kind) {
        (Value::Number(n), Kind::Number) => Ok(crate::dump::java_double(*n)),
        (Value::Boolean(b), Kind::Boolean) => Ok(b.to_string()),
        (_, Kind::Text) => Ok(gephi_text(world, v)),
        (_, Kind::Number | Kind::Boolean) => Err(failed(format!(
            "Could not coerce {} to class java.lang.{}",
            crate::dump::dump(world, v, true),
            if kind == Kind::Number {
                "Double"
            } else {
                "Boolean"
            }
        ))),
    }
}

/// A turtle's or link's color as the library keeps it: a color number's RGB, opaque, or an RGB
/// list's channels with its alpha.
fn gephi_color(color: &Value) -> logos_nw::gephi::Rgba {
    let channel = |v: Option<&Value>, default: u8| match v {
        Some(Value::Number(n)) => n.clamp(0.0, 255.0) as u8,
        _ => default,
    };
    match color {
        Value::Number(c) => {
            let [r, g, b] = crate::color::rgb(*c);
            logos_nw::gephi::Rgba(r, g, b, 255)
        }
        Value::List(items) => logos_nw::gephi::Rgba(
            channel(items.first(), 0),
            channel(items.get(1), 0),
            channel(items.get(2), 0),
            channel(items.get(3), 255),
        ),
        _ => logos_nw::gephi::Rgba(0, 0, 0, 255),
    }
}

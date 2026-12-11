//! Robustness curves (Baggio et al. 2016, Fig. 3): remove more and more of the nodes, or of the
//! groups of layers, and follow the interconnectedness relative to the network as it is when the
//! curve is run. That is not the context's reference: after a removal and without a new snapshot,
//! `multiplex:relative-interconnectedness` is below 1 while a curve still starts at 1.

use crate::network::{Cascade, Direction, Error, Multiplex};
use crate::removal::{Criterion, Experiment};
use crate::rng::{Draws, shuffle};

/// What a curve removes.
#[derive(Debug, Clone, PartialEq)]
pub enum Unit {
    /// Every node not yet removed.
    Nodes,
    /// These nodes only (households, say, where the context also has crews and
    /// organizations). Fractions are of their number.
    Among(Vec<usize>),
    /// The groups of an attribute: every value that still has a layer.
    Groups(String),
}

/// The order of removal.
#[derive(Debug, Clone, PartialEq)]
pub enum Targeting {
    /// A new shuffle of the units for each run.
    Random,
    /// Ranked once, on the network as it is.
    Ranked(Criterion),
    /// Ranked again after each removal.
    Adaptive(Criterion),
    /// The model's own order of nodes, the first to go first.
    Nodes(Vec<usize>),
    /// The model's own order of group values.
    Groups(Vec<String>),
}

/// One step of a curve: the fraction of the units actually removed, the mean relative
/// interconnectedness over the runs, and its standard deviation (0 for a targeted curve or
/// one run).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Point {
    pub fraction: f64,
    pub mean: f64,
    pub sd: f64,
}

/// The units of one experiment, as places: nodes, or groups by their place in the sorted list.
enum Units {
    Nodes(Vec<usize>),
    Groups(String, Vec<String>),
}

impl Units {
    fn len(&self) -> usize {
        match self {
            Units::Nodes(nodes) => nodes.len(),
            Units::Groups(_, values) => values.len(),
        }
    }
}

impl Multiplex {
    /// `multiplex:robustness-curve`: a removal experiment on a private copy, by the context's
    /// cascade and activity direction. See [`Multiplex::robustness_curve_by`].
    pub fn robustness_curve(
        &self,
        unit: &Unit,
        targeting: &Targeting,
        steps: &[f64],
        runs: usize,
        rng: &mut dyn Draws,
    ) -> Result<Vec<Point>, Error> {
        self.robustness_curve_by(
            self.cascade,
            self.activity,
            unit,
            targeting,
            steps,
            runs,
            rng,
        )
    }

    /// A robustness curve by a cascade and an activity direction of the caller's choosing.
    ///
    /// A step is a fraction f from 0 to 1; it removes floor(f · n + 0.5) of the n units, and
    /// the point reports the fraction that is. The steps may come in any order: each point is
    /// what the network is like with that many of the first units of the order gone.
    ///
    /// Random removal makes `runs` runs. Each shuffles the units, taken in who order (or the
    /// groups in sorted order), as NetLogo's `shuffle` does, and removes from the front; the
    /// draws are the shuffles', run after run. The mean is the sum over the runs, in order,
    /// divided by their number; the standard deviation is √(Σ (x − mean)² / (runs − 1)).
    /// Targeted removal draws nothing and ignores `runs`.
    ///
    /// Errors: nothing to remove, a step outside 0 to 1, no runs, an order that names
    /// something that is not a unit or runs out before a step is reached, and a network with
    /// no node in two layers.
    #[allow(clippy::too_many_arguments)]
    pub fn robustness_curve_by(
        &self,
        cascade: Cascade,
        activity: Direction,
        unit: &Unit,
        targeting: &Targeting,
        steps: &[f64],
        runs: usize,
        rng: &mut dyn Draws,
    ) -> Result<Vec<Point>, Error> {
        let intact = Experiment::with_rules(self, cascade, activity);
        if intact.interlayer_links() == 0 {
            return Err(Error::Undefined(
                "no node is in two layers, so there is no interconnectedness to follow".to_string(),
            ));
        }
        let units = match unit {
            Unit::Nodes => Units::Nodes(intact.nodes_left()),
            Unit::Among(nodes) => {
                let mut nodes = nodes.clone();
                nodes.sort_unstable();
                nodes.dedup();
                for &node in &nodes {
                    if node >= self.nodes() {
                        return Err(Error::Argument(format!(
                            "node {node} is outside the context's {} nodes",
                            self.nodes()
                        )));
                    }
                    if intact.is_removed(node) {
                        return Err(Error::Argument(format!(
                            "turtle {} is already removed",
                            self.who()[node]
                        )));
                    }
                }
                Units::Nodes(nodes)
            }
            Unit::Groups(attribute) => {
                Units::Groups(attribute.clone(), intact.groups_left(attribute)?)
            }
        };
        let n = units.len();
        if n == 0 {
            return Err(Error::Argument("there is nothing to remove".to_string()));
        }
        let mut counts = Vec::with_capacity(steps.len());
        for &step in steps {
            if !(0.0..=1.0).contains(&step) {
                return Err(Error::Argument(format!(
                    "a step is a fraction from 0 to 1, not {step}"
                )));
            }
            counts.push(((step * n as f64 + 0.5).floor() as usize).min(n));
        }
        // The steps from the fewest removed to the most, so one pass of removals serves all.
        let mut by_count: Vec<usize> = (0..steps.len()).collect();
        by_count.sort_by_key(|&s| counts[s]);
        let most = counts.iter().copied().max().unwrap_or(0);

        // Ranking by loss already removes one target after another: ranked once is ranked
        // again each time.
        let greedy = Targeting::Ranked(Criterion::InterconnectednessLoss);
        let targeting = match targeting {
            Targeting::Adaptive(Criterion::InterconnectednessLoss) => &greedy,
            other => other,
        };
        let random = matches!(targeting, Targeting::Random);
        if random && runs == 0 {
            return Err(Error::Argument(
                "a random curve needs at least one run".to_string(),
            ));
        }
        let runs = if random { runs } else { 1 };
        let mut values: Vec<Vec<f64>> = vec![Vec::with_capacity(runs); steps.len()];
        for _ in 0..runs {
            let mut experiment = intact.clone();
            // The order of this run, as places among the units; adaptive runs choose as they go.
            let order: Option<Vec<usize>> = match targeting {
                Targeting::Random => {
                    let mut order: Vec<usize> = (0..n).collect();
                    shuffle(&mut order, rng);
                    Some(order)
                }
                Targeting::Ranked(criterion) => {
                    Some(ranked(&experiment, &units, *criterion, None)?)
                }
                Targeting::Adaptive(_) => None,
                Targeting::Nodes(listed) => {
                    let Units::Nodes(nodes) = &units else {
                        return Err(Error::Argument(
                            "an order of nodes can't remove groups of layers".to_string(),
                        ));
                    };
                    Some(places(listed, nodes, most, |node| {
                        match self.who().get(*node) {
                            Some(who) => format!("turtle {who}"),
                            None => format!("node {node}"),
                        }
                    })?)
                }
                Targeting::Groups(listed) => {
                    let Units::Groups(_, values) = &units else {
                        return Err(Error::Argument(
                            "an order of groups can't remove nodes".to_string(),
                        ));
                    };
                    Some(places(listed, values, most, |value| {
                        format!("\"{value}\"")
                    })?)
                }
            };
            let mut gone = vec![false; n];
            let mut removed = 0;
            for &step in &by_count {
                while removed < counts[step] {
                    let place = match (&order, targeting) {
                        (Some(order), _) => order[removed],
                        (None, Targeting::Adaptive(criterion)) => {
                            ranked(&experiment, &units, *criterion, Some(&gone))?[0]
                        }
                        (None, _) => unreachable!("only adaptive runs have no order"),
                    };
                    match &units {
                        Units::Nodes(nodes) => experiment.remove_node(nodes[place]),
                        Units::Groups(attribute, values) => {
                            experiment.remove_group(attribute, &values[place])
                        }
                    }
                    gone[place] = true;
                    removed += 1;
                }
                values[step].push(experiment.relative_interconnectedness());
            }
        }

        Ok((0..steps.len())
            .map(|step| {
                let xs = &values[step];
                let mut sum = 0.0;
                for &x in xs {
                    sum += x;
                }
                let mean = sum / xs.len() as f64;
                let sd = if xs.len() < 2 {
                    0.0
                } else {
                    let mut squares = 0.0;
                    for &x in xs {
                        squares += (x - mean) * (x - mean);
                    }
                    (squares / (xs.len() - 1) as f64).sqrt()
                };
                Point {
                    fraction: counts[step] as f64 / n as f64,
                    mean,
                    sd,
                }
            })
            .collect())
    }
}

/// The units still there, as places, in removal order by a criterion on the experiment as it
/// stands.
fn ranked(
    experiment: &Experiment,
    units: &Units,
    criterion: Criterion,
    gone: Option<&[bool]>,
) -> Result<Vec<usize>, Error> {
    let left = |place: &usize| gone.is_none_or(|gone| !gone[*place]);
    match units {
        Units::Nodes(nodes) => {
            let candidates: Vec<usize> = (0..nodes.len())
                .filter(left)
                .map(|place| nodes[place])
                .collect();
            let order = experiment.rank_nodes(criterion, &candidates)?;
            Ok(order
                .into_iter()
                .map(|node| nodes.binary_search(&node).expect("a candidate"))
                .collect())
        }
        Units::Groups(attribute, values) => {
            let candidates: Vec<String> = (0..values.len())
                .filter(left)
                .map(|place| values[place].clone())
                .collect();
            let order = experiment.rank_groups(attribute, criterion, &candidates)?;
            Ok(order
                .into_iter()
                .map(|value| values.binary_search(&value).expect("a candidate"))
                .collect())
        }
    }
}

/// A listed order as places among the units: each entry a unit, none twice, and enough of
/// them for the largest step.
fn places<T: Ord>(
    listed: &[T],
    units: &[T],
    most: usize,
    show: impl Fn(&T) -> String,
) -> Result<Vec<usize>, Error> {
    let mut order = Vec::with_capacity(listed.len());
    for entry in listed {
        let place = units.binary_search(entry).map_err(|_| {
            Error::Argument(format!(
                "{} is in the order but is not one of the units to remove",
                show(entry)
            ))
        })?;
        if order.contains(&place) {
            return Err(Error::Argument(format!(
                "{} is in the order twice",
                show(entry)
            )));
        }
        order.push(place);
    }
    if order.len() < most {
        return Err(Error::Argument(format!(
            "the order names {} units, but the largest step removes {most}",
            order.len()
        )));
    }
    Ok(order)
}

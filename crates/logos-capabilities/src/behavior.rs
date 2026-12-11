//! Pure NetLogo 7.0.4 Behavioral Paradigm Library (`behavior.toml` & `behavior.nls`).
//!
//! Generates self-contained NetLogo 7.0.4 source code implementing 8 formal decision-making
//! paradigms, 5 interaction topologies, a uniform 3-stage decision lifecycle
//! (`init-<breed>-behavior`, `decide-<breed>`, `observe-<breed>-outcome`), multi-paradigm
//! tournament / heterogeneous mix dispatchers, paired observer diagnostic reporters, and the
//! `behavior.*` capability surface.
//!
//! The names it adds say what they are: a paradigm's variables and parameters carry the paradigm's
//! name (`satisficing-aspiration`, `q-epsilon`), a breed's procedures and reporters the breed's
//! (`decide-homesteads`, `homesteads-paradigm`). The generator below writes names that all start
//! `logos-`, and [`BehaviorSettings::name_map`] renames them to these. A model whose code uses the
//! `logos-` names keeps them until it is renamed ([`plan_rename`]).

use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};

use logos_nlogox::Nlogox;
use logos_project::{FileEntry, Project, Role};
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use serde_json::{Value as Json, json};

use crate::edit::Change;
use crate::names::{self, NameMap};
use crate::{CallError, Capability, Category, Context, Entry, ErrorKind, Preview, entry};

pub const SETTINGS_FILE: &str = "behavior.toml";
pub const NLS_FILE: &str = "behavior.nls";
/// The settings file for models that use the `logos-` names.
pub const LEGACY_SETTINGS_FILE: &str = "logos-behavior.toml";
pub const LEGACY_NLS_FILE: &str = "logos-behavior.nls";
/// What messages call the library.
const LIBRARY: &str = "agent behavior library";

/// The new name of each fixed name the generator writes: the agents' variables, the parameters
/// and the shared helpers. A breed's and a decision's names follow [`new_name`].
const RENAMED: &[(&str, &str)] = &[
    ("logos-behavior.nls", NLS_FILE),
    ("logos-behavior.toml", SETTINGS_FILE),
    ("logos-replicate", "replicate"),
    // Every paradigm's.
    ("logos-action", "action"),
    ("logos-last-payoff", "last-payoff"),
    ("logos-my-paradigm", "my-paradigm"),
    ("logos-paradigm-switch-rate", "paradigm-switch-rate"),
    // Random utility (logit choice).
    ("logos-probs", "logit-probs"),
    ("logos-rationality-beta", "logit-beta"),
    // Satisficing.
    ("logos-aspiration", "satisficing-aspiration"),
    ("logos-satisficed?", "satisficed?"),
    ("logos-init-aspiration", "satisficing-init-aspiration"),
    ("logos-adaptation-rate", "satisficing-adaptation-rate"),
    // Prospect theory.
    ("logos-ref-point", "prospect-ref-point"),
    ("logos-in-loss-domain?", "prospect-loss-domain?"),
    ("logos-prospect-val", "prospect-value"),
    ("logos-loss-lambda", "prospect-loss-lambda"),
    ("logos-alpha-gain", "prospect-alpha-gain"),
    ("logos-alpha-loss", "prospect-alpha-loss"),
    ("logos-prelec-gamma", "prospect-prelec-gamma"),
    // Q-learning.
    ("logos-action-idx", "q-action-index"),
    ("logos-q-values", "q-values"),
    ("logos-learning-rate", "q-learning-rate"),
    ("logos-discount-gamma", "q-discount-gamma"),
    ("logos-epsilon", "q-epsilon"),
    // Cultural imitation.
    ("logos-imitated?", "imitated?"),
    ("logos-imitation-beta", "imitation-beta"),
    ("logos-conformism-d", "imitation-conformism-d"),
    // CONSUMAT.
    ("logos-satisfaction", "consumat-satisfaction"),
    ("logos-uncertainty", "consumat-uncertainty"),
    ("logos-consumat-mode", "consumat-mode"),
    ("logos-s-thresh", "consumat-satisfaction-min"),
    ("logos-u-thresh", "consumat-uncertainty-max"),
    // Bounded confidence.
    ("logos-opinion", "opinion"),
    ("logos-confidence-eps", "confidence-bound"),
    ("logos-bc-epsilon", "confidence-epsilon"),
    ("logos-bc-mu", "confidence-mu"),
    // Theory of planned behavior.
    ("logos-intention", "tpb-intention"),
    ("logos-tpb-w-att", "tpb-attitude-weight"),
    ("logos-tpb-w-norm", "tpb-norm-weight"),
    ("logos-tpb-w-pbc", "tpb-control-weight"),
    // Topologies.
    ("logos-peer-radius", "peer-radius"),
    ("logos-ws-k", "small-world-k"),
    ("logos-ws-beta", "small-world-rewiring"),
    ("logos-ba-m", "scale-free-m"),
    // Shared helpers.
    ("logos-argmax-random", "random-argmax"),
    ("logos-softmax-probs", "softmax-probs"),
    ("logos-sample-index", "sample-index"),
    ("logos-prospect-value", "prospect-value-of"),
    ("logos-prelec-weight", "prelec-weight"),
    ("logos-fermi-prob", "fermi-probability"),
    ("logos-conformist-weight", "conformist-weight"),
    ("logos-conformist-pick", "conformist-pick"),
    ("logos-shannon-entropy", "shannon-entropy"),
    ("logos-softmax-pick", "softmax-pick"),
    ("logos-decide-consumat", "consumat-decide"),
    ("logos-build-watts-strogatz", "build-watts-strogatz"),
    ("logos-build-barabasi-albert", "build-barabasi-albert"),
];

/// The new name of a name the generator writes (`old`, which starts `logos-`), for a breed
/// whose further decisions are `slugs`:
/// - a fixed name, from [`RENAMED`];
/// - a decision's copy of a variable, the decision's name and the variable's
///   (`logos-aaa-contract-aspiration` is `aaa-contract-satisficing-aspiration`);
/// - a decision's copy of a shared helper, the helper's and the decision's
///   (`consumat-decide-aaa-contract`);
/// - `logos-peers-<breed>`, `<breed>-peers`;
/// - anything else, the name without `logos-` (`decide-homesteads`, `homesteads-paradigm`).
pub fn new_name(old: &str, slugs: &[String]) -> String {
    let lower = old.to_ascii_lowercase();
    let fixed = |n: &str| {
        RENAMED
            .iter()
            .find(|(a, _)| *a == n)
            .map(|(_, b)| (*b).to_owned())
    };
    if let Some(n) = fixed(&lower) {
        return n;
    }
    for slug in slugs {
        if let Some(rest) = lower.strip_prefix(&format!("logos-{slug}-"))
            && decision_vars().contains(&format!("logos-{rest}").as_str())
            && let Some(v) = fixed(&format!("logos-{rest}"))
        {
            return format!("{slug}-{v}");
        }
        if let Some(base) = lower.strip_suffix(&format!("-{slug}"))
            && let Some(h) = fixed(base)
        {
            return format!("{h}-{slug}");
        }
    }
    if let Some(breed) = lower.strip_prefix("logos-peers-") {
        return format!("{breed}-peers");
    }
    lower
        .strip_prefix(names::LEGACY_PREFIX)
        .unwrap_or(&lower)
        .to_owned()
}

/// [`new_name`] for a name with no breed's decisions: the catalog's.
fn plain_name(old: &str) -> String {
    new_name(old, &[])
}

#[derive(
    Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize, JsonSchema, Default,
)]
#[serde(rename_all = "kebab-case")]
pub enum ParadigmKind {
    #[default]
    RandomUtility,
    Satisficing,
    ProspectTheory,
    QLearning,
    CulturalImitation,
    Consumat,
    BoundedConfidence,
    PlannedBehavior,
}

impl ParadigmKind {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::RandomUtility => "random-utility",
            Self::Satisficing => "satisficing",
            Self::ProspectTheory => "prospect-theory",
            Self::QLearning => "q-learning",
            Self::CulturalImitation => "cultural-imitation",
            Self::Consumat => "consumat",
            Self::BoundedConfidence => "bounded-confidence",
            Self::PlannedBehavior => "planned-behavior",
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            Self::RandomUtility => "Random utility, logit choice (McFadden 1974)",
            Self::Satisficing => "Satisficing (Simon 1955)",
            Self::ProspectTheory => "Prospect theory, separable form (Kahneman & Tversky 1979)",
            Self::QLearning => "Q-learning with one state (Watkins and Dayan 1992)",
            Self::CulturalImitation => {
                "Payoff-biased and conformist imitation (Boyd & Richerson 1985)"
            }
            Self::Consumat => "CONSUMAT (Jager et al. 2000; Jager and Janssen 2012)",
            Self::BoundedConfidence => "Bounded confidence, damped Hegselmann-Krause update (2002)",
            Self::PlannedBehavior => "Theory of planned behavior (Ajzen 1991)",
        }
    }

    pub fn reference(self) -> &'static str {
        match self {
            Self::RandomUtility => {
                "McFadden, D. (1974). Conditional logit analysis of qualitative choice behavior."
            }
            Self::Satisficing => "Simon, H. A. (1955). A behavioral model of rational choice. QJE.",
            Self::ProspectTheory => {
                "Kahneman, D., & Tversky, A. (1979). Prospect theory. Econometrica, 47, 263-291; Prelec, D. (1998). The probability weighting function. Econometrica, 66, 497-527."
            }
            Self::QLearning => {
                "Watkins, C. J., & Dayan, P. (1992). Q-learning. Machine Learning, 8, 279-292."
            }
            Self::CulturalImitation => {
                "Boyd, R., & Richerson, P. J. (1985). Culture and the Evolutionary Process."
            }
            Self::Consumat => {
                "Jager, W., Janssen, M. A., De Vries, H. J. M., De Greef, J., & Vlek, C. A. J. (2000). Behaviour in commons dilemmas: Homo economicus and Homo psychologicus in an ecological-economic model. Ecological Economics, 35(3), 357-379; Jager, W., & Janssen, M. A. (2012). The Consumat II framework for integrated modeling of human decision making. TODO: confirm the exact title, venue and pages of the 2012 paper before release."
            }
            Self::BoundedConfidence => {
                "Deffuant, G. et al. (2000); Hegselmann, R., & Krause, U. (2002). Opinion dynamics and bounded confidence."
            }
            Self::PlannedBehavior => {
                "Ajzen, I. (1991). The theory of planned behavior. Organizational Behavior and Human Decision Processes."
            }
        }
    }

    pub fn description(self) -> &'static str {
        match self {
            Self::RandomUtility => {
                "Softmax multinomial logit over option utilities scaled by inverse temperature beta."
            }
            Self::Satisficing => {
                "Retains current action while payoff meets aspiration; searches and adapts aspiration otherwise."
            }
            Self::ProspectTheory => {
                "Values each option's outcome against an adaptive reference point with loss aversion lambda, and weights its probability with Prelec's function. This is the separable form; outcomes are not ranked as cumulative prospect theory does."
            }
            Self::QLearning => {
                "Learns one value per action with a single state (a multi-armed bandit) and chooses epsilon-greedily. With discount gamma above 0 the values grow toward payoff / (1 - gamma), so gamma defaults to 0."
            }
            Self::CulturalImitation => {
                "Copies higher-payoff peers via Fermi pairwise comparison combined with frequency-dependent conformist bias."
            }
            Self::Consumat => {
                "Switches dynamically between Repetition, Imitation, Deliberation, and Social Comparison based on satisfaction and uncertainty thresholds."
            }
            Self::BoundedConfidence => {
                "Moves each agent's opinion a fraction mu of the way toward the mean of the peers within epsilon, all agents in the same step as in Hegselmann-Krause (mu = 1 would be full Hegselmann-Krause averaging; the default is below 1), and maps the opinion to an action. Deffuant's random pairwise update is not implemented."
            }
            Self::PlannedBehavior => {
                "Forms behavioral intention as a weighted sum of Attitude, Subjective Norm (peer adoption share), and Perceived Behavioral Control."
            }
        }
    }

    pub fn parse(s: &str) -> Option<Self> {
        Some(match s.trim() {
            "random-utility" => Self::RandomUtility,
            "satisficing" => Self::Satisficing,
            "prospect-theory" => Self::ProspectTheory,
            "q-learning" => Self::QLearning,
            "cultural-imitation" => Self::CulturalImitation,
            "consumat" => Self::Consumat,
            "bounded-confidence" => Self::BoundedConfidence,
            "planned-behavior" => Self::PlannedBehavior,
            _ => return None,
        })
    }

    pub fn all() -> &'static [Self] {
        &[
            Self::RandomUtility,
            Self::Satisficing,
            Self::ProspectTheory,
            Self::QLearning,
            Self::CulturalImitation,
            Self::Consumat,
            Self::BoundedConfidence,
            Self::PlannedBehavior,
        ]
    }

    pub fn breed_own_vars(self) -> &'static [&'static str] {
        match self {
            Self::RandomUtility => &["logos-action", "logos-last-payoff", "logos-probs"],
            Self::Satisficing => &[
                "logos-action",
                "logos-aspiration",
                "logos-satisficed?",
                "logos-last-payoff",
            ],
            Self::ProspectTheory => &[
                "logos-action",
                "logos-ref-point",
                "logos-in-loss-domain?",
                "logos-prospect-val",
                "logos-last-payoff",
            ],
            Self::QLearning => &[
                "logos-action",
                "logos-action-idx",
                "logos-q-values",
                "logos-last-payoff",
            ],
            Self::CulturalImitation => &["logos-action", "logos-last-payoff", "logos-imitated?"],
            Self::Consumat => &[
                "logos-action",
                "logos-satisfaction",
                "logos-uncertainty",
                "logos-consumat-mode",
                "logos-last-payoff",
            ],
            Self::BoundedConfidence => &[
                "logos-opinion",
                "logos-confidence-eps",
                "logos-action",
                "logos-last-payoff",
            ],
            Self::PlannedBehavior => &["logos-action", "logos-intention", "logos-last-payoff"],
        }
    }

    pub fn global_sliders(self) -> Vec<SliderSpec> {
        match self {
            Self::RandomUtility => vec![SliderSpec::new(
                "logos-rationality-beta",
                0.0,
                10.0,
                1.0,
                0.1,
            )],
            Self::Satisficing => vec![
                SliderSpec::new("logos-init-aspiration", 0.0, 100.0, 5.0, 0.5),
                SliderSpec::new("logos-adaptation-rate", 0.0, 1.0, 0.2, 0.05),
            ],
            Self::ProspectTheory => vec![
                SliderSpec::new("logos-loss-lambda", 1.0, 5.0, 2.25, 0.05),
                SliderSpec::new("logos-alpha-gain", 0.1, 1.0, 0.88, 0.02),
                SliderSpec::new("logos-alpha-loss", 0.1, 1.0, 0.88, 0.02),
                SliderSpec::new("logos-prelec-gamma", 0.1, 1.0, 0.65, 0.05),
            ],
            Self::QLearning => vec![
                SliderSpec::new("logos-learning-rate", 0.0, 1.0, 0.2, 0.05),
                SliderSpec::new("logos-discount-gamma", 0.0, 1.0, 0.0, 0.05),
                SliderSpec::new("logos-epsilon", 0.0, 1.0, 0.1, 0.05),
            ],
            Self::CulturalImitation => vec![
                SliderSpec::new("logos-imitation-beta", 0.0, 10.0, 1.5, 0.1),
                SliderSpec::new("logos-conformism-d", -1.0, 2.0, 0.2, 0.05),
            ],
            Self::Consumat => vec![
                SliderSpec::new("logos-s-thresh", 0.0, 1.0, 0.5, 0.05),
                SliderSpec::new("logos-u-thresh", 0.0, 1.0, 0.5, 0.05),
            ],
            Self::BoundedConfidence => vec![
                SliderSpec::new("logos-bc-epsilon", 0.0, 1.0, 0.25, 0.05),
                SliderSpec::new("logos-bc-mu", 0.0, 0.5, 0.25, 0.05),
            ],
            Self::PlannedBehavior => vec![
                SliderSpec::new("logos-tpb-w-att", 0.0, 1.0, 0.4, 0.05),
                SliderSpec::new("logos-tpb-w-norm", 0.0, 1.0, 0.3, 0.05),
                SliderSpec::new("logos-tpb-w-pbc", 0.0, 1.0, 0.3, 0.05),
            ],
        }
    }

    pub fn observer_reporters(self, breed: &str, options: &[ActionOption]) -> Vec<String> {
        let mut out = Vec::new();
        for opt in options {
            out.push(format!("logos-{breed}-share-{}", sanitize_ident(&opt.name)));
        }
        match self {
            Self::RandomUtility => {
                out.push(format!("logos-{breed}-choice-entropy"));
            }
            Self::Satisficing => {
                out.push(format!("logos-{breed}-search-rate"));
                out.push(format!("logos-{breed}-mean-aspiration"));
            }
            Self::ProspectTheory => {
                out.push(format!("logos-{breed}-loss-domain-fraction"));
                out.push(format!("logos-{breed}-mean-prospect-val"));
            }
            Self::QLearning => {
                out.push(format!("logos-{breed}-policy-entropy"));
                out.push(format!("logos-{breed}-mean-max-q"));
            }
            Self::CulturalImitation => {
                out.push(format!("logos-{breed}-imitation-rate"));
                out.push(format!("logos-{breed}-action-herfindahl"));
            }
            Self::Consumat => {
                out.push(format!("logos-{breed}-mode-repetition"));
                out.push(format!("logos-{breed}-mode-imitation"));
                out.push(format!("logos-{breed}-mode-deliberation"));
                out.push(format!("logos-{breed}-mode-social-comparison"));
            }
            Self::BoundedConfidence => {
                out.push(format!("logos-{breed}-opinion-mean"));
                out.push(format!("logos-{breed}-opinion-variance"));
            }
            Self::PlannedBehavior => {
                out.push(format!("logos-{breed}-mean-intention"));
            }
        }
        out
    }

    /// The analyses that suit this paradigm, as `AnalysisItem` JSON with bindings to
    /// the paradigm's own reporters and parameters, and a `reason` to show the user.
    pub fn recommended_analyses(self, breed: &str, options: &[ActionOption]) -> Vec<Json> {
        let r = |name: &str| format!("logos-{breed}-{name}");
        let shares: Vec<String> = options
            .iter()
            .map(|o| r(&format!("share-{}", sanitize_ident(&o.name))))
            .collect();
        let first_share = shares.first().cloned().unwrap_or_else(|| r("share-opt"));
        let item = |kind: &str, bindings: Json, metrics: &[String], reason: &str| {
            let discipline = crate::notebook::analysis_catalog()
                .templates
                .into_iter()
                .find(|t| t.kind == kind)
                .map(|t| t.discipline)
                .unwrap_or_default();
            json!({
                "discipline": discipline,
                "kind": kind,
                "bindings": bindings,
                "metrics": metrics,
                "reason": reason,
            })
        };
        match self {
            Self::RandomUtility => vec![
                item(
                    "order_parameter_susceptibility",
                    json!({ "order_metric": r("choice-entropy"), "control_param": "logos-rationality-beta" }),
                    &[],
                    "Choice entropy against beta shows where choices turn from random to near-deterministic.",
                ),
                item(
                    "shannon_entropy_divergence",
                    json!({}),
                    &shares,
                    "Entropy of the option shares over time.",
                ),
            ],
            Self::Satisficing => vec![
                item(
                    "line_over_ticks",
                    json!({}),
                    &[r("mean-aspiration"), r("search-rate")],
                    "Aspiration and search rate over time.",
                ),
                item(
                    "bifurcation_hysteresis",
                    json!({ "state_metric": r("search-rate"), "driver_param": "logos-adaptation-rate" }),
                    &[],
                    "Final search rates across the adaptation rate, without averaging replicates together.",
                ),
            ],
            Self::ProspectTheory => vec![
                item(
                    "line_over_ticks",
                    json!({}),
                    &[r("loss-domain-fraction"), r("mean-prospect-val")],
                    "Share of agents in the loss domain over time.",
                ),
                item(
                    "bifurcation_hysteresis",
                    json!({ "state_metric": r("loss-domain-fraction"), "driver_param": "logos-loss-lambda" }),
                    &[],
                    "Sensitivity of the loss-domain share to loss aversion lambda.",
                ),
            ],
            Self::QLearning => vec![
                item(
                    "line_over_ticks",
                    json!({}),
                    &[r("policy-entropy")],
                    "Policy entropy over time: whether learning settles on one action.",
                ),
                item(
                    "replicate_ergodicity",
                    json!({ "target_metric": r("mean-max-q") }),
                    &[],
                    "Whether enough replicates were run for the mean Q value to settle.",
                ),
            ],
            Self::CulturalImitation => vec![
                item(
                    "shannon_entropy_divergence",
                    json!({}),
                    &shares,
                    "Whether one cultural variant takes over (entropy falls toward 0).",
                ),
                item(
                    "bifurcation_hysteresis",
                    json!({ "state_metric": r("action-herfindahl"), "driver_param": "logos-conformism-d" }),
                    &[],
                    "Several equilibria across the conformism strength D.",
                ),
            ],
            Self::Consumat => vec![
                item(
                    "compartment_stack_rt",
                    json!({}),
                    &[
                        r("mode-repetition"),
                        r("mode-imitation"),
                        r("mode-deliberation"),
                        r("mode-social-comparison"),
                    ],
                    "Shares of the four CONSUMAT modes over time.",
                ),
                item(
                    "phase_portrait_2d",
                    json!({ "metric_x": r("mode-repetition"), "metric_y": r("mode-deliberation") }),
                    &[],
                    "Habit against deliberation as the population settles.",
                ),
            ],
            Self::BoundedConfidence => vec![
                item(
                    "bifurcation_hysteresis",
                    json!({ "state_metric": r("opinion-variance"), "driver_param": "logos-bc-epsilon" }),
                    &[],
                    "Consensus or polarization across the confidence bound epsilon.",
                ),
                item(
                    "line_over_ticks",
                    json!({}),
                    &[r("opinion-variance")],
                    "How fast opinion variance falls.",
                ),
            ],
            Self::PlannedBehavior => vec![
                item(
                    "line_over_ticks",
                    json!({}),
                    &[r("mean-intention"), first_share.clone()],
                    "Intention against the behavior it predicts.",
                ),
                item(
                    "transfer_entropy_direction",
                    json!({ "source_metric": r("mean-intention"), "target_metric": first_share }),
                    &[],
                    "Whether intention leads behavior in time.",
                ),
            ],
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, JsonSchema, Default)]
#[serde(rename_all = "kebab-case")]
pub enum TopologyKind {
    #[default]
    MooreRadius,
    VonNeumann,
    SmallWorld,
    ScaleFree,
    MeanField,
}

impl TopologyKind {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::MooreRadius => "moore-radius",
            Self::VonNeumann => "von-neumann",
            Self::SmallWorld => "small-world",
            Self::ScaleFree => "scale-free",
            Self::MeanField => "mean-field",
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            Self::MooreRadius => "Agents within a radius",
            Self::VonNeumann => "Agents on the four neighboring patches",
            Self::SmallWorld => "Small-world network (Watts-Strogatz)",
            Self::ScaleFree => "Scale-free network (Barabasi-Albert)",
            Self::MeanField => "Everyone (well mixed)",
        }
    }

    pub fn description(self) -> &'static str {
        match self {
            Self::MooreRadius => {
                "Peers are other agents of the same breed within Euclidean distance peer-radius."
            }
            Self::VonNeumann => {
                "Peers are other agents of the same breed on the 4 orthogonal neighboring patches."
            }
            Self::SmallWorld => {
                "Constructs a Watts-Strogatz ring lattice with degree k and rewires edges with probability beta."
            }
            Self::ScaleFree => {
                "Constructs a Barabasi-Albert preferential attachment network where each newcomer adds m links."
            }
            Self::MeanField => {
                "Every other agent of the same breed is a peer (well-mixed global interaction)."
            }
        }
    }

    pub fn parse(s: &str) -> Option<Self> {
        Some(match s.trim() {
            "moore-radius" => Self::MooreRadius,
            "von-neumann" => Self::VonNeumann,
            "small-world" => Self::SmallWorld,
            "scale-free" => Self::ScaleFree,
            "mean-field" => Self::MeanField,
            _ => return None,
        })
    }

    pub fn all() -> &'static [Self] {
        &[
            Self::MooreRadius,
            Self::VonNeumann,
            Self::SmallWorld,
            Self::ScaleFree,
            Self::MeanField,
        ]
    }

    pub fn global_sliders(self) -> Vec<SliderSpec> {
        match self {
            Self::MooreRadius => vec![SliderSpec::new("logos-peer-radius", 1.0, 10.0, 3.0, 1.0)],
            Self::VonNeumann => vec![],
            Self::SmallWorld => vec![
                SliderSpec::new("logos-ws-k", 2.0, 12.0, 4.0, 2.0),
                SliderSpec::new("logos-ws-beta", 0.0, 1.0, 0.1, 0.05),
            ],
            Self::ScaleFree => vec![SliderSpec::new("logos-ba-m", 1.0, 10.0, 2.0, 1.0)],
            Self::MeanField => vec![],
        }
    }

    pub fn peers_expr(self, breed: &str) -> String {
        match self {
            Self::MooreRadius => format!("other {breed} in-radius logos-peer-radius"),
            Self::VonNeumann => format!("other ({breed}-on neighbors4)"),
            Self::SmallWorld | Self::ScaleFree => {
                if breed.eq_ignore_ascii_case("turtles") {
                    "link-neighbors".into()
                } else {
                    format!("link-neighbors with [breed = {breed}]")
                }
            }
            Self::MeanField => format!("other {breed}"),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct SliderSpec {
    pub name: String,
    pub min: f64,
    pub max: f64,
    pub default: f64,
    pub step: f64,
}

impl SliderSpec {
    pub fn new(name: &str, min: f64, max: f64, default: f64, step: f64) -> Self {
        Self {
            name: name.to_owned(),
            min,
            max,
            default,
            step,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct ActionOption {
    pub name: String,
    #[serde(default = "default_utility")]
    pub utility: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub probability: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub attitude: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub norm: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub control: Option<String>,
}

fn default_utility() -> String {
    "0".into()
}

impl ActionOption {
    pub fn new(name: impl Into<String>, utility: impl Into<String>) -> Self {
        Self {
            name: name.into(),
            utility: utility.into(),
            probability: None,
            attitude: None,
            norm: None,
            control: None,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(default)]
pub struct BreedBehavior {
    pub paradigm: ParadigmKind,
    pub topology: TopologyKind,
    pub options: Vec<ActionOption>,
    pub payoff_reporter: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub singular: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub satisfaction_reporter: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub uncertainty_reporter: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub reference_adaptation: Option<f64>,
    #[serde(skip_serializing_if = "BTreeMap::is_empty")]
    pub parameters: BTreeMap<String, f64>,
    /// Additional paradigms enabled for multi-paradigm tournaments or runtime chooser switching.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub enabled_paradigms: Vec<ParadigmKind>,
    /// Population shares for `"heterogeneous-mix"` mode (e.g. `{"satisficing": 0.6, "cultural-imitation": 0.4}`).
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub heterogeneous_shares: BTreeMap<String, f64>,
    /// Optional per-tick probability that an agent in `"heterogeneous-mix"` mode adopts a higher-payoff peer's paradigm.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub paradigm_switch_rate: Option<f64>,
    /// Further decisions, each with its own options, decided by the breed's paradigm with its
    /// own memory (`[[breeds.<breed>.decisions]]`); `options` stays the breed's first decision.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub decisions: Vec<Decision>,
}

/// A further decision of a breed: its own options and payoff, decided by the paradigm the
/// agent follows for all its decisions. Its code is the first decision's with every name of the
/// decision's own made distinct ([`decision_names`]).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema, Default)]
#[serde(default)]
#[schemars(rename = "BreedDecision")]
pub struct Decision {
    pub name: String,
    pub options: Vec<ActionOption>,
    /// What the decision earns, for the model's call to its observe procedure.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub payoff_reporter: Option<String>,
}

impl Decision {
    /// The decision's name as the generated code writes it.
    pub fn slug(&self) -> String {
        sanitize_ident(&self.name)
    }
}

/// The agent variables a paradigm keeps per decision: everything but the paradigm the agent
/// follows, which is one for all its decisions.
fn decision_vars() -> Vec<&'static str> {
    let mut out: Vec<&'static str> = Vec::new();
    for p in ParadigmKind::all() {
        for &v in p.breed_own_vars() {
            if !out.contains(&v) {
                out.push(v);
            }
        }
    }
    out
}

/// A decision's own name for a variable of the first decision: `logos-action` becomes
/// `logos-<decision>-action`.
pub fn decision_var(slug: &str, var: &str) -> String {
    format!("logos-{slug}-{}", var.trim_start_matches("logos-"))
}

/// The names a decision's code renames, from the first decision's: its variables, procedures
/// and reporters.
pub fn decision_names(breed: &str, slug: &str, reporters: &[String]) -> Vec<(String, String)> {
    let mut out: Vec<(String, String)> = decision_vars()
        .into_iter()
        .map(|v| (v.to_owned(), decision_var(slug, v)))
        .collect();
    out.push((
        format!("logos-decide-{breed}"),
        format!("logos-decide-{breed}-{slug}"),
    ));
    out.push((
        format!("logos-observe-{breed}-outcome"),
        format!("logos-observe-{breed}-{slug}-outcome"),
    ));
    for r in reporters {
        if let Some(rest) = r.strip_prefix(&format!("logos-{breed}-")) {
            out.push((r.clone(), format!("logos-{breed}-{slug}-{rest}")));
        }
    }
    // Longest first, so a name isn't replaced inside a longer one it begins.
    out.sort_by_key(|n| std::cmp::Reverse(n.0.len()));
    out
}

/// `text` with each whole name of `names` renamed (NetLogo names are case-insensitive and can
/// hold `-`, `?` and other marks, so a name only matches where neither side continues it).
pub fn rename_names(text: &str, names: &[(String, String)]) -> String {
    let continues = |c: char| c.is_alphanumeric() || "-_?!.%*<>=+/:'".contains(c);
    let lower = text.to_ascii_lowercase();
    let mut out = String::with_capacity(text.len());
    let mut i = 0;
    'scan: while i < text.len() {
        let before = text[..i].chars().next_back();
        if !before.is_some_and(continues) {
            for (from, to) in names {
                if lower[i..].starts_with(&from.to_ascii_lowercase()) {
                    let after = text[i + from.len()..].chars().next();
                    if !after.is_some_and(continues) {
                        out.push_str(to);
                        i += from.len();
                        continue 'scan;
                    }
                }
            }
        }
        let c = text[i..].chars().next().expect("a character");
        out.push(c);
        i += c.len_utf8();
    }
    out
}

/// The `to` and `to-report` blocks of generated code: (name, text through `end`).
fn procedure_blocks(text: &str) -> Vec<(String, String)> {
    let mut out = Vec::new();
    let mut current: Option<(String, String)> = None;
    for line in text.split_inclusive('\n') {
        if current.is_none() {
            let head = line.trim_start();
            if let Some(rest) = head
                .strip_prefix("to-report ")
                .or_else(|| head.strip_prefix("to "))
            {
                let name = rest.split_whitespace().next().unwrap_or("").to_owned();
                current = Some((name, String::new()));
            }
        }
        if let Some((_, body)) = current.as_mut() {
            body.push_str(line);
            if line.trim() == "end" {
                out.push(current.take().expect("a block"));
            }
        }
    }
    out
}

impl Default for BreedBehavior {
    fn default() -> Self {
        Self {
            paradigm: ParadigmKind::RandomUtility,
            topology: TopologyKind::MooreRadius,
            options: vec![
                ActionOption::new("cooperate", "1.0"),
                ActionOption::new("defect", "0.5"),
            ],
            payoff_reporter: "0".into(),
            singular: None,
            satisfaction_reporter: None,
            uncertainty_reporter: None,
            reference_adaptation: None,
            parameters: BTreeMap::new(),
            enabled_paradigms: Vec::new(),
            heterogeneous_shares: BTreeMap::new(),
            paradigm_switch_rate: None,
            decisions: Vec::new(),
        }
    }
}

impl BreedBehavior {
    pub fn effective_options(&self) -> Vec<ActionOption> {
        if self.options.is_empty() {
            vec![
                ActionOption::new("option-a", "1.0"),
                ActionOption::new("option-b", "0.5"),
            ]
        } else {
            self.options.clone()
        }
    }

    /// All active paradigms for this breed in deterministic order.
    pub fn active_paradigms(&self) -> Vec<ParadigmKind> {
        let mut list = vec![self.paradigm];
        for &p in &self.enabled_paradigms {
            if !list.contains(&p) {
                list.push(p);
            }
        }
        for k in self.heterogeneous_shares.keys() {
            if let Some(p) = ParadigmKind::parse(k)
                && !list.contains(&p)
            {
                list.push(p);
            }
        }
        list
    }

    pub fn is_multi_paradigm(&self) -> bool {
        self.active_paradigms().len() > 1 || !self.heterogeneous_shares.is_empty()
    }

    /// Whether agents draw their paradigm from a mix (`heterogeneous-mix`), so each keeps its own.
    pub fn is_mixed(&self) -> bool {
        !self.heterogeneous_shares.is_empty()
    }

    /// Union of `<breed>-own` variables needed by this breed: those of the paradigms it uses
    /// (one, the ones a tournament's chooser switches between, or a mix's), and
    /// `logos-my-paradigm` for a mix, as the generator writes them (before
    /// [`BehaviorSettings::name_map`]).
    pub fn required_breed_own_vars(&self) -> Vec<&'static str> {
        let active = self.active_paradigms();
        let mut vars: Vec<&'static str> = Vec::new();
        for p in &active {
            for &v in p.breed_own_vars() {
                if !vars.contains(&v) {
                    vars.push(v);
                }
            }
        }
        // Without a mix the paradigm is the chooser's, the same for every agent.
        if self.is_mixed() && !vars.contains(&"logos-my-paradigm") {
            vars.push("logos-my-paradigm");
        }
        vars
    }

    /// Every agent variable the breed's code needs: [`Self::required_breed_own_vars`], then
    /// each further decision's own copies of the paradigm's memory (as the generator writes
    /// them).
    pub fn breed_own_names(&self) -> Vec<String> {
        let first = self.required_breed_own_vars();
        let mut out: Vec<String> = first.iter().map(|v| v.to_string()).collect();
        for d in &self.decisions {
            for v in &first {
                if *v != "logos-my-paradigm" {
                    out.push(decision_var(&d.slug(), v));
                }
            }
        }
        out
    }

    /// The heterogeneous mix's paradigms and their weights (the shares given, positive ones
    /// only), each read from an Interface slider; empty when the breed has no mix.
    pub fn mixture_weights(&self) -> Vec<(ParadigmKind, f64)> {
        self.heterogeneous_shares
            .iter()
            .filter_map(|(k, &w)| ParadigmKind::parse(k).filter(|_| w > 0.0).map(|p| (p, w)))
            .collect()
    }

    /// The slugs of the breed's further decisions.
    fn slugs(&self) -> Vec<String> {
        self.decisions.iter().map(Decision::slug).collect()
    }

    /// Chooser choices for `<breed>-paradigm` when multi-paradigm is enabled.
    pub fn paradigm_chooser_choices(&self) -> Vec<String> {
        let mut out: Vec<String> = self
            .active_paradigms()
            .into_iter()
            .map(|p| p.as_str().to_owned())
            .collect();
        if !self.heterogeneous_shares.is_empty() && !out.iter().any(|s| s == "heterogeneous-mix") {
            out.push("heterogeneous-mix".into());
        }
        out
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema, Default)]
#[serde(default)]
pub struct BehaviorSettings {
    pub breeds: BTreeMap<String, BreedBehavior>,
    /// Names given otherwise because the model already used them: the usual name, then
    /// the one given, such as `action = "homesteads-action"`.
    #[serde(skip_serializing_if = "BTreeMap::is_empty")]
    pub names: BTreeMap<String, String>,
    /// Whether these are the settings of a model made before the rename (`logos-behavior.toml`,
    /// included as `logos-behavior.nls`): the generated code keeps the `logos-` names until
    /// the model is renamed ([`plan_rename`]).
    #[serde(skip)]
    #[schemars(skip)]
    pub legacy: bool,
}

#[derive(Debug, thiserror::Error)]
pub enum BehaviorError {
    #[error("cannot read {0}: {1}")]
    Read(String, std::io::Error),
    #[error("cannot write {0}: {1}")]
    Write(String, std::io::Error),
    #[error("invalid {SETTINGS_FILE}: {0}")]
    Toml(String),
}

/// Whether `code` includes the library's file from before the rename and not the new one: a model
/// whose names still start `logos-`.
pub fn uses_legacy_names(code: &str) -> bool {
    let includes = logos_syntax::structure_of([code]).includes;
    let has = |f: &str| includes.iter().any(|i| i.eq_ignore_ascii_case(f));
    has(LEGACY_NLS_FILE) && !has(NLS_FILE)
}

impl BehaviorSettings {
    pub fn starter(breed: &str, paradigm: ParadigmKind, topology: TopologyKind) -> Self {
        let mut breeds = BTreeMap::new();
        let breed_name = if breed.trim().is_empty() {
            "turtles".to_owned()
        } else {
            breed.trim().to_owned()
        };
        breeds.insert(
            breed_name,
            BreedBehavior {
                paradigm,
                topology,
                ..BreedBehavior::default()
            },
        );
        Self {
            breeds,
            ..Self::default()
        }
    }

    pub fn parse(text: &str) -> Result<Self, BehaviorError> {
        toml::from_str(text).map_err(|e| BehaviorError::Toml(e.to_string()))
    }

    /// The settings file: [`SETTINGS_FILE`], or [`LEGACY_SETTINGS_FILE`] for a model not
    /// renamed yet.
    pub fn settings_file(&self) -> &'static str {
        if self.legacy {
            LEGACY_SETTINGS_FILE
        } else {
            SETTINGS_FILE
        }
    }

    /// The generated code's file, which the model includes.
    pub fn nls_file(&self) -> &'static str {
        if self.legacy {
            LEGACY_NLS_FILE
        } else {
            NLS_FILE
        }
    }

    pub fn to_toml(&self) -> String {
        let body = toml::to_string_pretty(self).unwrap_or_default();
        format!(
            "# The agent behavior library's settings ({}).\n\
             # Plain NetLogo 7.0.4 code is generated from them in {}.\n\n{body}",
            self.settings_file(),
            self.nls_file()
        )
    }

    /// The settings in [`SETTINGS_FILE`].
    pub fn load(dir: &Path) -> Result<Option<Self>, BehaviorError> {
        Self::load_file(dir, false)
    }

    /// The settings a model uses: those in [`LEGACY_SETTINGS_FILE`] for a model that includes
    /// [`LEGACY_NLS_FILE`] ([`uses_legacy_names`]), and otherwise those in [`SETTINGS_FILE`].
    pub fn load_for(dir: &Path, code: &str) -> Result<Option<Self>, BehaviorError> {
        Self::load_file(dir, uses_legacy_names(code))
    }

    fn load_file(dir: &Path, legacy: bool) -> Result<Option<Self>, BehaviorError> {
        let path = dir.join(if legacy {
            LEGACY_SETTINGS_FILE
        } else {
            SETTINGS_FILE
        });
        if !path.is_file() {
            return Ok(None);
        }
        let text = std::fs::read_to_string(&path)
            .map_err(|e| BehaviorError::Read(path.display().to_string(), e))?;
        let mut s = Self::parse(&text)?;
        s.legacy = legacy;
        Ok(Some(s))
    }

    pub fn save(&self, dir: &Path) -> Result<(), BehaviorError> {
        let path = dir.join(self.settings_file());
        let tmp = path.with_extension("logos-tmp");
        std::fs::write(&tmp, self.to_toml())
            .and_then(|_| std::fs::rename(&tmp, &path))
            .map_err(|e| BehaviorError::Write(path.display().to_string(), e))
    }

    /// Every name the generator could write for these breeds, before renaming: what this
    /// configuration writes, and what each breed would write with all eight paradigms in a mix
    /// under each topology, so that a model renamed after its settings changed loses no name.
    pub fn legacy_universe(&self) -> Vec<String> {
        let mut text = generate_legacy_nls(self);
        for &t in TopologyKind::all() {
            let mut all = self.clone();
            for cfg in all.breeds.values_mut() {
                cfg.topology = t;
                cfg.enabled_paradigms = ParadigmKind::all().to_vec();
                for p in ParadigmKind::all() {
                    cfg.heterogeneous_shares
                        .entry(p.as_str().to_owned())
                        .or_insert(0.1);
                }
                cfg.paradigm_switch_rate.get_or_insert(0.05);
            }
            text.push_str(&generate_legacy_nls(&all));
            for s in all.legacy_sliders() {
                text.push_str(&format!(" {}", s.name));
            }
            for (breed, cfg) in &all.breeds {
                text.push_str(&format!(" logos-{breed}-paradigm"));
                for v in cfg.breed_own_names() {
                    text.push_str(&format!(" {v}"));
                }
            }
        }
        for (old, _) in RENAMED {
            text.push_str(&format!(" {old}"));
        }
        names::legacy_names(&text)
    }

    /// The usual new name of each name in [`Self::legacy_universe`].
    fn default_names(&self) -> Vec<(String, String)> {
        let slugs: Vec<String> = self
            .breeds
            .values()
            .flat_map(BreedBehavior::slugs)
            .collect();
        self.legacy_universe()
            .into_iter()
            .map(|old| {
                let new = new_name(&old, &slugs);
                (old, new)
            })
            .collect()
    }

    /// Old names to the names the generated code and the model use: none for a model not
    /// renamed yet, and otherwise [`new_name`]'s with [`Self::names`]' overrides.
    pub fn name_map(&self) -> NameMap {
        if self.legacy {
            return NameMap::identity();
        }
        NameMap::from_pairs(self.default_names().into_iter().map(|(old, new)| {
            let given = self.names.get(&new).cloned().unwrap_or(new);
            (old, given)
        }))
    }

    /// Checks the new names against the names `model` already has, giving any it uses the
    /// first breed's name before it (kept in [`Self::names`]), or says which name is taken.
    /// The model's other `__includes` are in `others`. Nothing to check for a model not
    /// renamed yet: its names start `logos-`.
    pub fn resolve_names(&mut self, model: &Nlogox, others: &[String]) -> Result<(), String> {
        if self.legacy {
            return Ok(());
        }
        let code = model.code().unwrap_or_default();
        let included = logos_syntax::structure_of([code.as_str()])
            .includes
            .iter()
            .any(|i| i.eq_ignore_ascii_case(NLS_FILE));
        // A model that includes the generated file already declares the library's names.
        let ours: BTreeSet<String> = if included {
            self.name_map()
                .pairs()
                .iter()
                .map(|(_, n)| n.to_ascii_lowercase())
                .collect()
        } else {
            BTreeSet::new()
        };
        let taken = names::model_names(model, others, &ours);
        let prefix = self
            .breeds
            .keys()
            .next()
            .cloned()
            .unwrap_or_else(|| "turtles".into());
        let mut overrides = self.names.clone();
        names::resolve(
            &self.default_names(),
            &taken,
            &prefix,
            &mut overrides,
            LIBRARY,
        )?;
        self.names = overrides;
        Ok(())
    }

    /// All required global slider specifications across all configured breeds, deduplicated in
    /// deterministic order: each paradigm's, the topology's, the switch rate, and a mix's
    /// weights ([`weight_slider`]), by the names the model uses.
    pub fn required_sliders(&self) -> Vec<SliderSpec> {
        let map = self.name_map();
        self.legacy_sliders()
            .into_iter()
            .map(|mut s| {
                s.name = map.name(&s.name);
                s
            })
            .collect()
    }

    /// [`Self::required_sliders`] by the generator's names. A parameter's value in the settings
    /// is found by either name.
    fn legacy_sliders(&self) -> Vec<SliderSpec> {
        let given = |s: &str| {
            let plain = plain_name(s);
            self.names.get(&plain).cloned().unwrap_or(plain)
        };
        let mut seen = Vec::new();
        let mut out = Vec::new();
        for (breed, cfg) in &self.breeds {
            let mut sliders = Vec::new();
            for (p, w) in cfg.mixture_weights() {
                sliders.push(SliderSpec::new(&weight_slider(breed, p), 0.0, 1.0, w, 0.01));
            }
            for p in cfg.active_paradigms() {
                sliders.extend(p.global_sliders());
            }
            sliders.extend(cfg.topology.global_sliders());
            if let Some(rate) = cfg.paradigm_switch_rate.filter(|_| cfg.is_mixed()) {
                sliders.push(SliderSpec::new(
                    "logos-paradigm-switch-rate",
                    0.0,
                    1.0,
                    rate,
                    0.05,
                ));
            }
            for mut s in sliders {
                let value = cfg
                    .parameters
                    .get(&s.name)
                    .or_else(|| cfg.parameters.get(&given(&s.name)));
                if let Some(&val) = value {
                    s.default = val;
                }
                if !seen.contains(&s.name) {
                    seen.push(s.name.clone());
                    out.push(s);
                }
            }
        }
        out
    }

    /// A breed's agent variables, by the names the model uses.
    pub fn breed_own_names(&self, breed: &str) -> Vec<String> {
        let map = self.name_map();
        self.breeds
            .get(breed)
            .map(|cfg| cfg.breed_own_names().iter().map(|v| map.name(v)).collect())
            .unwrap_or_default()
    }

    /// The paradigm chooser of a breed with more than one paradigm, by the name the model uses.
    pub fn chooser(&self, breed: &str) -> String {
        self.name_map().name(&format!("logos-{breed}-paradigm"))
    }

    /// The variable that numbers a tournament's replicates, by the name the model uses.
    pub fn replicate_variable(&self) -> String {
        self.name_map().name(LEGACY_REPLICATE)
    }

    /// All observer diagnostic reporter names generated for the configured breeds, by the names
    /// the model uses.
    pub fn observer_reporters(&self) -> Vec<String> {
        let map = self.name_map();
        self.legacy_reporters()
            .into_iter()
            .map(|r| map.name(&r))
            .collect()
    }

    /// [`Self::observer_reporters`] by the generator's names.
    fn legacy_reporters(&self) -> Vec<String> {
        let mut out = Vec::new();
        for (breed, cfg) in &self.breeds {
            let opts = cfg.effective_options();
            for p in cfg.active_paradigms() {
                for r in p.observer_reporters(breed, &opts) {
                    if !out.contains(&r) {
                        out.push(r);
                    }
                }
            }
            if cfg.is_multi_paradigm() {
                for p in cfg.active_paradigms() {
                    let rep = format!("logos-{breed}-paradigm-share-{}", p.as_str());
                    if !out.contains(&rep) {
                        out.push(rep);
                    }
                }
            }
            // Each further decision's shares and its paradigm's diagnostics.
            for d in &cfg.decisions {
                let opts = if d.options.is_empty() {
                    cfg.effective_options()
                } else {
                    d.options.clone()
                };
                let mut own: Vec<String> = Vec::new();
                for p in cfg.active_paradigms() {
                    own.extend(p.observer_reporters(breed, &opts));
                }
                let names = decision_names(breed, &d.slug(), &own);
                for r in own {
                    let r = rename_names(&r, &names);
                    if !out.contains(&r) {
                        out.push(r);
                    }
                }
            }
        }
        out
    }
}

pub fn sanitize_ident(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    for c in s.chars() {
        if c.is_ascii_alphanumeric() || c == '-' || c == '_' || c == '?' {
            out.push(c.to_ascii_lowercase());
        } else if c.is_whitespace() {
            out.push('-');
        }
    }
    if out.is_empty() { "opt".into() } else { out }
}

fn singular_for(breed: &str, explicit: Option<&str>) -> String {
    if let Some(s) = explicit.filter(|s| !s.trim().is_empty()) {
        return s.trim().to_ascii_lowercase();
    }
    let lower = breed.trim().to_ascii_lowercase();
    if lower == "wolves" {
        "wolf".into()
    } else if lower == "people" {
        "person".into()
    } else if lower.ends_with("ies") && lower.len() > 3 {
        format!("{}y", &lower[..lower.len() - 3])
    } else if lower.ends_with("ses") || lower.ends_with("xes") || lower.ends_with("ches") {
        lower[..lower.len() - 2].to_owned()
    } else if lower.ends_with('s') && lower.len() > 1 {
        lower[..lower.len() - 1].to_owned()
    } else {
        format!("{lower}-agent")
    }
}

/// Generates the complete, self-contained NetLogo 7.0.4 `.nls` file for `settings`, with the
/// names the model uses.
pub fn generate_nls(settings: &BehaviorSettings) -> String {
    settings.name_map().apply(&generate_legacy_nls(settings))
}

/// [`generate_nls`] with the generator's names, from before the rename.
fn generate_legacy_nls(settings: &BehaviorSettings) -> String {
    let mut out = String::new();
    out.push_str(
        "; Generated by Logos's agent behavior library. Runs in\n\
         ; plain NetLogo 7.0.4. Do not edit by hand; regenerate from logos-behavior.toml.\n\n",
    );

    let sliders = settings.legacy_sliders();
    let choosers: Vec<String> = settings
        .breeds
        .iter()
        .filter(|(_, c)| c.is_multi_paradigm())
        .map(|(b, c)| {
            format!(
                ";   logos-{b}-paradigm (a chooser: {})\n",
                c.paradigm_chooser_choices().join(", ")
            )
        })
        .collect();
    if !sliders.is_empty() || !choosers.is_empty() {
        out.push_str(
            "; Expected global parameters (define as Interface sliders or in globals [...]):\n",
        );
        for s in &sliders {
            out.push_str(&format!(
                ";   {} (default {}, range {} .. {})\n",
                s.name, s.default, s.min, s.max
            ));
        }
        out.extend(choosers);
        out.push('\n');
    }

    out.push_str(&format!(
        "; Numbers a tournament's replicates; its experiment seeds runs from it.\n\
         globals [ {LEGACY_REPLICATE} ]\n\n"
    ));
    out.push_str(CORE_HELPERS_NLS);
    out.push('\n');
    let uses = |p: ParadigmKind| {
        settings
            .breeds
            .values()
            .any(|c| c.active_paradigms().contains(&p))
    };
    let topology = |t: TopologyKind| settings.breeds.values().any(|c| c.topology == t);
    for (used, text) in [
        (uses(ParadigmKind::RandomUtility), SOFTMAX_PICK_NLS),
        (uses(ParadigmKind::Consumat), CONSUMAT_NLS),
        (topology(TopologyKind::SmallWorld), WATTS_STROGATZ_NLS),
        (topology(TopologyKind::ScaleFree), BARABASI_ALBERT_NLS),
    ] {
        if used {
            out.push('\n');
            out.push_str(text);
            out.push('\n');
        }
    }
    out.push('\n');

    for (breed, cfg) in &settings.breeds {
        out.push_str(&generate_breed_section(breed, cfg));
        out.push('\n');
    }

    out
}

const CORE_HELPERS_NLS: &str = r#"; --- Shared Behavioral & Network Helpers ---

to-report logos-argmax-random [ values ]
  ; The place of the largest value; ties are broken at random, so equal values (Q-values
  ; before any learning, equal utilities) don't all pick the first option.
  let best max values
  report one-of filter [ i -> item i values = best ] n-values length values [ i -> i ]
end

to-report logos-softmax-probs [ utilities beta ]
  if empty? utilities [ report [] ]
  let u-max max utilities
  let weights map [ u -> exp (beta * (u - u-max)) ] utilities
  let total sum weights
  if total <= 0 [
    let n length utilities
    report n-values n [ 1.0 / n ]
  ]
  report map [ w -> w / total ] weights
end

to-report logos-sample-index [ probs ]
  let r random-float 1.0
  let acc 0.0
  let idx 0
  foreach probs [ p ->
    set acc (acc + p)
    if r <= acc [ report idx ]
    set idx (idx + 1)
  ]
  report (length probs - 1)
end

to-report logos-prospect-value [ outcome ref-point alpha-gain alpha-loss lambda ]
  let delta (outcome - ref-point)
  if delta = 0 [ report 0 ]
  ifelse delta > 0 [
    report (delta ^ alpha-gain)
  ] [
    report (-1 * lambda * ((-1 * delta) ^ alpha-loss))
  ]
end

to-report logos-prelec-weight [ p gamma ]
  if p <= 0 [ report 0 ]
  if p >= 1 [ report 1 ]
  report exp (-1 * ((-1 * ln p) ^ gamma))
end

to-report logos-fermi-prob [ my-payoff peer-payoff beta ]
  let diff (peer-payoff - my-payoff)
  let x (-1 * beta * diff)
  if x > 50 [ report 0.0 ]
  if x < -50 [ report 1.0 ]
  report 1.0 / (1.0 + exp x)
end

to-report logos-conformist-weight [ f d ]
  if f <= 0 [ report 0 ]
  report f ^ (1.0 + d)
end

to-report logos-conformist-pick [ options peers d ]
  if not any? peers [ report one-of options ]
  let n count peers
  let weights map [ opt -> logos-conformist-weight ((count peers with [ logos-action = opt ]) / n) d ] options
  let total sum weights
  if total <= 0 [ report one-of options ]
  let probs map [ w -> w / total ] weights
  report item (logos-sample-index probs) options
end

to-report logos-shannon-entropy [ probs ]
  let h 0.0
  foreach probs [ p ->
    if p > 1e-12 [
      set h (h - (p * (ln p / ln 2)))
    ]
  ]
  report h
end
"#;

/// `logos-softmax-pick` sets `logos-probs`, which only random-utility breeds own, so it is
/// written only when a breed uses that paradigm (NetLogo rejects a name no breed declares).
const SOFTMAX_PICK_NLS: &str = r#"to-report logos-softmax-pick [ options utilities beta ]
  let probs logos-softmax-probs utilities beta
  set logos-probs probs
  let idx logos-sample-index probs
  report item idx options
end
"#;

/// Sets the CONSUMAT variables; written only when a breed uses CONSUMAT.
const CONSUMAT_NLS: &str = r#"to-report logos-decide-consumat [ options utilities peers s-thresh u-thresh ]
  ifelse logos-satisfaction >= s-thresh [
    ifelse logos-uncertainty <= u-thresh [
      set logos-consumat-mode "repetition"
    ] [
      set logos-consumat-mode "imitation"
      if any? peers [ set logos-action [logos-action] of one-of peers ]
    ]
  ] [
    ifelse logos-uncertainty <= u-thresh [
      set logos-consumat-mode "deliberation"
      let best-u max utilities
      set logos-action item (logos-argmax-random utilities) options
    ] [
      set logos-consumat-mode "social-comparison"
      if any? peers [
        let best-peer max-one-of peers [ logos-last-payoff ]
        if [logos-last-payoff] of best-peer > logos-last-payoff [
          set logos-action [logos-action] of best-peer
        ]
      ]
    ]
  ]
  report logos-action
end
"#;

const WATTS_STROGATZ_NLS: &str = r#"to logos-build-watts-strogatz [ agents k-nearest rewire-prob ]
  let agent-list sort agents
  let n length agent-list
  if n < 2 [ stop ]
  let half-k int (k-nearest / 2)
  if half-k < 1 [ set half-k 1 ]
  let i 0
  while [ i < n ] [
    let u item i agent-list
    let step 1
    while [ step <= half-k ] [
      let v item ((i + step) mod n) agent-list
      if u != v [
        ask u [ create-link-with v ]
      ]
      set step (step + 1)
    ]
    set i (i + 1)
  ]
  ; Rewire each lattice link once: keep end1, move the other end to a random agent that
  ; isn't already a neighbor. The new link is made before the old one dies, because `die`
  ; ends the link's code.
  let lattice [ self ] of links with [ member? end1 agents and member? end2 agents ]
  foreach lattice [ l ->
    if is-link? l and random-float 1.0 < rewire-prob [
      let anchor [ end1 ] of l
      let candidates agents with [ self != anchor and not link-neighbor? anchor ]
      if any? candidates [
        let target one-of candidates
        ask anchor [ create-link-with target ]
        ask l [ die ]
      ]
    ]
  ]
end
"#;

const BARABASI_ALBERT_NLS: &str = r#"to logos-build-barabasi-albert [ agents m-edges ]
  let agent-list sort agents
  let n length agent-list
  if n < 2 [ stop ]
  let m int m-edges
  if m < 1 [ set m 1 ]
  let m0 max (list (m + 1) 2)
  if m0 > n [ set m0 n ]
  let i 0
  while [ i < m0 ] [
    let j (i + 1)
    while [ j < m0 ] [
      let u item i agent-list
      let v item j agent-list
      ask u [ create-link-with v ]
      set j (j + 1)
    ]
    set i (i + 1)
  ]
  let idx m0
  while [ idx < n ] [
    let newcomer item idx agent-list
    let existing sublist agent-list 0 idx
    let added 0
    while [ added < m and added < length existing ] [
      let candidates filter [ c -> not [link-neighbor? newcomer] of c ] existing
      if empty? candidates [ set added m ]
      if not empty? candidates [
        let degs map [ c -> ([count my-links] of c) + 1 ] candidates
        let total sum degs
        let probs map [ d -> d / total ] degs
        let chosen item (logos-sample-index probs) candidates
        ask newcomer [ create-link-with chosen ]
        set added (added + 1)
      ]
    ]
    set idx (idx + 1)
  ]
end
"#;

fn emit_paradigm_init_lines(
    s: &mut String,
    paradigm: ParadigmKind,
    n_opts: usize,
    uniform_prob: f64,
    indent: &str,
) {
    match paradigm {
        ParadigmKind::RandomUtility => {
            s.push_str(&format!(
                "{indent}set logos-probs n-values {n_opts} [ {uniform_prob:.6} ]\n"
            ));
        }
        ParadigmKind::Satisficing => {
            s.push_str(&format!(
                "{indent}set logos-aspiration logos-init-aspiration\n{indent}set logos-satisficed? true\n"
            ));
        }
        ParadigmKind::ProspectTheory => {
            s.push_str(&format!(
                "{indent}set logos-ref-point 0\n{indent}set logos-in-loss-domain? false\n{indent}set logos-prospect-val 0\n"
            ));
        }
        ParadigmKind::QLearning => {
            s.push_str(&format!(
                "{indent}set logos-action-idx position logos-action options\n{indent}set logos-q-values n-values {n_opts} [ 0.0 ]\n"
            ));
        }
        ParadigmKind::CulturalImitation => {
            s.push_str(&format!("{indent}set logos-imitated? false\n"));
        }
        ParadigmKind::Consumat => {
            s.push_str(&format!(
                "{indent}set logos-satisfaction 0.5\n{indent}set logos-uncertainty 0.5\n{indent}set logos-consumat-mode \"repetition\"\n"
            ));
        }
        ParadigmKind::BoundedConfidence => {
            s.push_str(&format!(
                "{indent}set logos-opinion random-float 1.0\n{indent}set logos-confidence-eps logos-bc-epsilon\n"
            ));
        }
        ParadigmKind::PlannedBehavior => {
            s.push_str(&format!("{indent}set logos-intention 0.0\n"));
        }
    }
}

#[allow(clippy::too_many_arguments)]
fn emit_paradigm_decide_body(
    s: &mut String,
    breed: &str,
    cfg: &BreedBehavior,
    paradigm: ParadigmKind,
    opts: &[ActionOption],
    utilities_list: &str,
    n_opts: usize,
    uniform_prob: f64,
    indent: &str,
) {
    match paradigm {
        ParadigmKind::RandomUtility => {
            s.push_str(&format!(
                "{indent}let utilities {utilities_list}\n{indent}set logos-action logos-softmax-pick options utilities logos-rationality-beta\n"
            ));
        }
        ParadigmKind::Satisficing => {
            s.push_str(&format!(
                "{indent}ifelse logos-last-payoff >= logos-aspiration [\n\
                 {indent}  set logos-satisficed? true\n\
                 {indent}] [\n\
                 {indent}  set logos-satisficed? false\n\
                 {indent}  let utilities {utilities_list}\n\
                 {indent}  let best-u max utilities\n\
                 {indent}  ifelse best-u >= logos-aspiration [\n\
                 {indent}    set logos-action item (logos-argmax-random utilities) options\n\
                 {indent}  ] [\n\
                 {indent}    set logos-action one-of options\n\
                 {indent}  ]\n\
                 {indent}]\n"
            ));
        }
        ParadigmKind::ProspectTheory => {
            let probs_exprs = opts
                .iter()
                .map(|o| {
                    o.probability
                        .as_deref()
                        .map(|p| format!("({p})"))
                        .unwrap_or_else(|| format!("{uniform_prob:.6}"))
                })
                .collect::<Vec<_>>()
                .join(" ");
            s.push_str(&format!(
                "{indent}let outcomes {utilities_list}\n\
                 {indent}let raw-probs (list {probs_exprs})\n\
                 {indent}let prospects (map [ [x p] ->\n\
                 {indent}  (logos-prospect-value x logos-ref-point logos-alpha-gain logos-alpha-loss logos-loss-lambda) * (logos-prelec-weight p logos-prelec-gamma)\n\
                 {indent}] outcomes raw-probs)\n\
                 {indent}let best-v max prospects\n\
                 {indent}let best-idx logos-argmax-random prospects\n\
                 {indent}set logos-prospect-val best-v\n\
                 {indent}set logos-in-loss-domain? ((item best-idx outcomes) < logos-ref-point)\n\
                 {indent}set logos-action item best-idx options\n"
            ));
        }
        ParadigmKind::QLearning => {
            s.push_str(&format!(
                "{indent}if not is-list? logos-q-values or length logos-q-values != {n_opts} [\n\
                 {indent}  set logos-q-values n-values {n_opts} [ 0.0 ]\n\
                 {indent}]\n\
                 {indent}ifelse random-float 1.0 < logos-epsilon [\n\
                 {indent}  set logos-action-idx random {n_opts}\n\
                 {indent}] [\n\
                 {indent}  set logos-action-idx logos-argmax-random logos-q-values\n\
                 {indent}]\n\
                 {indent}set logos-action item logos-action-idx options\n"
            ));
        }
        ParadigmKind::CulturalImitation => {
            s.push_str(&format!(
                "{indent}let peers logos-peers-{breed}\n\
                 {indent}set logos-imitated? false\n\
                 {indent}if any? peers [\n\
                 {indent}  let model-peer one-of peers\n\
                 {indent}  let p-copy logos-fermi-prob logos-last-payoff ([logos-last-payoff] of model-peer) logos-imitation-beta\n\
                 {indent}  ifelse random-float 1.0 < p-copy [\n\
                 {indent}    set logos-action [logos-action] of model-peer\n\
                 {indent}    set logos-imitated? true\n\
                 {indent}  ] [\n\
                 {indent}    if logos-conformism-d != 0 [\n\
                 {indent}      set logos-action logos-conformist-pick options peers logos-conformism-d\n\
                 {indent}      set logos-imitated? true\n\
                 {indent}    ]\n\
                 {indent}  ]\n\
                 {indent}]\n"
            ));
        }
        ParadigmKind::Consumat => {
            if let Some(sat) = cfg
                .satisfaction_reporter
                .as_deref()
                .filter(|x| !x.is_empty())
            {
                s.push_str(&format!("{indent}set logos-satisfaction ({sat})\n"));
            }
            if let Some(unc) = cfg
                .uncertainty_reporter
                .as_deref()
                .filter(|x| !x.is_empty())
            {
                s.push_str(&format!("{indent}set logos-uncertainty ({unc})\n"));
            }
            s.push_str(&format!(
                "{indent}let utilities {utilities_list}\n\
                 {indent}let peers logos-peers-{breed}\n\
                 {indent}set logos-action logos-decide-consumat options utilities peers logos-s-thresh logos-u-thresh\n"
            ));
        }
        ParadigmKind::BoundedConfidence => {
            s.push_str(&format!(
                "{indent}set logos-confidence-eps logos-bc-epsilon\n\
                 {indent}let my-op logos-opinion\n\
                 {indent}let eps logos-confidence-eps\n\
                 {indent}let peers (logos-peers-{breed}) with [ abs (logos-opinion - my-op) <= eps ]\n\
                 {indent}if any? peers [\n\
                 {indent}  let peer-mean mean [ logos-opinion ] of peers\n\
                 {indent}  set logos-opinion (logos-opinion + logos-bc-mu * (peer-mean - logos-opinion))\n\
                 {indent}]\n\
                 {indent}let idx min (list ({n_opts} - 1) (max (list 0 int (logos-opinion * {n_opts}))))\n\
                 {indent}set logos-action item idx options\n"
            ));
        }
        ParadigmKind::PlannedBehavior => {
            let att_exprs = opts
                .iter()
                .map(|o| format!("({})", o.attitude.as_deref().unwrap_or(&o.utility)))
                .collect::<Vec<_>>()
                .join(" ");
            let norm_exprs = opts
                .iter()
                .map(|o| {
                    if let Some(n) = o.norm.as_deref() {
                        format!("({n})")
                    } else {
                        let lit = format!("\"{}\"", o.name.replace('"', "\\\""));
                        format!(
                            "(ifelse-value any? peers [ (count peers with [ logos-action = {lit} ]) / (count peers) ] [ {uniform_prob:.6} ])"
                        )
                    }
                })
                .collect::<Vec<_>>()
                .join(" ");
            let pbc_exprs = opts
                .iter()
                .map(|o| format!("({})", o.control.as_deref().unwrap_or("1.0")))
                .collect::<Vec<_>>()
                .join(" ");
            s.push_str(&format!(
                "{indent}let peers logos-peers-{breed}\n\
                 {indent}let attitudes (list {att_exprs})\n\
                 {indent}let norms (list {norm_exprs})\n\
                 {indent}let controls (list {pbc_exprs})\n\
                 {indent}let intentions (map [ [a sn pbc] ->\n\
                 {indent}  (logos-tpb-w-att * a) + (logos-tpb-w-norm * sn) + (logos-tpb-w-pbc * pbc)\n\
                 {indent}] attitudes norms controls)\n\
                 {indent}let best-i max intentions\n\
                 {indent}set logos-intention best-i\n\
                 {indent}set logos-action item (logos-argmax-random intentions) options\n"
            ));
        }
    }
}

fn emit_paradigm_observe_body(
    s: &mut String,
    breed: &str,
    cfg: &BreedBehavior,
    paradigm: ParadigmKind,
    n_opts: usize,
    indent: &str,
) {
    match paradigm {
        ParadigmKind::RandomUtility
        | ParadigmKind::CulturalImitation
        | ParadigmKind::PlannedBehavior
        | ParadigmKind::BoundedConfidence => {}
        ParadigmKind::Satisficing => {
            s.push_str(&format!(
                "{indent}set logos-satisficed? (payoff >= logos-aspiration)\n\
                 {indent}set logos-aspiration ((1.0 - logos-adaptation-rate) * logos-aspiration + logos-adaptation-rate * payoff)\n"
            ));
        }
        ParadigmKind::ProspectTheory => {
            let adapt = cfg.reference_adaptation.unwrap_or(0.2);
            s.push_str(&format!(
                "{indent}set logos-in-loss-domain? (payoff < logos-ref-point)\n\
                 {indent}set logos-ref-point ((1.0 - {adapt:.4}) * logos-ref-point + {adapt:.4} * payoff)\n"
            ));
        }
        ParadigmKind::QLearning => {
            s.push_str(&format!(
                "{indent}if not is-list? logos-q-values or length logos-q-values != {n_opts} [\n\
                 {indent}  set logos-q-values n-values {n_opts} [ 0.0 ]\n\
                 {indent}]\n\
                 {indent}let max-q max logos-q-values\n\
                 {indent}let old-q item logos-action-idx logos-q-values\n\
                 {indent}let new-q ((1.0 - logos-learning-rate) * old-q + logos-learning-rate * (payoff + logos-discount-gamma * max-q))\n\
                 {indent}set logos-q-values replace-item logos-action-idx logos-q-values new-q\n"
            ));
        }
        ParadigmKind::Consumat => {
            s.push_str(&format!(
                "{indent}if payoff >= 0 and payoff <= 1 [ set logos-satisfaction payoff ]\n\
                 {indent}let peers logos-peers-{breed}\n\
                 {indent}if any? peers [\n\
                 {indent}  let same count peers with [ logos-action = [logos-action] of myself ]\n\
                 {indent}  set logos-uncertainty (1.0 - (same / count peers))\n\
                 {indent}]\n"
            ));
        }
    }
}

fn generate_breed_section(breed: &str, cfg: &BreedBehavior) -> String {
    let opts = cfg.effective_options();
    let opt_names_lit = opts
        .iter()
        .map(|o| format!("\"{}\"", o.name.replace('"', "\\\"")))
        .collect::<Vec<_>>()
        .join(" ");
    let options_list = format!("(list {opt_names_lit})");
    let utils_exprs = opts
        .iter()
        .map(|o| format!("({})", o.utility))
        .collect::<Vec<_>>()
        .join(" ");
    let utilities_list = format!("(list {utils_exprs})");
    let peers_expr = cfg.topology.peers_expr(breed);
    let active = cfg.active_paradigms();
    let multi = cfg.is_multi_paradigm();
    let mixed = cfg.is_mixed();
    let own_vars = cfg.required_breed_own_vars();

    let mut s = String::new();
    s.push_str(&format!(
        "; === Breed `{breed}`: paradigm `{}`, topology `{}` ===\n\
         ; Required {breed}-own: {}\n\n",
        cfg.paradigm.as_str(),
        cfg.topology.as_str(),
        own_vars.join(" ")
    ));

    s.push_str(&format!(
        "to-report logos-peers-{breed}\n  report {peers_expr}\nend\n\n"
    ));

    if mixed {
        let mut share_names = Vec::new();
        let mut share_weights = Vec::new();
        // A mix's weights are Interface sliders, so NetLogo, BehaviorSpace and a calibration
        // can set them; they are normalized here.
        for (p, _) in cfg.mixture_weights() {
            share_names.push(format!("\"{}\"", p.as_str()));
            share_weights.push(weight_slider(breed, p));
        }
        if share_names.is_empty() {
            let eq = 1.0 / (active.len().max(1) as f64);
            for p in &active {
                share_names.push(format!("\"{}\"", p.as_str()));
                share_weights.push(format!("{eq:.6}"));
            }
        }
        s.push_str(&format!(
            "to-report logos-sample-{breed}-paradigm\n\
             \x20 let p-names (list {})\n\
             \x20 let p-weights (list {})\n\
             \x20 let total sum p-weights\n\
             \x20 if total <= 0 [ report one-of p-names ]\n\
             \x20 let probs map [ w -> w / total ] p-weights\n\
             \x20 report item (logos-sample-index probs) p-names\n\
             end\n\n\
             to-report logos-active-{breed}-paradigm\n\
             \x20 ifelse logos-{breed}-paradigm = \"heterogeneous-mix\" [\n\
             \x20   report logos-my-paradigm\n\
             \x20 ] [\n\
             \x20   report logos-{breed}-paradigm\n\
             \x20 ]\n\
             end\n\n",
            share_names.join(" "),
            share_weights.join(" ")
        ));
    } else if multi {
        // Without a mix every agent follows the chooser's paradigm.
        s.push_str(&format!(
            "to-report logos-active-{breed}-paradigm\n  report logos-{breed}-paradigm\nend\n\n"
        ));
    }

    // The `logos-init-<breed>-behavior` procedure.
    s.push_str(&format!("to logos-init-{breed}-behavior\n"));
    match cfg.topology {
        TopologyKind::SmallWorld => {
            s.push_str(&format!(
                "  logos-build-watts-strogatz {breed} logos-ws-k logos-ws-beta\n"
            ));
        }
        TopologyKind::ScaleFree => {
            s.push_str(&format!(
                "  logos-build-barabasi-albert {breed} logos-ba-m\n"
            ));
        }
        _ => {}
    }
    s.push_str(&format!("  ask {breed} [\n"));
    let n_opts = opts.len().max(1);
    let uniform_prob = 1.0 / (n_opts as f64);
    s.push_str(&format!(
        "    let options {options_list}\n    set logos-action one-of options\n    set logos-last-payoff 0\n"
    ));
    for &p in &active {
        emit_paradigm_init_lines(&mut s, p, n_opts, uniform_prob, "    ");
    }
    if mixed {
        s.push_str(&format!(
            "    ifelse logos-{breed}-paradigm = \"heterogeneous-mix\" [\n\
             \x20     set logos-my-paradigm logos-sample-{breed}-paradigm\n\
             \x20   ] [\n\
             \x20     set logos-my-paradigm logos-{breed}-paradigm\n\
             \x20   ]\n"
        ));
    }
    for d in &cfg.decisions {
        s.push_str(&format!("    logos-init-{breed}-{}\n", d.slug()));
    }
    s.push_str("  ]\nend\n\n");

    // The `logos-decide-<breed>` procedure.
    s.push_str(&format!("to logos-decide-{breed}\n"));
    s.push_str(&format!("  let options {options_list}\n"));
    if !multi {
        emit_paradigm_decide_body(
            &mut s,
            breed,
            cfg,
            cfg.paradigm,
            &opts,
            &utilities_list,
            n_opts,
            uniform_prob,
            "  ",
        );
    } else {
        s.push_str(&format!("  let active-p logos-active-{breed}-paradigm\n"));
        for &p in &active {
            s.push_str(&format!("  if active-p = \"{}\" [\n", p.as_str()));
            emit_paradigm_decide_body(
                &mut s,
                breed,
                cfg,
                p,
                &opts,
                &utilities_list,
                n_opts,
                uniform_prob,
                "    ",
            );
            s.push_str("  ]\n");
        }
    }
    s.push_str("end\n\n");

    // The `logos-observe-<breed>-outcome` procedure.
    s.push_str(&format!("to logos-observe-{breed}-outcome [ payoff ]\n"));
    s.push_str("  set logos-last-payoff payoff\n");
    if !multi {
        emit_paradigm_observe_body(&mut s, breed, cfg, cfg.paradigm, n_opts, "  ");
    } else {
        s.push_str(&format!("  let active-p logos-active-{breed}-paradigm\n"));
        for &p in &active {
            let mut body = String::new();
            emit_paradigm_observe_body(&mut body, breed, cfg, p, n_opts, "    ");
            if !body.is_empty() {
                s.push_str(&format!(
                    "  if active-p = \"{}\" [\n{body}  ]\n",
                    p.as_str()
                ));
            }
        }
        if mixed && cfg.paradigm_switch_rate.is_some() {
            s.push_str(&format!(
                "  if logos-{breed}-paradigm = \"heterogeneous-mix\" and logos-paradigm-switch-rate > 0 [\n\
                 \x20   if random-float 1.0 < logos-paradigm-switch-rate [\n\
                 \x20     let peers logos-peers-{breed}\n\
                 \x20     if any? peers [\n\
                 \x20       let best-peer max-one-of peers [ logos-last-payoff ]\n\
                 \x20       if [logos-last-payoff] of best-peer > logos-last-payoff [\n\
                 \x20         set logos-my-paradigm [logos-my-paradigm] of best-peer\n\
                 \x20       ]\n\
                 \x20     ]\n\
                 \x20   ]\n\
                 \x20 ]\n"
            ));
        }
    }
    s.push_str("end\n\n");

    // Observer diagnostic reporters.
    for opt in &opts {
        let slug = sanitize_ident(&opt.name);
        let lit = format!("\"{}\"", opt.name.replace('"', "\\\""));
        s.push_str(&format!(
            "to-report logos-{breed}-share-{slug}\n\
             \x20 if not any? {breed} [ report 0 ]\n\
             \x20 report (count {breed} with [ logos-action = {lit} ]) / (count {breed})\n\
             end\n\n"
        ));
    }

    for &p in &active {
        match p {
            ParadigmKind::RandomUtility => {
                s.push_str(&format!(
                    "to-report logos-{breed}-choice-entropy\n\
                     \x20 if not any? {breed} [ report 0 ]\n\
                     \x20 report mean [ ifelse-value is-list? logos-probs [ logos-shannon-entropy logos-probs ] [ 0 ] ] of {breed}\n\
                     end\n\n"
                ));
            }
            ParadigmKind::Satisficing => {
                s.push_str(&format!(
                    "to-report logos-{breed}-search-rate\n\
                     \x20 if not any? {breed} [ report 0 ]\n\
                     \x20 report (count {breed} with [ logos-satisficed? = false ]) / (count {breed})\n\
                     end\n\n\
                     to-report logos-{breed}-mean-aspiration\n\
                     \x20 if not any? {breed} [ report 0 ]\n\
                     \x20 report mean [ logos-aspiration ] of {breed}\n\
                     end\n\n"
                ));
            }
            ParadigmKind::ProspectTheory => {
                s.push_str(&format!(
                    "to-report logos-{breed}-loss-domain-fraction\n\
                     \x20 if not any? {breed} [ report 0 ]\n\
                     \x20 report (count {breed} with [ logos-in-loss-domain? = true ]) / (count {breed})\n\
                     end\n\n\
                     to-report logos-{breed}-mean-prospect-val\n\
                     \x20 if not any? {breed} [ report 0 ]\n\
                     \x20 report mean [ logos-prospect-val ] of {breed}\n\
                     end\n\n"
                ));
            }
            ParadigmKind::QLearning => {
                s.push_str(&format!(
                    "to-report logos-{breed}-policy-entropy\n\
                     \x20 if not any? {breed} [ report 0 ]\n\
                     \x20 let options {options_list}\n\
                     \x20 let n count {breed}\n\
                     \x20 let probs map [ opt -> (count {breed} with [ logos-action = opt ]) / n ] options\n\
                     \x20 report logos-shannon-entropy probs\n\
                     end\n\n\
                     to-report logos-{breed}-mean-max-q\n\
                     \x20 if not any? {breed} [ report 0 ]\n\
                     \x20 report mean [ ifelse-value (is-list? logos-q-values and not empty? logos-q-values) [ max logos-q-values ] [ 0 ] ] of {breed}\n\
                     end\n\n"
                ));
            }
            ParadigmKind::CulturalImitation => {
                s.push_str(&format!(
                    "to-report logos-{breed}-imitation-rate\n\
                     \x20 if not any? {breed} [ report 0 ]\n\
                     \x20 report (count {breed} with [ logos-imitated? = true ]) / (count {breed})\n\
                     end\n\n\
                     to-report logos-{breed}-action-herfindahl\n\
                     \x20 if not any? {breed} [ report 0 ]\n\
                     \x20 let options {options_list}\n\
                     \x20 let n count {breed}\n\
                     \x20 report sum map [ opt -> ((count {breed} with [ logos-action = opt ]) / n) ^ 2 ] options\n\
                     end\n\n"
                ));
            }
            ParadigmKind::Consumat => {
                for mode in [
                    "repetition",
                    "imitation",
                    "deliberation",
                    "social-comparison",
                ] {
                    s.push_str(&format!(
                        "to-report logos-{breed}-mode-{mode}\n\
                         \x20 if not any? {breed} [ report 0 ]\n\
                         \x20 report (count {breed} with [ logos-consumat-mode = \"{mode}\" ]) / (count {breed})\n\
                         end\n\n"
                    ));
                }
            }
            ParadigmKind::BoundedConfidence => {
                s.push_str(&format!(
                    "to-report logos-{breed}-opinion-mean\n\
                     \x20 if not any? {breed} [ report 0 ]\n\
                     \x20 report mean [ logos-opinion ] of {breed}\n\
                     end\n\n\
                     to-report logos-{breed}-opinion-variance\n\
                     \x20 if count {breed} < 2 [ report 0 ]\n\
                     \x20 report variance [ logos-opinion ] of {breed}\n\
                     end\n\n"
                ));
            }
            ParadigmKind::PlannedBehavior => {
                s.push_str(&format!(
                    "to-report logos-{breed}-mean-intention\n\
                     \x20 if not any? {breed} [ report 0 ]\n\
                     \x20 report mean [ logos-intention ] of {breed}\n\
                     end\n\n"
                ));
            }
        }
    }

    if multi {
        for &p in &active {
            let pname = p.as_str();
            s.push_str(&format!(
                "to-report logos-{breed}-paradigm-share-{pname}\n\
                 \x20 if not any? {breed} [ report 0 ]\n\
                 \x20 report (count {breed} with [ logos-active-{breed}-paradigm = \"{pname}\" ]) / (count {breed})\n\
                 end\n\n"
            ));
        }
    }

    for d in &cfg.decisions {
        s.push_str(&decision_section(breed, cfg, d));
    }

    s
}

/// A further decision's code: the first decision's init lines, decide and observe procedures
/// and reporters, for the decision's options, with every name of its own made distinct. The
/// paradigm the agent follows is the breed's, so the mix and the switch to a better peer's
/// paradigm stay with the first decision.
fn decision_section(breed: &str, cfg: &BreedBehavior, d: &Decision) -> String {
    let slug = d.slug();
    let mut one = cfg.clone();
    if !d.options.is_empty() {
        one.options = d.options.clone();
    }
    one.decisions = Vec::new();
    one.paradigm_switch_rate = None;
    let first = generate_breed_section(breed, &one);
    let blocks = procedure_blocks(&first);
    let reporters: Vec<String> = blocks
        .iter()
        .map(|b| b.0.clone())
        .filter(|n| {
            n.starts_with(&format!("logos-{breed}-"))
                && !n.starts_with(&format!("logos-{breed}-paradigm-share-"))
        })
        .collect();
    // The shared helpers that read an agent's choice or memory get the decision's own copies.
    let helpers: Vec<(String, String)> = procedure_blocks(CORE_HELPERS_NLS)
        .into_iter()
        .chain(procedure_blocks(CONSUMAT_NLS))
        .filter(|(n, _)| n == "logos-decide-consumat" || n == "logos-conformist-pick")
        .filter(|(n, _)| blocks.iter().any(|b| b.1.contains(n.as_str())))
        .collect();
    let mut names = decision_names(breed, &slug, &reporters);
    names.extend(
        helpers
            .iter()
            .map(|(n, _)| (n.clone(), format!("{n}-{slug}"))),
    );
    names.sort_by_key(|n| std::cmp::Reverse(n.0.len()));
    let opts = one.effective_options();
    let n_opts = opts.len().max(1);
    let options_list = format!(
        "(list {})",
        opts.iter()
            .map(|o| format!("\"{}\"", o.name.replace('"', "\\\"")))
            .collect::<Vec<_>>()
            .join(" ")
    );
    let mut init = format!(
        "to logos-init-{breed}-{slug}\n  let options {options_list}\n  set logos-action one-of options\n  set logos-last-payoff 0\n"
    );
    for &p in &one.active_paradigms() {
        emit_paradigm_init_lines(&mut init, p, n_opts, 1.0 / n_opts as f64, "  ");
    }
    init.push_str("end\n\n");
    let mut s = format!(
        "; --- Breed `{breed}`, decision `{}`: its own options and memory, the breed's paradigm ---\n\n",
        d.name
    );
    s.push_str(&rename_names(&init, &names));
    for (_, text) in &helpers {
        s.push_str(&rename_names(text, &names));
        s.push('\n');
    }
    for (name, text) in &blocks {
        let own = name == &format!("logos-decide-{breed}")
            || name == &format!("logos-observe-{breed}-outcome")
            || reporters.contains(name);
        if own {
            s.push_str(&rename_names(text, &names));
            s.push('\n');
        }
    }
    s
}

/// Ensures `code` includes the generated file (`"behavior.nls"`) in `__includes [ ... ]` and
/// declares `<breed>-own [ ... ]` (and `breed [ <breed> <singular> ]` when missing for custom
/// breeds) for all breeds in `settings`.
pub fn include_in_code(code: &str, settings: &BehaviorSettings) -> String {
    let mut out = add_nls_include(code, settings.nls_file());
    for (breed, cfg) in &settings.breeds {
        let singular = singular_for(breed, cfg.singular.as_deref());
        let names = settings.breed_own_names(breed);
        let vars: Vec<&str> = names.iter().map(String::as_str).collect();
        out = ensure_breed_and_own(&out, breed, &singular, &vars);
    }
    out
}

/// Takes out of the breeds' `-own` lists the variables `previous` settings declared and
/// `settings` no longer need (a paradigm left out of a tournament), unless the model's own code
/// uses them.
pub fn drop_unused_vars(
    code: &str,
    previous: &BehaviorSettings,
    settings: &BehaviorSettings,
) -> String {
    let mut out = code.to_owned();
    for breed in previous.breeds.keys() {
        let needed: Vec<String> = settings
            .breed_own_names(breed)
            .iter()
            .map(|v| v.to_ascii_lowercase())
            .collect();
        let gone: Vec<String> = previous
            .breed_own_names(breed)
            .into_iter()
            .filter(|v| !needed.contains(&v.to_ascii_lowercase()))
            .collect();
        out = remove_from_own(&out, breed, &gone);
    }
    out
}

/// `code` with `names` taken out of `<breed>-own [ ... ]`, except those used elsewhere in it.
pub(crate) fn remove_from_own(code: &str, breed: &str, names: &[String]) -> String {
    let own_kw = format!("{}-own", breed.to_ascii_lowercase());
    let Some((open, close)) = find_keyword_bracket(code, &own_kw) else {
        return code.to_owned();
    };
    let elsewhere = format!("{}{}", &code[..open], &code[close..]);
    let mask = code_mask(&elsewhere);
    let used = |n: &str| find_word(&elsewhere, &mask, &n.to_ascii_lowercase(), 0).is_some();
    let drop: Vec<String> = names
        .iter()
        .filter(|n| !used(n))
        .map(|n| n.to_ascii_lowercase())
        .collect();
    if drop.is_empty() {
        return code.to_owned();
    }
    // Word by word inside the brackets, keeping comments, line breaks and the other names.
    let inside = &code[open + 1..close];
    let inside_mask = code_mask(inside);
    let mut kept = String::with_capacity(inside.len());
    let mut i = 0;
    let bytes = inside.as_bytes();
    while i < inside.len() {
        if inside_mask[i] && is_name_byte(bytes[i]) {
            let start = i;
            while i < inside.len() && inside_mask[i] && is_name_byte(bytes[i]) {
                i += 1;
            }
            let word = &inside[start..i];
            if drop.contains(&word.to_ascii_lowercase()) {
                // The space after it goes too.
                if i < inside.len() && bytes[i] == b' ' {
                    i += 1;
                }
                continue;
            }
            kept.push_str(word);
        } else {
            let c = inside[i..].chars().next().expect("a character");
            kept.push(c);
            i += c.len_utf8();
        }
    }
    // A line left with nothing but its indent goes.
    let kept: String = kept
        .split_inclusive('\n')
        .filter(|l| !(l.ends_with('\n') && l.trim().is_empty() && l.len() > 1))
        .collect();
    format!("{}{kept}{}", &code[..open + 1], &code[close..])
}

/// For each byte of `code`, whether it is code rather than a comment or a string, so that a
/// `]` or a keyword inside `; [CROWDING] ...` or `"a [b]"` isn't taken for code.
pub(crate) fn code_mask(code: &str) -> Vec<bool> {
    let bytes = code.as_bytes();
    let mut mask = vec![true; bytes.len()];
    let mut i = 0;
    while i < bytes.len() {
        match bytes[i] {
            b';' => {
                while i < bytes.len() && bytes[i] != b'\n' {
                    mask[i] = false;
                    i += 1;
                }
            }
            b'"' => {
                mask[i] = false;
                i += 1;
                while i < bytes.len() && bytes[i] != b'"' && bytes[i] != b'\n' {
                    mask[i] = false;
                    if bytes[i] == b'\\' && i + 1 < bytes.len() {
                        i += 1;
                        mask[i] = false;
                    }
                    i += 1;
                }
                if i < bytes.len() {
                    mask[i] = false;
                    i += 1;
                }
            }
            _ => i += 1,
        }
    }
    mask
}

fn is_name_byte(b: u8) -> bool {
    !(b.is_ascii_whitespace() || b"[]()\";".contains(&b))
}

/// The first place at or after `from` where `kw` (any case) stands as a whole word in code.
pub(crate) fn find_word(code: &str, mask: &[bool], kw: &str, from: usize) -> Option<usize> {
    let lower = code.to_ascii_lowercase();
    let bytes = code.as_bytes();
    let mut at = from;
    while let Some(rel) = lower.get(at..)?.find(kw) {
        let pos = at + rel;
        let end = pos + kw.len();
        let starts = pos == 0 || !is_name_byte(bytes[pos - 1]);
        let ends = end >= bytes.len() || !is_name_byte(bytes[end]);
        if mask[pos] && starts && ends {
            return Some(pos);
        }
        at = pos + 1;
    }
    None
}

/// The first `[` in code at or after `from`, and its matching `]`.
fn bracket_after(code: &str, mask: &[bool], from: usize) -> Option<(usize, usize)> {
    let bytes = code.as_bytes();
    let open = (from..bytes.len()).find(|&i| mask[i] && bytes[i] == b'[')?;
    let mut depth = 0usize;
    for (i, &b) in bytes.iter().enumerate().skip(open) {
        if !mask[i] {
            continue;
        }
        match b {
            b'[' => depth += 1,
            b']' => {
                depth -= 1;
                if depth == 0 {
                    return Some((open, i));
                }
            }
            _ => {}
        }
    }
    None
}

/// The words between `open` and `close` that are code, lower case.
fn words_in(code: &str, mask: &[bool], open: usize, close: usize) -> Vec<String> {
    let kept: String = code[open + 1..close]
        .char_indices()
        .map(|(i, c)| if mask[open + 1 + i] { c } else { ' ' })
        .collect();
    kept.split(|c: char| c.is_whitespace() || c == '[' || c == ']')
        .filter(|w| !w.is_empty())
        .map(str::to_ascii_lowercase)
        .collect()
}

pub(crate) fn add_nls_include(code: &str, file: &str) -> String {
    let quoted = format!("\"{file}\"");
    let mask = code_mask(code);
    if let Some(pos) = find_word(code, &mask, "__includes", 0)
        && let Some((open, close)) = bracket_after(code, &mask, pos)
    {
        if code[open + 1..close].contains(&quoted) {
            return code.to_owned();
        }
        let mut res = String::with_capacity(code.len() + quoted.len() + 2);
        res.push_str(&code[..close]);
        let inside = code[open + 1..close].trim_end();
        if !inside.is_empty() && !code[..close].ends_with(' ') {
            res.push(' ');
        }
        res.push_str(&quoted);
        res.push(' ');
        res.push_str(&code[close..]);
        return res;
    }
    if code.trim().is_empty() {
        format!("__includes [ {quoted} ]\n")
    } else {
        format!("__includes [ {quoted} ]\n\n{code}")
    }
}

pub fn ensure_breed_and_own(
    code: &str,
    breed: &str,
    singular: &str,
    vars: &[&str],
) -> String {
    let mut current = code.to_owned();
    let lower_breed = breed.to_ascii_lowercase();
    let is_builtin = matches!(lower_breed.as_str(), "turtles" | "patches" | "links");

    if !is_builtin && !has_breed_declaration(&current, &lower_breed) {
        let decl = format!("breed [ {breed} {singular} ]\n");
        current = insert_after_header(&current, &decl);
    }

    let own_kw = format!("{lower_breed}-own");
    if let Some((open, close)) = find_keyword_bracket(&current, &own_kw) {
        let existing_slice = &current[open + 1..close];
        let existing_words = words_in(&current, &code_mask(&current), open, close);
        let missing: Vec<&str> = vars
            .iter()
            .copied()
            .filter(|v| !existing_words.contains(&v.to_ascii_lowercase()))
            .collect();
        if !missing.is_empty() {
            let mut next = String::with_capacity(current.len() + 64);
            let line_start = current[..close].rfind('\n').map_or(0, |i| i + 1);
            if current[line_start..close].trim().is_empty() && line_start > open {
                // `]` on a line of its own: the new variables get their own line, indented like
                // the previous variable.
                let prev_start = current[..line_start - 1].rfind('\n').map_or(0, |i| i + 1);
                let prev = &current[prev_start..line_start];
                let indent: String = prev
                    .chars()
                    .take_while(|c| *c == ' ' || *c == '\t')
                    .collect();
                let indent = if indent.is_empty() {
                    "  ".to_owned()
                } else {
                    indent
                };
                next.push_str(&current[..line_start]);
                next.push_str(&format!("{indent}{}\n", missing.join(" ")));
                next.push_str(&current[line_start..]);
            } else {
                next.push_str(&current[..close]);
                if !existing_slice.ends_with(' ') && !existing_slice.ends_with('\n') {
                    next.push(' ');
                }
                next.push_str(&missing.join(" "));
                next.push(' ');
                next.push_str(&current[close..]);
            }
            current = next;
        }
    } else {
        let own_decl = format!("{breed}-own [ {} ]\n", vars.join(" "));
        current = insert_after_breeds(&current, &own_decl);
    }

    current
}

fn has_breed_declaration(code: &str, lower_breed: &str) -> bool {
    for line in code.lines() {
        let clean = line
            .split(';')
            .next()
            .unwrap_or("")
            .trim()
            .to_ascii_lowercase();
        if clean.starts_with("breed") {
            let tokens: Vec<&str> = clean
                .split(|c: char| c.is_whitespace() || c == '[' || c == ']')
                .filter(|t| !t.is_empty())
                .collect();
            if tokens.first() == Some(&"breed") && tokens.get(1) == Some(&lower_breed) {
                return true;
            }
        }
    }
    false
}

fn find_keyword_bracket(code: &str, kw_lower: &str) -> Option<(usize, usize)> {
    let mask = code_mask(code);
    let pos = find_word(code, &mask, kw_lower, 0)?;
    bracket_after(code, &mask, pos)
}

fn insert_after_header(code: &str, decl: &str) -> String {
    let mask = code_mask(code);
    if let Some(pos) = find_word(code, &mask, "__includes", 0)
        && let Some((_, close)) = bracket_after(code, &mask, pos)
    {
        let idx = close + 1;
        let after_nl = code[idx..].find('\n').map_or(code.len(), |n| idx + n + 1);
        let mut out = String::with_capacity(code.len() + decl.len() + 2);
        out.push_str(&code[..after_nl]);
        if after_nl == code.len() && !code.ends_with('\n') {
            out.push('\n');
        }
        out.push_str(decl);
        out.push_str(&code[after_nl..]);
        return out;
    }
    format!("{decl}{code}")
}

fn insert_after_breeds(code: &str, decl: &str) -> String {
    let mask = code_mask(code);
    let mut last_header_end = 0;
    let mut offset = 0;
    for line in code.lines() {
        let clean = line
            .split(';')
            .next()
            .unwrap_or("")
            .trim()
            .to_ascii_lowercase();
        if (clean.starts_with("__includes")
            || clean.starts_with("extensions")
            || clean.starts_with("breed")
            || clean.starts_with("globals")
            || clean.contains("-own"))
            && let Some((_, close)) = bracket_after(code, &mask, offset)
        {
            let close_abs = close + 1;
            let line_end = code[close_abs..]
                .find('\n')
                .map_or(code.len(), |n| close_abs + n + 1);
            if line_end > last_header_end {
                last_header_end = line_end;
            }
        }
        offset += line.len() + 1;
    }
    if last_header_end > 0 && last_header_end <= code.len() {
        let mut out = String::with_capacity(code.len() + decl.len() + 2);
        out.push_str(&code[..last_header_end]);
        out.push_str(decl);
        out.push_str(&code[last_header_end..]);
        out
    } else {
        format!("{decl}\n{code}")
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, JsonSchema)]
pub struct AddedFile {
    pub name: String,
    pub wrote: bool,
}

/// `nls` with the locals, inputs and task arguments renamed that clash with names in the model
/// in `dir` that includes `nls_name` (the first, by file name; none if no model does):
/// [`names::avoid_local_clashes`]. NetLogo refuses such a name, so the model would not compile.
pub(crate) fn nls_for_folder(dir: &Path, nls_name: &str, nls: String) -> String {
    let Ok(entries) = std::fs::read_dir(dir) else {
        return nls;
    };
    let mut files: Vec<PathBuf> = entries
        .flatten()
        .map(|e| e.path())
        .filter(|p| p.extension().is_some_and(|x| x == "nlogox"))
        .collect();
    files.sort();
    for file in files {
        let Ok(text) = std::fs::read_to_string(&file) else {
            continue;
        };
        let Ok(model) = Nlogox::parse(text) else {
            continue;
        };
        let Ok(code) = model.code() else { continue };
        let includes = logos_syntax::structure_of([code.as_str()]).includes;
        if !includes.iter().any(|i| i.eq_ignore_ascii_case(nls_name)) {
            continue;
        }
        let others: Vec<String> = includes
            .iter()
            .filter(|i| !i.eq_ignore_ascii_case(nls_name))
            .filter_map(|i| std::fs::read_to_string(dir.join(i)).ok())
            .collect();
        let widgets: Vec<String> = model
            .typed_widgets()
            .iter()
            .filter_map(|w| w.data.variable().map(str::to_owned))
            .collect();
        return names::avoid_local_clashes(&nls, &code, &others, &widgets).0;
    }
    nls
}

/// Writes `behavior.toml` and `behavior.nls` (for a model not renamed yet, `logos-behavior.toml`
/// and `logos-behavior.nls`) into `dir`, updating `logos.toml` if the folder is a Logos project.
pub fn write_files(
    dir: &Path,
    settings: &BehaviorSettings,
    overwrite_settings: bool,
) -> Result<Vec<AddedFile>, BehaviorError> {
    let mut out = Vec::new();
    let (settings_name, nls_name) = (settings.settings_file(), settings.nls_file());
    let settings_path = dir.join(settings_name);
    let wrote_settings = if overwrite_settings || !settings_path.is_file() {
        settings.save(dir)?;
        true
    } else {
        false
    };
    out.push(AddedFile {
        name: settings_name.into(),
        wrote: wrote_settings,
    });

    let effective = if wrote_settings {
        settings.clone()
    } else {
        BehaviorSettings::load_file(dir, settings.legacy)?.unwrap_or_else(|| settings.clone())
    };
    let nls_path = dir.join(nls_name);
    let nls_tmp = nls_path.with_extension("logos-tmp");
    std::fs::write(&nls_tmp, nls_for_folder(dir, nls_name, generate_nls(&effective)))
        .and_then(|_| std::fs::rename(&nls_tmp, &nls_path))
        .map_err(|e| BehaviorError::Write(nls_path.display().to_string(), e))?;
    out.push(AddedFile {
        name: nls_name.into(),
        wrote: true,
    });

    if dir.join(logos_project::PROJECT_FILE).is_file()
        && let Ok(mut proj) = Project::open(dir)
    {
        let mut cfg_file = FileEntry::new(settings_name, Role::Config);
        cfg_file.description = Some("Module Library behavior settings".into());
        let _ = proj.set_file(&cfg_file);

        let mut nls_file = FileEntry::new(nls_name, Role::Code);
        nls_file.language = Some("netlogo".into());
        nls_file.description = Some("Generated NetLogo 7.0.4 behavioral procedures".into());
        let _ = proj.set_file(&nls_file);
        let _ = proj.save();
    }

    Ok(out)
}

/// Ensures `<model>.nlogox` contains `__includes [ "behavior.nls" ]`, `<breed>-own`
/// declarations, and (when `add_widgets` is true) Interface sliders for required parameters and
/// choosers for `<breed>-paradigm` on multi-paradigm breeds.
pub fn apply_to_nlogox(
    model: &mut Nlogox,
    settings: &BehaviorSettings,
    add_widgets: bool,
) -> Result<Vec<String>, String> {
    apply_to_nlogox_from(model, None, settings, add_widgets)
}

/// [`apply_to_nlogox`] for a model whose settings were `previous`: the variables, sliders and
/// choosers those needed and `settings` don't are taken out, unless the model's own code uses
/// them (only what the paradigms in use need is declared).
pub fn apply_to_nlogox_from(
    model: &mut Nlogox,
    previous: Option<&BehaviorSettings>,
    settings: &BehaviorSettings,
    add_widgets: bool,
) -> Result<Vec<String>, String> {
    let before_code = model.code().map_err(|e| e.to_string())?;
    let mut after_code = include_in_code(&before_code, settings);
    if let Some(prev) = previous.filter(|p| p.legacy == settings.legacy) {
        after_code = drop_unused_vars(&after_code, prev, settings);
        // The widgets of what is no longer used, where nothing in the code reads them.
        let needed: Vec<String> = widget_names(settings)
            .iter()
            .map(|n| n.to_ascii_lowercase())
            .collect();
        let mask = code_mask(&after_code);
        for gone in widget_names(prev) {
            let lower = gone.to_ascii_lowercase();
            if needed.contains(&lower) || find_word(&after_code, &mask, &lower, 0).is_some() {
                continue;
            }
            let at = model.typed_widgets().iter().position(|w| {
                w.data
                    .variable()
                    .is_some_and(|v| v.eq_ignore_ascii_case(&gone))
            });
            if let Some(i) = at {
                model.delete_widget(i).map_err(|e| e.to_string())?;
            }
        }
    }
    if after_code != before_code {
        model.set_code(&after_code).map_err(|e| e.to_string())?;
    }

    let mut added_widgets = Vec::new();
    if !add_widgets {
        return Ok(added_widgets);
    }

    let existing_widgets = model.typed_widgets();
    let mut existing_vars: Vec<String> = existing_widgets
        .iter()
        .filter_map(|w| w.data.variable().map(str::to_ascii_lowercase))
        .collect();
    // New widgets go in a column of their own to the right of the existing ones, from the top,
    // where the user sees them.
    let base_x = existing_widgets
        .iter()
        .map(|w| w.x + w.width + 12)
        .max()
        .unwrap_or(10);
    let mut next_y = 10;

    // Add or update the paradigm chooser for any multi-paradigm breed.
    for (breed, cfg) in &settings.breeds {
        if !cfg.is_multi_paradigm() {
            continue;
        }
        let var_name = settings.chooser(breed);
        let choices = cfg.paradigm_chooser_choices();
        let existing_idx = existing_widgets.iter().position(|w| {
            w.data
                .variable()
                .is_some_and(|v| v.eq_ignore_ascii_case(&var_name))
        });
        let idx = if let Some(i) = existing_idx {
            i
        } else {
            let xml = logos_nlogox::widgets::new_widget_xml("chooser", base_x, next_y, &var_name)
                .ok_or_else(|| "cannot create chooser xml".to_owned())?;
            let i = model.add_widget(&xml).map_err(|e| e.to_string())?;
            next_y += 60;
            existing_vars.push(var_name.to_ascii_lowercase());
            added_widgets.push(var_name.clone());
            i
        };
        set_chooser_choices(model, idx, &choices, 0).map_err(|e| e.to_string())?;
    }

    // Add missing global parameter sliders; a mix's weights under a note that names them.
    let map = settings.name_map();
    let weights: Vec<String> = settings
        .breeds
        .iter()
        .flat_map(|(b, cfg)| {
            cfg.mixture_weights()
                .into_iter()
                .map(move |(p, _)| weight_slider(b, p))
        })
        .map(|w| map.name(&w))
        .collect();
    let mut noted = false;
    for spec in settings.required_sliders() {
        if existing_vars.contains(&spec.name.to_ascii_lowercase()) {
            continue;
        }
        if !noted && weights.contains(&spec.name) {
            noted = true;
            let text = "Behavior: the heterogeneous mix's weights (normalized when agents draw their paradigm)";
            let xml = logos_nlogox::widgets::new_widget_xml("note", base_x, next_y, text)
                .ok_or_else(|| "cannot create note xml".to_owned())?;
            let idx = model.add_widget(&xml).map_err(|e| e.to_string())?;
            model
                .set_widget_attribute(idx, "width", "170")
                .map_err(|e| e.to_string())?;
            model
                .set_widget_attribute(idx, "height", "45")
                .map_err(|e| e.to_string())?;
            next_y += 50;
        }
        let xml = logos_nlogox::widgets::new_widget_xml("slider", base_x, next_y, &spec.name)
            .ok_or_else(|| "cannot create slider xml".to_owned())?;
        let idx = model.add_widget(&xml).map_err(|e| e.to_string())?;
        model
            .set_widget_attribute(idx, "min", &spec.min.to_string())
            .map_err(|e| e.to_string())?;
        model
            .set_widget_attribute(idx, "max", &spec.max.to_string())
            .map_err(|e| e.to_string())?;
        model
            .set_widget_attribute(idx, "default", &spec.default.to_string())
            .map_err(|e| e.to_string())?;
        model
            .set_widget_attribute(idx, "step", &spec.step.to_string())
            .map_err(|e| e.to_string())?;
        next_y += 55;
        existing_vars.push(spec.name.to_ascii_lowercase());
        added_widgets.push(spec.name);
    }

    Ok(added_widgets)
}

/// The Interface slider that holds a heterogeneous mix's weight of paradigm `p` for `breed`,
/// as the generator writes it (before [`BehaviorSettings::name_map`]).
pub fn weight_slider(breed: &str, p: ParadigmKind) -> String {
    format!("logos-{breed}-weight-{}", p.as_str())
}

/// The Interface widgets the settings add: the sliders and the paradigm choosers.
fn widget_names(settings: &BehaviorSettings) -> Vec<String> {
    let mut out: Vec<String> = settings
        .required_sliders()
        .into_iter()
        .map(|s| s.name)
        .collect();
    for (breed, cfg) in &settings.breeds {
        if cfg.is_multi_paradigm() {
            out.push(settings.chooser(breed));
        }
    }
    out
}

pub(crate) fn set_chooser_choices(
    n: &mut Nlogox,
    index: usize,
    choices: &[String],
    current: usize,
) -> Result<(), logos_nlogox::WidgetEditError> {
    let path = n
        .widget_path(index)
        .ok_or(logos_nlogox::WidgetEditError::NoSuchWidget(index))?;
    let count = n
        .widgets()
        .get(index)
        .map(|w| w.elements().count())
        .unwrap_or(0);
    for i in (0..count).rev() {
        let mut child_path = path.clone();
        child_path.push(i);
        n.remove_element(&child_path)?;
    }
    for c in choices {
        let trimmed = c.trim();
        let inner = trimmed
            .strip_prefix('"')
            .and_then(|s| s.strip_suffix('"'))
            .unwrap_or(trimmed);
        let escaped = logos_nlogox::text::encode_attribute(inner, b'"');
        let xml = format!("<choice type=\"string\" value=\"{escaped}\"/>");
        n.insert_element(&path, None, &xml)?;
    }
    let cur = if choices.is_empty() {
        0
    } else {
        current.min(choices.len() - 1)
    };
    n.set_attribute(&path, "current", &cur.to_string())?;
    Ok(())
}

/// Inspects where a model's code calls the 3-stage behavioral lifecycle procedures.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct BehaviorWiring {
    pub init_in: Vec<String>,
    pub decide_in: Vec<String>,
    pub observe_in: Vec<String>,
    pub has_setup: bool,
    pub has_go: bool,
}

pub fn wiring(code: &str, settings: &BehaviorSettings) -> BehaviorWiring {
    let mut w = BehaviorWiring {
        init_in: Vec::new(),
        decide_in: Vec::new(),
        observe_in: Vec::new(),
        has_setup: false,
        has_go: false,
    };
    let map = settings.name_map();
    let named = |f: &dyn Fn(&str) -> String| -> Vec<String> {
        settings
            .breeds
            .keys()
            .map(|b| map.name(&f(&b.to_ascii_lowercase())).to_ascii_lowercase())
            .collect()
    };
    let inits = named(&|b| format!("logos-init-{b}-behavior"));
    let decides = named(&|b| format!("logos-decide-{b}"));
    let observes = named(&|b| format!("logos-observe-{b}-outcome"));

    for p in logos_syntax::parse(code).source_file().procedures() {
        let Some(name_tok) = p.name() else { continue };
        let name = name_tok.text().to_ascii_lowercase();
        w.has_setup |= name == "setup";
        w.has_go |= name == "go";
        let body = &code[p.span()];
        let words: Vec<String> = body
            .lines()
            .map(|l| l.split(';').next().unwrap_or(""))
            .flat_map(|l| l.split(|c: char| c.is_whitespace() || "[]()\"".contains(c)))
            .filter(|t| !t.is_empty())
            .map(str::to_ascii_lowercase)
            .skip(2)
            .collect();
        if words.iter().any(|tok| inits.contains(tok)) {
            w.init_in.push(name.clone());
        }
        if words.iter().any(|tok| decides.contains(tok)) {
            w.decide_in.push(name.clone());
        }
        if words.iter().any(|tok| observes.contains(tok)) {
            w.observe_in.push(name);
        }
    }
    w
}

/// The analyses suited to the project's decision rules, with the breed in each
/// reason, for the experiment editor and notebooks to suggest.
pub fn recommendations(settings: &BehaviorSettings) -> Vec<Json> {
    let mut out: Vec<Json> = Vec::new();
    for (breed, cfg) in &settings.breeds {
        let opts = cfg.effective_options();
        for p in cfg.active_paradigms() {
            for mut a in p.recommended_analyses(breed, &opts) {
                let reason = a["reason"].as_str().unwrap_or("").to_owned();
                let short = p
                    .label()
                    .split([',', '('])
                    .next()
                    .unwrap_or("")
                    .trim()
                    .to_owned();
                a["reason"] = json!(format!("{breed} use {}. {reason}", short.to_lowercase()));
                if cfg.is_multi_paradigm() {
                    scope_json(&mut a, breed);
                }
                settings.name_map().apply_json(&mut a);
                if !out.iter().any(|o| {
                    o["kind"] == a["kind"]
                        && o["bindings"] == a["bindings"]
                        && o["metrics"] == a["metrics"]
                }) {
                    out.push(a);
                }
            }
        }
    }
    out
}

/// Keeps an analysis of a breed whose decision rule is a chooser (`logos-<breed>-paradigm`) to
/// the runs that mean something for it: those of the one paradigm that reports all its metrics
/// (the other paradigms leave them at their defaults), or, for metrics no one paradigm owns
/// (the option shares), one line per paradigm where the template can split. An analysis that
/// already says which runs (`where_param` or `group_param`) is left alone.
pub fn scope_to_paradigm(item: &mut crate::notebook::AnalysisItem, breed: &str) {
    let set = |k: &str| item.bindings.get(k).is_some_and(|v| !v.trim().is_empty());
    if item.kind == "paradigm_tournament_comparison" || set("where_param") || set("group_param") {
        return;
    }
    let names = item.metric_names();
    if names.is_empty() {
        return;
    }
    // The names from before the rename (`logos-<breed>-...`) or the new ones.
    let legacy = names
        .iter()
        .any(|m| m.starts_with(crate::names::LEGACY_PREFIX));
    let named = |n: String| if legacy { n } else { plain_name(&n) };
    let mut owners: Vec<ParadigmKind> = Vec::new();
    for &p in ParadigmKind::all() {
        let own: Vec<String> = p
            .observer_reporters(breed, &[])
            .into_iter()
            .map(named)
            .collect();
        if names.iter().any(|m| own.iter().any(|r| r == m)) {
            owners.push(p);
        }
    }
    let chooser = named(format!("logos-{breed}-paradigm"));
    let breed_prefix = named(format!("logos-{breed}-"));
    let breed_only = names.iter().all(|m| m.starts_with(&breed_prefix));
    match owners.as_slice() {
        [p] => {
            item.bindings.insert("where_param".into(), chooser);
            item.bindings
                .insert("where_value".into(), p.as_str().into());
        }
        _ if breed_only && crate::notebook::SPLIT_KINDS.contains(&item.kind.as_str()) => {
            item.bindings.insert("group_param".into(), chooser);
        }
        _ => {}
    }
}

/// [`scope_to_paradigm`] for an analysis already saved without it, when the experiment sweeps
/// a breed's paradigm chooser.
pub fn scope_saved_analysis(
    item: &crate::notebook::AnalysisItem,
    variables: &[String],
) -> crate::notebook::AnalysisItem {
    let mut item = item.clone();
    let breed = variables.iter().find_map(|v| {
        v.strip_prefix(names::LEGACY_PREFIX)
            .unwrap_or(v)
            .strip_suffix("-paradigm")
            .filter(|b| !b.is_empty())
    });
    if let Some(breed) = breed {
        scope_to_paradigm(&mut item, breed);
    }
    item
}

/// [`scope_to_paradigm`] for an analysis in its JSON form (a recommendation).
fn scope_json(a: &mut Json, breed: &str) {
    if let Ok(mut item) = serde_json::from_value::<crate::notebook::AnalysisItem>(a.clone()) {
        scope_to_paradigm(&mut item, breed);
        a["bindings"] = json!(item.bindings);
    }
}

// ============================================================================
// Capabilities (`behavior.list_paradigms`, `behavior.read`, `behavior.apply`, `behavior.tournament`)
// ============================================================================

pub(crate) fn entries() -> Vec<Entry> {
    vec![
        entry::<BehaviorListParadigms>(),
        entry::<BehaviorRead>(),
        entry::<BehaviorApply>(),
        entry::<BehaviorTournament>(),
        entry::<BehaviorRename>(),
    ]
}

pub(crate) fn load_model(
    cx: &Context,
    model: Option<&str>,
) -> Result<(PathBuf, Nlogox), CallError> {
    let path = cx.model(model)?;
    let text = cx
        .host
        .text(&path)
        .ok_or_else(|| CallError::not_found(format!("no file {}", path.display())))?;
    let n =
        Nlogox::parse(text).map_err(|e| CallError::failed(format!("{}: {e}", path.display())))?;
    Ok((path, n))
}

#[derive(Debug, Clone, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct ParadigmDescriptor {
    pub kind: ParadigmKind,
    pub id: String,
    pub label: String,
    pub reference: String,
    pub description: String,
    pub breed_own_vars: Vec<String>,
    pub sliders: Vec<SliderSpec>,
    pub default_reporters: Vec<String>,
    pub recommended_analyses: Vec<Json>,
}

#[derive(Debug, Clone, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct TopologyDescriptor {
    pub kind: TopologyKind,
    pub id: String,
    pub label: String,
    pub description: String,
    pub sliders: Vec<SliderSpec>,
    pub example_peers_expr: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct ParadigmCatalog {
    pub paradigms: Vec<ParadigmDescriptor>,
    pub topologies: Vec<TopologyDescriptor>,
}

/// Sliders by their new names, for the catalog.
fn plain_sliders(sliders: Vec<SliderSpec>) -> Vec<SliderSpec> {
    sliders
        .into_iter()
        .map(|mut s| {
            s.name = plain_name(&s.name);
            s
        })
        .collect()
}

/// `text`'s names from before the rename renamed by [`plain_name`].
fn plain_map(text: &str) -> String {
    NameMap::from_pairs(
        names::legacy_names(text)
            .into_iter()
            .map(|n| (n.clone(), plain_name(&n))),
    )
    .apply(text)
}

fn plain_json(v: &mut Json) {
    match v {
        Json::String(s) => *s = plain_map(s),
        Json::Array(a) => a.iter_mut().for_each(plain_json),
        Json::Object(o) => o.values_mut().for_each(plain_json),
        _ => {}
    }
}

pub fn catalog() -> ParadigmCatalog {
    let default_opts = vec![
        ActionOption::new("cooperate", "1.0"),
        ActionOption::new("defect", "0.5"),
    ];
    let paradigms = ParadigmKind::all()
        .iter()
        .map(|&p| ParadigmDescriptor {
            kind: p,
            id: p.as_str().into(),
            label: p.label().into(),
            reference: p.reference().into(),
            description: p.description().into(),
            breed_own_vars: p.breed_own_vars().iter().map(|s| plain_name(s)).collect(),
            sliders: plain_sliders(p.global_sliders()),
            default_reporters: p
                .observer_reporters("<breed>", &default_opts)
                .iter()
                .map(|r| plain_name(r))
                .collect(),
            recommended_analyses: p
                .recommended_analyses("<breed>", &default_opts)
                .into_iter()
                .map(|mut a| {
                    plain_json(&mut a);
                    a
                })
                .collect(),
        })
        .collect();
    let topologies = TopologyKind::all()
        .iter()
        .map(|&t| TopologyDescriptor {
            kind: t,
            id: t.as_str().into(),
            label: t.label().into(),
            description: t.description().into(),
            sliders: plain_sliders(t.global_sliders()),
            example_peers_expr: plain_map(&t.peers_expr("turtles")),
        })
        .collect();
    ParadigmCatalog {
        paradigms,
        topologies,
    }
}

#[derive(Debug, Default, Deserialize, JsonSchema)]
#[serde(default, deny_unknown_fields)]
pub struct EmptyParams {}

pub struct BehaviorListParadigms;

impl Capability for BehaviorListParadigms {
    const NAME: &'static str = "behavior.list_paradigms";
    const DESCRIPTION: &'static str =
        "List the 8 behavioral decision models and 5 interaction topologies (Part B).";
    const CATEGORIES: &'static [Category] = &[Category::Read];
    type Params = EmptyParams;
    type Output = ParadigmCatalog;

    fn call(_cx: &Context, _params: Self::Params) -> Result<Self::Output, CallError> {
        Ok(catalog())
    }
}

#[derive(Debug, Default, Deserialize, JsonSchema)]
#[serde(default, deny_unknown_fields)]
pub struct ModelParam {
    pub model: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct BehaviorState {
    pub present: bool,
    pub included: bool,
    pub settings: BehaviorSettings,
    pub wiring: BehaviorWiring,
    pub required_sliders: Vec<SliderSpec>,
    pub observer_reporters: Vec<String>,
    /// Whether the model still has the library's names from before the rename (`logos-...`), which
    /// Model > Agent behavior... offers to rename ([`plan_rename`]).
    pub legacy: bool,
    /// The libraries whose names from before the rename the model still has ("behavior", "ecology"),
    /// which [`plan_rename`] renames together.
    pub renamable: Vec<String>,
    /// The settings file and the generated code's file.
    pub files: [String; 2],
    /// Each configured breed's procedures and chooser, by the names the model uses.
    pub names: BTreeMap<String, BreedNames>,
    /// The variable that numbers a tournament's replicates.
    pub replicate: String,
}

/// The names the model calls a breed's decision by.
#[derive(Debug, Clone, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct BreedNames {
    pub init: String,
    pub decide: String,
    pub observe: String,
    /// The paradigm chooser.
    pub paradigm: String,
    /// The agent variable that holds the choice.
    pub action: String,
}

impl BehaviorSettings {
    /// The names the model calls `breed`'s decision by.
    pub fn breed_names(&self, breed: &str) -> BreedNames {
        let map = self.name_map();
        BreedNames {
            init: map.name(&format!("logos-init-{breed}-behavior")),
            decide: map.name(&format!("logos-decide-{breed}")),
            observe: map.name(&format!("logos-observe-{breed}-outcome")),
            paradigm: map.name(&format!("logos-{breed}-paradigm")),
            action: map.name("logos-action"),
        }
    }
}

pub fn read_state(model_path: &Path, model_text: &str) -> Result<BehaviorState, CallError> {
    let dir = model_path.parent().unwrap_or(Path::new("."));
    let n = Nlogox::parse(model_text).map_err(|e| CallError::failed(e.to_string()))?;
    let code = n.code().map_err(|e| CallError::failed(e.to_string()))?;
    let loaded =
        BehaviorSettings::load_for(dir, &code).map_err(|e| CallError::failed(e.to_string()))?;
    let present = loaded.is_some();
    let mut settings = loaded.unwrap_or_default();
    settings.legacy = uses_legacy_names(&code);
    let renamable: Vec<String> = [
        (uses_legacy_names(&code), "behavior"),
        (crate::ecology::uses_legacy_names(&code), "ecology"),
    ]
    .into_iter()
    .filter(|(on, _)| *on)
    .map(|(_, l)| l.to_owned())
    .collect();
    let included = code.contains(&format!("\"{}\"", settings.nls_file()));
    let w = wiring(&code, &settings);
    let required_sliders = settings.required_sliders();
    let observer_reporters = settings.observer_reporters();
    let names = settings
        .breeds
        .keys()
        .map(|b| (b.clone(), settings.breed_names(b)))
        .collect();
    Ok(BehaviorState {
        present,
        included,
        legacy: settings.legacy,
        renamable,
        files: [
            settings.settings_file().to_owned(),
            settings.nls_file().to_owned(),
        ],
        names,
        replicate: settings.replicate_variable(),
        settings,
        wiring: w,
        required_sliders,
        observer_reporters,
    })
}

pub struct BehaviorRead;

impl Capability for BehaviorRead {
    const NAME: &'static str = "behavior.read";
    const DESCRIPTION: &'static str =
        "Read the project's behavior module settings (behavior.toml) and model wiring.";
    const CATEGORIES: &'static [Category] = &[Category::Read];
    type Params = ModelParam;
    type Output = BehaviorState;

    fn call(cx: &Context, params: Self::Params) -> Result<Self::Output, CallError> {
        let (path, n) = load_model(cx, params.model.as_deref())?;
        read_state(&path, n.text())
    }
}

#[derive(Debug, Clone, Deserialize, JsonSchema)]
#[serde(default, deny_unknown_fields)]
pub struct BehaviorApplyParams {
    pub model: Option<String>,
    /// Target breed to configure (used when `settings` is omitted or to upsert a single breed).
    pub breed: Option<String>,
    /// Single-breed behavior configuration to upsert into `logos-behavior.toml`.
    pub config: Option<BreedBehavior>,
    /// Full `BehaviorSettings` table (when replacing or configuring multiple breeds at once).
    pub settings: Option<BehaviorSettings>,
    /// Whether to automatically create missing Interface sliders and paradigm choosers.
    pub add_widgets: bool,
}

impl Default for BehaviorApplyParams {
    fn default() -> Self {
        Self {
            model: None,
            breed: None,
            config: None,
            settings: None,
            add_widgets: true,
        }
    }
}

#[derive(Debug, Clone, Serialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct BehaviorApplyOutput {
    pub files: Vec<AddedFile>,
    pub added_widgets: Vec<String>,
    pub observer_reporters: Vec<String>,
    pub state: BehaviorState,
    pub change: Change,
    pub summary: String,
}

/// The settings the model has on disk, if any: those its include says.
pub fn saved_settings(dir: &Path, model: &Nlogox) -> Result<Option<BehaviorSettings>, CallError> {
    let code = model.code().map_err(|e| CallError::failed(e.to_string()))?;
    BehaviorSettings::load_for(dir, &code).map_err(|e| CallError::failed(e.to_string()))
}

/// Readies `settings` for `model`: the names it had from before the rename or the new ones (as its
/// include says), the overrides saved before, and the new names checked against the model's
/// own ([`BehaviorSettings::resolve_names`]).
pub fn prepare(settings: &mut BehaviorSettings, dir: &Path, model: &Nlogox) -> Result<(), String> {
    let code = model.code().map_err(|e| e.to_string())?;
    settings.legacy = uses_legacy_names(&code);
    if let Ok(Some(saved)) = BehaviorSettings::load_for(dir, &code) {
        for (k, v) in saved.names {
            settings.names.entry(k).or_insert(v);
        }
    }
    let others: Vec<String> = logos_syntax::structure_of([code.as_str()])
        .includes
        .iter()
        .filter(|i| !i.eq_ignore_ascii_case(NLS_FILE) && !i.eq_ignore_ascii_case(LEGACY_NLS_FILE))
        .filter_map(|i| std::fs::read_to_string(dir.join(i)).ok())
        .collect();
    settings.resolve_names(model, &others)
}

fn resolve_apply_settings(
    dir: &Path,
    model: &Nlogox,
    params: &BehaviorApplyParams,
) -> Result<BehaviorSettings, CallError> {
    let mut settings = match &params.settings {
        Some(s) => s.clone(),
        None => saved_settings(dir, model)?.unwrap_or_default(),
    };
    if let Some(breed) = &params.breed {
        let b = breed.trim();
        if b.is_empty() {
            return Err(CallError::new(
                ErrorKind::InvalidParams,
                "breed name must not be empty",
            ));
        }
        let cfg = params.config.clone().unwrap_or_default();
        settings.breeds.insert(b.to_owned(), cfg);
    } else if settings.breeds.is_empty() {
        let cfg = params.config.clone().unwrap_or_default();
        settings.breeds.insert("turtles".into(), cfg);
    }
    prepare(&mut settings, dir, model).map_err(|e| CallError::new(ErrorKind::InvalidParams, e))?;
    Ok(settings)
}

pub struct BehaviorApply;

impl Capability for BehaviorApply {
    const NAME: &'static str = "behavior.apply";
    const DESCRIPTION: &'static str = "Apply behavior module settings: write behavior.toml & behavior.nls and wire <model>.nlogox.";
    const CATEGORIES: &'static [Category] = &[Category::Edit];
    type Params = BehaviorApplyParams;
    type Output = BehaviorApplyOutput;

    fn summary(params: &Self::Params) -> String {
        if let Some(breed) = &params.breed {
            let p = params
                .config
                .as_ref()
                .map(|c| c.paradigm.as_str())
                .unwrap_or("random-utility");
            format!("Apply {p} behavior to {breed}")
        } else {
            "Apply behavior module settings".into()
        }
    }

    fn preview(cx: &Context, params: &Self::Params) -> Result<Preview, CallError> {
        let (path, mut n) = load_model(cx, params.model.as_deref())?;
        let dir = path.parent().unwrap_or(Path::new("."));
        let settings = resolve_apply_settings(dir, &n, params)?;
        let previous = saved_settings(dir, &n)?;
        let before = n.text().to_owned();
        apply_to_nlogox_from(&mut n, previous.as_ref(), &settings, params.add_widgets)
            .map_err(CallError::failed)?;
        let summary = Self::summary(params);
        let change = Change::between(&path, summary.clone(), &before, n.text());
        Ok(Preview {
            summary,
            change: Some(change),
        })
    }

    fn call(cx: &Context, params: Self::Params) -> Result<Self::Output, CallError> {
        let (path, current) = load_model(cx, params.model.as_deref())?;
        let dir = path
            .parent()
            .ok_or_else(|| CallError::failed("model path has no parent folder"))?;
        let settings = resolve_apply_settings(dir, &current, &params)?;
        let previous = saved_settings(dir, &current)?;
        let summary = Self::summary(&params);
        let mut added_widgets = Vec::new();
        let actor = cx.session.actor.label();
        let (before, after) = cx.host.edit_model(&path, &actor, &mut |n| {
            added_widgets =
                apply_to_nlogox_from(n, previous.as_ref(), &settings, params.add_widgets)
                    .map_err(CallError::failed)?;
            Ok(summary.clone())
        })?;
        let change = Change::between(&path, summary.clone(), &before, &after);
        let files =
            write_files(dir, &settings, true).map_err(|e| CallError::failed(e.to_string()))?;
        let state = read_state(&path, &after)?;
        let observer_reporters = state.observer_reporters.clone();
        Ok(BehaviorApplyOutput {
            files,
            added_widgets,
            observer_reporters,
            state,
            change,
            summary,
        })
    }
}

#[derive(Debug, Clone, Deserialize, JsonSchema)]
#[serde(default, deny_unknown_fields)]
pub struct BehaviorTournamentParams {
    pub model: Option<String>,
    pub breed: String,
    pub paradigms: Vec<ParadigmKind>,
    pub include_heterogeneous_mix: bool,
    pub heterogeneous_shares: BTreeMap<String, f64>,
    pub experiment_name: Option<String>,
    pub repetitions: u32,
    pub time_limit: u64,
    pub primary_metric: Option<String>,
}

impl Default for BehaviorTournamentParams {
    fn default() -> Self {
        Self {
            model: None,
            breed: "turtles".into(),
            paradigms: vec![
                ParadigmKind::RandomUtility,
                ParadigmKind::Satisficing,
                ParadigmKind::CulturalImitation,
            ],
            include_heterogeneous_mix: false,
            heterogeneous_shares: BTreeMap::new(),
            experiment_name: None,
            repetitions: 10,
            time_limit: 100,
            primary_metric: None,
        }
    }
}

#[derive(Debug, Clone, Serialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct BehaviorTournamentOutput {
    pub experiment: String,
    pub variable: String,
    pub swept_paradigms: Vec<String>,
    pub metrics: Vec<String>,
    pub analyses: Vec<Json>,
    pub change: Change,
    pub summary: String,
}

/// What [`configure_tournament`] made: the experiment, its paradigm variable, the swept
/// paradigms, the metrics and the analyses.
pub type Tournament = (String, String, Vec<String>, Vec<String>, Vec<Json>);

/// Configures a Multi-Paradigm Tournament BehaviorSpace experiment on `n` and updates
/// `behavior.toml`, `behavior.nls`, and `<model>.experiments.toml`.
pub fn configure_tournament(
    model_path: &Path,
    n: &mut Nlogox,
    params: &BehaviorTournamentParams,
) -> Result<Tournament, CallError> {
    if params.paradigms.len() < 2 && !params.include_heterogeneous_mix {
        return Err(CallError::new(
            ErrorKind::InvalidParams,
            "a decision-model tournament requires at least 2 decision models",
        ));
    }
    let breed = params.breed.trim();
    if breed.is_empty() {
        return Err(CallError::new(
            ErrorKind::InvalidParams,
            "breed name must not be empty",
        ));
    }
    let dir = model_path.parent().unwrap_or(Path::new("."));
    let previous = saved_settings(dir, n)?;
    let mut settings = previous.clone().unwrap_or_default();

    let entry = settings
        .breeds
        .entry(breed.to_owned())
        .or_insert_with(BreedBehavior::default);
    if let Some(&first) = params.paradigms.first() {
        entry.paradigm = first;
    }
    entry.enabled_paradigms = params.paradigms.clone();
    if params.include_heterogeneous_mix {
        if !params.heterogeneous_shares.is_empty() {
            entry.heterogeneous_shares = params.heterogeneous_shares.clone();
        } else if entry.heterogeneous_shares.is_empty() {
            let share = 1.0 / (params.paradigms.len().max(1) as f64);
            for &p in &params.paradigms {
                entry
                    .heterogeneous_shares
                    .insert(p.as_str().to_owned(), share);
            }
        }
    }

    prepare(&mut settings, dir, n).map_err(|e| CallError::new(ErrorKind::InvalidParams, e))?;
    apply_to_nlogox_from(n, previous.as_ref(), &settings, true).map_err(CallError::failed)?;
    write_files(dir, &settings, true).map_err(|e| CallError::failed(e.to_string()))?;
    let map = settings.name_map();
    let replicate = settings.replicate_variable();

    let exp_name = params
        .experiment_name
        .clone()
        .filter(|s| !s.trim().is_empty())
        .unwrap_or_else(|| format!("{breed}-paradigm-tournament"));
    let var_name = settings.chooser(breed);
    let mut swept: Vec<String> = params
        .paradigms
        .iter()
        .map(|p| p.as_str().to_owned())
        .collect();
    if params.include_heterogeneous_mix && !swept.iter().any(|s| s == "heterogeneous-mix") {
        swept.push("heterogeneous-mix".into());
    }

    let reporters = settings.observer_reporters();
    let primary = params
        .primary_metric
        .as_deref()
        .map(|s| s.trim().to_owned())
        .filter(|s| !s.is_empty())
        .or_else(|| reporters.first().cloned())
        .unwrap_or_else(|| "count turtles".into());

    // The comparison plots the primary metric, so the experiment must record it.
    let metrics = ensure_tournament_experiment_xml(
        n,
        &exp_name,
        params.repetitions.max(1),
        params.time_limit.max(1),
        &var_name,
        &swept,
        Some(&primary),
        &reporters,
        &replicate,
    )
    .map_err(CallError::failed)?;

    let mut analyses = vec![json!({
        "discipline": "Behavioral Tournament",
        "kind": "paradigm_tournament_comparison",
        "bindings": { "paradigm_param": var_name, "target_metric": primary },
        "metrics": metrics,
    })];
    let opts = settings
        .breeds
        .get(breed)
        .map(|b| b.effective_options())
        .unwrap_or_default();
    // The tournament sweeps only the paradigm and the replicate, so analyses across another
    // parameter (a driver or control parameter) would see one value; they are left out.
    // Each paradigm's analyses use that paradigm's runs, or split the runs by paradigm.
    for &p in &params.paradigms {
        for mut a in p.recommended_analyses(breed, &opts) {
            scope_json(&mut a, breed);
            map.apply_json(&mut a);
            let needs_sweep = ["driver_param", "control_param"]
                .iter()
                .any(|k| a["bindings"].get(k).is_some());
            if !needs_sweep && !analyses.contains(&a) {
                analyses.push(a);
            }
        }
    }
    analyses.extend(crate::notebook::replicates_suggestion(1, Some(&replicate)));
    let items: Vec<crate::notebook::AnalysisItem> = analyses
        .iter()
        .filter_map(|a| serde_json::from_value(a.clone()).ok())
        .collect();
    add_experiment_analyses(model_path, &exp_name, &items).map_err(CallError::failed)?;

    Ok((exp_name, var_name, swept, metrics, analyses))
}

/// The swept variable that numbers a tournament's replicates. Every paradigm runs once with each
/// value, and the experiment's setup seeds the random generator from it, so paradigm A's run 3
/// and paradigm B's run 3 start from the same seed (common random numbers).
pub const REPLICATE_VARIABLE: &str = "replicate";
/// [`REPLICATE_VARIABLE`] as the generator writes it.
const LEGACY_REPLICATE: &str = "logos-replicate";
const SEED_BASE: u32 = 1000;

/// The experiment's setup commands for matched seeds. `random-seed` runs before `setup`, while
/// the replicate variable still holds the value BehaviorSpace set; `clear-all` keeps the seed.
fn seeded_setup(setup: &str, replicate: &str) -> String {
    let line = format!("random-seed ({SEED_BASE} + {replicate})");
    if setup.contains(&line) {
        setup.to_owned()
    } else {
        format!("{line}\n{}", setup.trim())
    }
}

/// Creates or updates the tournament experiment and returns its metrics. The experiment keeps
/// the metrics it already had; `primary` goes first when it isn't one of them, and the missing
/// `metrics` follow the existing ones. Each value of `var_name` runs once per value of the
/// swept `replicate` variable, which seeds the run.
#[allow(clippy::too_many_arguments)]
pub(crate) fn ensure_tournament_experiment_xml(
    n: &mut Nlogox,
    exp_name: &str,
    repetitions: u32,
    time_limit: u64,
    var_name: &str,
    swept_values: &[String],
    primary: Option<&str>,
    metrics: &[String],
    replicate: &str,
) -> Result<Vec<String>, String> {
    if n.section("experiments").is_none() {
        n.insert_element(&[], None, "<experiments/>")
            .map_err(|e| e.to_string())?;
    }
    let created = n.experiment_index(exp_name).is_none();
    if created {
        let exp_sec = n
            .section_path("experiments")
            .ok_or_else(|| "missing <experiments> section".to_owned())?;
        let escaped_name = logos_nlogox::text::encode_attribute(exp_name, b'"');
        let xml = format!(
            "<experiment name=\"{escaped_name}\" repetitions=\"1\" sequentialRunOrder=\"true\" runMetricsEveryStep=\"true\" timeLimit=\"{time_limit}\">\n  \
             <setup>setup</setup>\n  \
             <go>go</go>\n  \
             <metrics>\n    \
               <metric>count turtles</metric>\n  \
             </metrics>\n  \
             <constants/>\n\
             </experiment>"
        );
        n.insert_element(&exp_sec, None, &xml)
            .map_err(|e| e.to_string())?;
    }
    let idx = n
        .experiment_index(exp_name)
        .ok_or_else(|| format!("experiment {exp_name} not found after insertion"))?;
    n.set_experiment_attribute(idx, "repetitions", "1")
        .map_err(|e| e.to_string())?;
    // An existing experiment without a step limit keeps running until its stop condition.
    if n.experiment_has_time_limit(idx) {
        n.set_experiment_time_limit(idx, time_limit)
            .map_err(|e| e.to_string())?;
    }
    let setup = n.experiment_elements()[idx]
        .child("setup")
        .and_then(|e| n.element_text(e).ok())
        .unwrap_or_else(|| "setup".into());
    n.set_experiment_text(idx, "setup", &seeded_setup(&setup, replicate))
        .map_err(|e| e.to_string())?;
    let existing: Vec<String> = n.experiment_elements()[idx]
        .child("metrics")
        .map(|ms| {
            ms.elements()
                .filter(|m| m.name == "metric")
                .filter_map(|m| n.element_text(m).ok())
                .map(|t| t.trim().to_owned())
                .filter(|t| !t.is_empty())
                .collect()
        })
        .unwrap_or_default();
    // A new experiment's placeholder metric gives way to the tournament's own.
    let mut merged = if created {
        Vec::new()
    } else {
        existing.clone()
    };
    if let Some(p) = primary.map(str::trim).filter(|p| !p.is_empty())
        && !merged.iter().any(|m| m == p)
    {
        merged.insert(0, p.to_owned());
    }
    for m in metrics {
        let m = m.trim();
        if !m.is_empty() && !merged.iter().any(|x| x == m) {
            merged.push(m.to_owned());
        }
    }
    let final_metrics = if merged.is_empty() {
        existing.clone()
    } else {
        merged
    };
    if final_metrics != existing {
        n.set_experiment_metrics(idx, &final_metrics)
            .map_err(|e| e.to_string())?;
    }
    let quoted_vals: Vec<String> = swept_values.iter().map(|v| format!("\"{v}\"")).collect();
    n.set_experiment_values(idx, var_name, &quoted_vals)
        .map_err(|e| e.to_string())?;
    let replicates: Vec<String> = (1..=repetitions.max(1)).map(|r| r.to_string()).collect();
    n.set_experiment_values(idx, replicate, &replicates)
        .map_err(|e| e.to_string())?;
    Ok(final_metrics)
}

/// Adds `items` to the experiment's chosen analyses in `<model>.experiments.toml`
/// (`[experiments.<name>.analysis]`), skipping ones already there and keeping the rest
/// of the file, comments included.
pub fn add_experiment_analyses(
    model_path: &Path,
    exp_name: &str,
    items: &[crate::notebook::AnalysisItem],
) -> Result<(), String> {
    let stem = model_path
        .file_stem()
        .map(|s| s.to_string_lossy().into_owned())
        .unwrap_or_else(|| "model".into());
    let companion = model_path.with_file_name(format!("{stem}.experiments.toml"));
    let mut doc: toml_edit::DocumentMut = if companion.is_file() {
        std::fs::read_to_string(&companion)
            .map_err(|e| e.to_string())?
            .parse()
            .map_err(|e: toml_edit::TomlError| e.to_string())?
    } else {
        toml_edit::DocumentMut::new()
    };
    if !doc.contains_key("format") {
        doc["format"] = toml_edit::value(1);
    }
    if !doc.contains_key("experiments") {
        let mut t = toml_edit::Table::new();
        t.set_implicit(true);
        doc["experiments"] = toml_edit::Item::Table(t);
    }
    let exps = doc["experiments"]
        .as_table_mut()
        .ok_or("experiments must be a table")?;
    if !exps.contains_key(exp_name) {
        exps.insert(exp_name, toml_edit::Item::Table(toml_edit::Table::new()));
    }
    let mut cfg = crate::notebook::AnalysisConfig::from_doc(&doc, exp_name);
    for it in items {
        if !cfg.items.contains(it) {
            cfg.items.push(it.clone());
        }
    }
    cfg.to_doc(&mut doc, exp_name);
    let tmp = companion.with_extension("logos-tmp");
    std::fs::write(&tmp, doc.to_string())
        .and_then(|_| std::fs::rename(&tmp, &companion))
        .map_err(|e| e.to_string())
}

pub struct BehaviorTournament;

impl Capability for BehaviorTournament {
    const NAME: &'static str = "behavior.tournament";
    const DESCRIPTION: &'static str = "Configure a multi-decision-model tournament BehaviorSpace experiment sweeping <breed>-paradigm across selected decision models.";
    const CATEGORIES: &'static [Category] = &[Category::Edit];
    type Params = BehaviorTournamentParams;
    type Output = BehaviorTournamentOutput;

    fn summary(params: &Self::Params) -> String {
        let names: Vec<&str> = params.paradigms.iter().map(|p| p.as_str()).collect();
        format!(
            "Configure decision-model tournament for {} ({})",
            params.breed,
            names.join(", ")
        )
    }

    fn preview(cx: &Context, params: &Self::Params) -> Result<Preview, CallError> {
        let (path, mut n) = load_model(cx, params.model.as_deref())?;
        let before = n.text().to_owned();
        let dir = path.parent().unwrap_or(Path::new("."));
        let mut settings = saved_settings(dir, &n)?.unwrap_or_default();
        settings.legacy = uses_legacy_names(&n.code().unwrap_or_default());
        let exp_name = params
            .experiment_name
            .clone()
            .filter(|s| !s.trim().is_empty())
            .unwrap_or_else(|| format!("{}-paradigm-tournament", params.breed.trim()));
        let var_name = settings.chooser(params.breed.trim());
        let mut swept: Vec<String> = params
            .paradigms
            .iter()
            .map(|p| p.as_str().to_owned())
            .collect();
        if params.include_heterogeneous_mix && !swept.iter().any(|s| s == "heterogeneous-mix") {
            swept.push("heterogeneous-mix".into());
        }
        ensure_tournament_experiment_xml(
            &mut n,
            &exp_name,
            params.repetitions.max(1),
            params.time_limit.max(1),
            &var_name,
            &swept,
            params.primary_metric.as_deref(),
            &[],
            &settings.replicate_variable(),
        )
        .map_err(CallError::failed)?;
        let summary = Self::summary(params);
        let change = Change::between(&path, summary.clone(), &before, n.text());
        Ok(Preview {
            summary,
            change: Some(change),
        })
    }

    fn call(cx: &Context, params: Self::Params) -> Result<Self::Output, CallError> {
        let path = cx.model(params.model.as_deref())?;
        let summary = Self::summary(&params);
        let actor = cx.session.actor.label();
        let mut out_info = None;
        let (before, after) = cx.host.edit_model(&path, &actor, &mut |n| {
            let res = configure_tournament(&path, n, &params)?;
            out_info = Some(res);
            Ok(summary.clone())
        })?;
        let (experiment, variable, swept_paradigms, metrics, analyses) = out_info
            .ok_or_else(|| CallError::failed("tournament configuration did not complete"))?;
        let change = Change::between(&path, summary.clone(), &before, &after);
        Ok(BehaviorTournamentOutput {
            experiment,
            variable,
            swept_paradigms,
            metrics,
            analyses,
            change,
            summary,
        })
    }
}

// ============================================================================
// Renaming a model's names from before the rename (`behavior.rename`)
// ============================================================================

/// A file beside the model that renaming changes or adds: its path relative to the model's
/// folder, and its text before (none for a new file) and after.
#[derive(Debug, Clone, PartialEq, Serialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct RenamedFile {
    pub path: String,
    pub before: Option<String>,
    pub after: String,
}

/// What renaming the library's names in a model made before the rename changes: the model, and the
/// files beside it. Nothing is written until [`write_rename`].
#[derive(Debug, Clone, PartialEq, Serialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct Rename {
    /// Old name to new, as written beside the model ([`names::renamed_file`]).
    pub names: BTreeMap<String, String>,
    pub model_before: String,
    pub model_after: String,
    pub files: Vec<RenamedFile>,
    /// Files that use the old names and are left as they are, each with why.
    pub skipped: Vec<String>,
    /// Names starting `logos-` still in the renamed model, which the library didn't make.
    pub left: Vec<String>,
}

/// The results folders a notebook reads (`results_dir = Path("...")` in its data cell).
fn notebook_results(text: &str) -> Vec<String> {
    let mut out = Vec::new();
    let key = "results_dir = Path(\\\"";
    let mut at = 0;
    while let Some(i) = text[at..].find(key) {
        let start = at + i + key.len();
        let Some(end) = text[start..].find("\\\"") else {
            break;
        };
        out.push(text[start..start + end].replace("\\\\", "\\"));
        at = start + end;
    }
    out
}

/// A notebook's JSON with its cells' sources renamed by `map` (their outputs, from the runs
/// before, are kept), and the lines after its data cell that read the results saved before
/// under the new names ([`crate::notebook::load_cell`]'s).
fn rename_notebook(text: &str, map: &NameMap) -> Result<String, String> {
    let mut nb: Json = serde_json::from_str(text).map_err(|e| e.to_string())?;
    let Some(cells) = nb.get_mut("cells").and_then(Json::as_array_mut) else {
        return Ok(text.to_owned());
    };
    for cell in cells {
        let Some(src) = cell.get_mut("source") else {
            continue;
        };
        let joined = match &*src {
            Json::String(s) => s.clone(),
            Json::Array(a) => a.iter().filter_map(Json::as_str).collect(),
            _ => continue,
        };
        let mut after = map.apply(&joined);
        if after.contains("results_dir = Path(")
            && after.contains("df = pd.DataFrame(rows)")
            && !after.contains("_renamed = ")
        {
            if !after.ends_with('\n') {
                after.push('\n');
            }
            after.push_str(crate::notebook::RENAMED_COLUMNS_PY);
        }
        if after != joined {
            *src = Json::Array(
                after
                    .split_inclusive('\n')
                    .map(|l| Json::String(l.to_owned()))
                    .collect(),
            );
        }
    }
    serde_json::to_string_pretty(&nb).map_err(|e| e.to_string())
}

/// Whether a model has the names from before the rename of either library: it includes
/// `logos-behavior.nls` or `logos-ecology.nls`. Model > Agent behavior... offers the rename.
pub fn has_legacy_names(code: &str) -> bool {
    uses_legacy_names(code) || crate::ecology::uses_legacy_names(code)
}

/// The behavior library's settings for a model made before the rename, with the new names checked
/// against the model's own; `None` for a model that doesn't include `logos-behavior.nls`.
fn legacy_behavior_rename(
    dir: &Path,
    n: &Nlogox,
    code: &str,
) -> Result<Option<BehaviorSettings>, String> {
    if !uses_legacy_names(code) {
        return Ok(None);
    }
    let mut new = BehaviorSettings::load_file(dir, true)
        .map_err(|e| e.to_string())?
        .ok_or_else(|| format!("There is no {LEGACY_SETTINGS_FILE} beside the model."))?;
    new.legacy = false;
    new.names.clear();
    for cfg in new.breeds.values_mut() {
        cfg.parameters = std::mem::take(&mut cfg.parameters)
            .into_iter()
            .map(|(k, v)| (plain_name(&k), v))
            .collect();
    }
    let others: Vec<String> = logos_syntax::structure_of([code])
        .includes
        .iter()
        .filter(|i| !i.eq_ignore_ascii_case(LEGACY_NLS_FILE))
        .filter_map(|i| std::fs::read_to_string(dir.join(i)).ok())
        .collect();
    new.resolve_names(n, &others)?;
    Ok(Some(new))
}

/// Works out the rename of a model made before the rename (Model > Agent behavior... offers it): the
/// names of the behavior library, the ecology library or both, in its code, `-own` lists,
/// Interface widgets and BehaviorSpace experiments, in `<model>.experiments.toml`, and in the
/// notebooks of its results in the folder, with `behavior.toml` and a regenerated
/// `behavior.nls` (the paradigms' variables it doesn't use left out), `ecology.toml` and
/// `ecology.nls`, and the map of old names to new ([`names::renamed_file`]). The files from
/// before stay as they are: other models in the folder may include them.
pub fn plan_rename(model_path: &Path, model_text: &str) -> Result<Rename, String> {
    let dir = model_path.parent().unwrap_or(Path::new("."));
    let n = Nlogox::parse(model_text).map_err(|e| e.to_string())?;
    let code = n.code().map_err(|e| e.to_string())?;
    if !has_legacy_names(&code) {
        return Err("The model doesn't use the libraries' old names.".into());
    }
    let behavior = legacy_behavior_rename(dir, &n, &code)?;
    let ecology = crate::ecology::legacy_rename(dir, &n)?;

    let stem = model_path
        .file_stem()
        .map(|s| s.to_string_lossy().into_owned())
        .unwrap_or_else(|| "model".into());
    let model_file = model_path
        .file_name()
        .map(|s| s.to_string_lossy().into_owned())
        .unwrap_or_default();
    let experiments_name = format!("{stem}.experiments.toml");
    let experiments = std::fs::read_to_string(dir.join(&experiments_name)).ok();

    // The notebooks of this model's results, and those left alone.
    let mut notebooks: Vec<(String, String)> = Vec::new();
    let mut skipped = Vec::new();
    let mut entries: Vec<PathBuf> = std::fs::read_dir(dir)
        .map(|r| r.filter_map(|e| e.ok().map(|e| e.path())).collect())
        .unwrap_or_default();
    entries.sort();
    for p in entries {
        if !p
            .extension()
            .is_some_and(|e| e.eq_ignore_ascii_case("ipynb"))
        {
            continue;
        }
        let Ok(text) = std::fs::read_to_string(&p) else {
            continue;
        };
        if names::legacy_names(&text).is_empty() {
            continue;
        }
        let name = p
            .file_name()
            .map(|s| s.to_string_lossy().into_owned())
            .unwrap_or_default();
        let results = notebook_results(&text);
        let model_of = |folder: &str| -> Option<String> {
            let meta = std::fs::read_to_string(dir.join(folder).join("experiment.json")).ok()?;
            let v: Json = serde_json::from_str(&meta).ok()?;
            let m = v.get("model")?.as_str()?.replace('\\', "/");
            Some(m.rsplit('/').next().unwrap_or("").to_owned())
        };
        let owners: Vec<Option<String>> = results.iter().map(|r| model_of(r)).collect();
        if !owners.is_empty()
            && owners.iter().all(|o| {
                o.as_deref()
                    .is_some_and(|m| m.eq_ignore_ascii_case(&model_file))
            })
        {
            notebooks.push((name, text));
        } else if owners.is_empty() {
            skipped.push(format!(
                "{name}: it reads no results folder, so its model is unknown"
            ));
        } else {
            skipped.push(format!("{name}: it reads another model's results"));
        }
    }

    // Names the settings no longer make (an option taken out since) that the files still use,
    // renamed by the same rule.
    let mut map_pairs: Vec<(String, String)> = behavior
        .as_ref()
        .map(|b| b.name_map().pairs().to_vec())
        .unwrap_or_default();
    if let Some((_, m)) = &ecology {
        map_pairs.extend(m.pairs().iter().cloned());
    }
    let known: BTreeSet<String> = map_pairs.iter().map(|(o, _)| o.clone()).collect();
    let breeds: Vec<String> = behavior
        .iter()
        .flat_map(|b| b.breeds.keys().cloned())
        .collect();
    let slugs: Vec<String> = behavior
        .iter()
        .flat_map(|b| b.breeds.values().flat_map(BreedBehavior::slugs))
        .collect();
    let mut found = names::legacy_names(model_text);
    found.extend(experiments.iter().flat_map(|t| names::legacy_names(t)));
    for (_, t) in &notebooks {
        found.extend(names::legacy_names(t));
    }
    for t in found {
        let library = breeds.iter().any(|b| {
            let b = b.to_ascii_lowercase();
            t.starts_with(&format!("logos-{b}-"))
                || ["init", "decide", "observe", "peers", "sample", "active"]
                    .iter()
                    .any(|v| t.starts_with(&format!("logos-{v}-{b}")))
        }) || slugs.iter().any(|s| t.starts_with(&format!("logos-{s}-")));
        if library && !known.contains(&t) && !map_pairs.iter().any(|(o, _)| *o == t) {
            map_pairs.push((t.clone(), new_name(&t, &slugs)));
        }
    }
    let map = NameMap::from_pairs(map_pairs);
    // The settings' own reporters (a utility, a payoff, an input such as
    // `logos-erosion-thornthwaite-pe (...)`) use the old names too.
    let behavior = match behavior {
        Some(b) => {
            Some(BehaviorSettings::parse(&map.apply(&b.to_toml())).map_err(|e| e.to_string())?)
        }
        None => None,
    };
    let ecology = match ecology {
        Some((e, m)) => Some((
            crate::ecology::EcologySettings::parse(&map.apply(&e.to_toml()))
                .map_err(|e| e.to_string())?,
            m,
        )),
        None => None,
    };

    // The model: its XML and its code, then the `-own` lists hold what the paradigms in use need.
    let mut m = Nlogox::parse(map.apply_xml(model_text)).map_err(|e| e.to_string())?;
    let mut new_code = map.apply(&code);
    let library_vars: BTreeSet<String> = map
        .pairs()
        .iter()
        .filter(|(o, _)| {
            ParadigmKind::all()
                .iter()
                .any(|p| p.breed_own_vars().contains(&o.as_str()))
                || o == "logos-my-paradigm"
                || slugs.iter().any(|s| {
                    o.strip_prefix(&format!("logos-{s}-"))
                        .is_some_and(|r| decision_vars().contains(&format!("logos-{r}").as_str()))
                })
        })
        .map(|(_, n)| n.to_ascii_lowercase())
        .collect();
    if let Some(new) = &behavior {
        for breed in new.breeds.keys() {
            let needed: Vec<String> = new
                .breed_own_names(breed)
                .iter()
                .map(|v| v.to_ascii_lowercase())
                .collect();
            let unused: Vec<String> = library_vars
                .iter()
                .filter(|v| !needed.contains(v))
                .cloned()
                .collect();
            new_code = remove_from_own(&new_code, breed, &unused);
        }
        new_code = include_in_code(&new_code, new);
    }
    if let Some((eco, _)) = &ecology {
        new_code = crate::ecology::include_in_code(&new_code, eco);
    }
    m.set_code(&new_code).map_err(|e| e.to_string())?;
    let model_after = m.text().to_owned();

    let mut files = Vec::new();
    let mut add = |path: &str, after: String| -> Result<(), String> {
        let before = std::fs::read_to_string(dir.join(path)).ok();
        if before.as_deref() != Some(after.as_str()) {
            files.push(RenamedFile {
                path: path.to_owned(),
                before,
                after,
            });
        }
        Ok(())
    };
    let mut generated: Vec<(&str, String)> = Vec::new();
    if let Some(new) = &behavior {
        generated.push((SETTINGS_FILE, new.to_toml()));
        generated.push((NLS_FILE, generate_nls(new)));
    }
    if let Some((eco, _)) = &ecology {
        generated.push((crate::ecology::SETTINGS_FILE, eco.to_toml()));
        generated.push((crate::ecology::NLS_FILE, crate::ecology::generate_nls(eco)));
    }
    for (file, text) in generated {
        if let Ok(existing) = std::fs::read_to_string(dir.join(file))
            && existing != text
        {
            return Err(format!(
                "{file} beside the model has another model's settings; rename that model's \
                 folder's library first, or move this model to a folder of its own."
            ));
        }
        add(file, text)?;
    }
    if let Some(t) = &experiments {
        add(&experiments_name, map.apply(t))?;
    }
    let map_file = names::renamed_file(model_path)
        .file_name()
        .map(|s| s.to_string_lossy().into_owned())
        .unwrap_or_default();
    for (name, text) in &notebooks {
        add(name, rename_notebook(text, &map)?)?;
    }
    add(&map_file, names::renamed_json(&map.to_map()))?;
    // A Logos project lists the new files; the old ones stay listed for the other models.
    if let Ok(text) = std::fs::read_to_string(dir.join(logos_project::PROJECT_FILE))
        && let Ok(mut proj) = Project::parse(dir, &text)
    {
        let mut listed: Vec<(&str, &str, &str)> = Vec::new();
        if behavior.is_some() {
            listed.push((
                SETTINGS_FILE,
                NLS_FILE,
                "Module Library behavior settings|Generated NetLogo 7.0.4 behavioral procedures",
            ));
        }
        if ecology.is_some() {
            listed.push((
                crate::ecology::SETTINGS_FILE,
                crate::ecology::NLS_FILE,
                "Ecological process library settings|Generated NetLogo 7.0.4 ecological processes",
            ));
        }
        let mut ok = true;
        for (settings, nls, about) in listed {
            let (s_about, n_about) = about.split_once('|').unwrap_or((about, about));
            let mut cfg_file = FileEntry::new(settings, Role::Config);
            cfg_file.description = Some(s_about.into());
            let mut nls_file = FileEntry::new(nls, Role::Code);
            nls_file.language = Some("netlogo".into());
            nls_file.description = Some(n_about.into());
            ok &= proj.set_file(&cfg_file).is_ok() && proj.set_file(&nls_file).is_ok();
        }
        if ok {
            add(logos_project::PROJECT_FILE, proj.to_toml())?;
        }
    }

    let left: Vec<String> = names::legacy_names(&new_code)
        .into_iter()
        .chain(names::legacy_names(&model_after))
        .filter(|n| !map.pairs().iter().any(|(o, _)| o == n))
        .fold(Vec::new(), |mut acc, n| {
            if !acc.contains(&n) {
                acc.push(n);
            }
            acc
        });
    Ok(Rename {
        names: map.to_map(),
        model_before: model_text.to_owned(),
        model_after,
        files,
        skipped,
        left,
    })
}

/// Writes the files of a rename, `logos.toml` among them in a Logos project (not the model,
/// which the caller edits as one undo step).
pub fn write_rename(dir: &Path, plan: &Rename) -> Result<(), String> {
    for f in &plan.files {
        let path = dir.join(&f.path);
        let tmp = path.with_extension("logos-tmp");
        std::fs::write(&tmp, &f.after)
            .and_then(|_| std::fs::rename(&tmp, &path))
            .map_err(|e| format!("cannot write {}: {e}", path.display()))?;
    }
    Ok(())
}

/// Puts the files of a rename back as they were: a changed file gets its text before, and a
/// file the rename added goes (the caller puts the model back).
pub fn undo_rename(dir: &Path, plan: &Rename) -> Result<(), String> {
    for f in &plan.files {
        let path = dir.join(&f.path);
        match &f.before {
            Some(text) => std::fs::write(&path, text),
            None => std::fs::remove_file(&path).or_else(|e| {
                if e.kind() == std::io::ErrorKind::NotFound {
                    Ok(())
                } else {
                    Err(e)
                }
            }),
        }
        .map_err(|e| format!("cannot restore {}: {e}", path.display()))?;
    }
    Ok(())
}

#[derive(Debug, Clone, Default, Deserialize, JsonSchema)]
#[serde(default, deny_unknown_fields)]
pub struct BehaviorRenameParams {
    pub model: Option<String>,
}

#[derive(Debug, Clone, Serialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct BehaviorRenameOutput {
    pub names: BTreeMap<String, String>,
    /// The files beside the model that were changed or added.
    pub files: Vec<String>,
    pub skipped: Vec<String>,
    pub left: Vec<String>,
    pub change: Change,
    pub summary: String,
}

pub struct BehaviorRename;

impl Capability for BehaviorRename {
    const NAME: &'static str = "behavior.rename";
    const DESCRIPTION: &'static str = "Rename the agent behavior and ecology libraries' names in a model made before they described what they are (logos-action, logos-epsilon, logos-wind-erosion): in its code, Interface, experiments, <model>.experiments.toml and its notebooks, with behavior.toml and behavior.nls, ecology.toml and ecology.nls regenerated, and <model>.renamed.json, the map from old names to new that results saved before are read with.";
    const CATEGORIES: &'static [Category] = &[Category::Edit];
    type Params = BehaviorRenameParams;
    type Output = BehaviorRenameOutput;

    fn summary(_params: &Self::Params) -> String {
        "Rename the behavior library's names".into()
    }

    fn preview(cx: &Context, params: &Self::Params) -> Result<Preview, CallError> {
        let (path, n) = load_model(cx, params.model.as_deref())?;
        let plan = plan_rename(&path, n.text()).map_err(CallError::failed)?;
        let files: Vec<&str> = plan.files.iter().map(|f| f.path.as_str()).collect();
        let summary = format!("{} (and {})", Self::summary(params), files.join(", "));
        let change = Change::between(
            &path,
            summary.clone(),
            &plan.model_before,
            &plan.model_after,
        );
        Ok(Preview {
            summary,
            change: Some(change),
        })
    }

    fn call(cx: &Context, params: Self::Params) -> Result<Self::Output, CallError> {
        let path = cx.model(params.model.as_deref())?;
        let dir = path
            .parent()
            .ok_or_else(|| CallError::failed("model path has no parent folder"))?;
        let summary = Self::summary(&params);
        let actor = cx.session.actor.label();
        let mut plan = None;
        let (before, after) = cx.host.edit_model(&path, &actor, &mut |n| {
            let p = plan_rename(&path, n.text()).map_err(CallError::failed)?;
            *n = Nlogox::parse(&p.model_after).map_err(|e| CallError::failed(e.to_string()))?;
            plan = Some(p);
            Ok(summary.clone())
        })?;
        let plan = plan.ok_or_else(|| CallError::failed("the rename did not complete"))?;
        write_rename(dir, &plan).map_err(CallError::failed)?;
        Ok(BehaviorRenameOutput {
            names: plan.names.clone(),
            files: plan.files.iter().map(|f| f.path.clone()).collect(),
            skipped: plan.skipped.clone(),
            left: plan.left.clone(),
            change: Change::between(&path, summary.clone(), &before, &after),
            summary,
        })
    }
}

#[cfg(test)]
mod tests;

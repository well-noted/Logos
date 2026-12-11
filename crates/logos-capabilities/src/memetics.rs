//! Memetics library (`memetics.nls`): the update rules of cultural-transmission models as plain
//! NetLogo 7.0.4 reporters, the paradigm layer beneath the Memetics models. "Memetics" here
//! means cultural transmission (how ideas, words, practices and opinions are copied, mutate and
//! compete), not memetic algorithms.
//!
//! Like the noise-color library it has no settings file: the rules are fixed, take the state of
//! the population as arguments and report the new state, so applying it writes one file and adds
//! one include. It adds no variables, sliders or breeds, and its names all start `meme-`.
//!
//! Every rule that draws random numbers does so from the caller's generator, as a plain sequence
//! of `random-float 1` doubles (one per discrete choice, `floor (u * n)`), which the catalog
//! states rule by rule, so an independent program that replays the same doubles gets the same
//! numbers. The one exception is the copying error, which draws one `random-normal 0 1`.

use std::path::Path;

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

use crate::behavior::AddedFile;
use crate::edit::Change;
use crate::library::{self, Applied, Library, Presence};
use crate::{CallError, Entry};

pub const NLS_FILE: &str = "memetics.nls";
const NLS: &str = include_str!("memetics.nls");

/// How far a citation has been checked. Every DOI in the source table was checked against
/// Crossref, but not the details it quotes; the classic population-genetics citations and a few page numbers are
/// from memory.
pub const DOI_CHECKED: &str = "doi checked on Crossref";
pub const IN_SURVEY: &str = "listed in the survey's table without a doi; details not re-checked";
pub const FROM_MEMORY: &str = "from memory, check before it goes in an Info tab";

#[derive(Debug, Clone, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct MemeticsReference {
    pub citation: String,
    pub doi: Option<String>,
    /// `DOI_CHECKED`, `IN_SURVEY` or `FROM_MEMORY`.
    pub status: String,
}

fn reference(citation: &str, doi: Option<&str>, checked: bool) -> MemeticsReference {
    MemeticsReference {
        citation: citation.into(),
        doi: doi.map(Into::into),
        status: match (checked, doi) {
            (true, Some(_)) => DOI_CHECKED,
            (true, None) => IN_SURVEY,
            (false, _) => FROM_MEMORY,
        }
        .into(),
    }
}

/// The published sources, in the form the Info tab cites them.
pub fn references() -> Vec<MemeticsReference> {
    vec![
        reference(
            "Bentley, R. A., Hahn, M. W., & Shennan, S. J. (2004). Random drift and culture change. Proceedings of the Royal Society B, 271, 1443-1450.",
            Some("10.1098/rspb.2004.2746"),
            true,
        ),
        reference(
            "Hahn, M. W., & Bentley, R. A. (2003). Drift as a mechanism for cultural change: an example from baby names. Biology Letters (Proc. R. Soc. B suppl.).",
            Some("10.1098/rsbl.2003.0045"),
            true,
        ),
        reference(
            "Eerkens, J. W., & Lipo, C. P. (2005). Cultural transmission, copying errors, and the generation of variation in material culture and the archaeological record. Journal of Anthropological Archaeology, 24, 316-334.",
            None,
            false,
        ),
        reference(
            "Wright, S. (1931). Evolution in Mendelian populations. Genetics, 16, 97-159; Fisher, R. A. (1930). The Genetical Theory of Natural Selection. Oxford: Clarendon Press.",
            None,
            false,
        ),
        reference(
            "Moran, P. A. P. (1958). Random processes in genetics. Proceedings of the Cambridge Philosophical Society, 54, 60-71.",
            None,
            false,
        ),
        reference(
            "Kimura, M., & Crow, J. F. (1964). The number of alleles that can be maintained in a finite population. Genetics, 49, 725-738.",
            None,
            false,
        ),
        reference(
            "Ewens, W. J. (1972). The sampling theory of selectively neutral alleles. Theoretical Population Biology, 3, 87-112.",
            None,
            false,
        ),
        reference(
            "Boyd, R., & Richerson, P. J. (1985). Culture and the Evolutionary Process. University of Chicago Press.",
            None,
            true,
        ),
        reference(
            "Henrich, J., & Boyd, R. (1998). The evolution of conformist transmission and the emergence of between-group differences. Evolution and Human Behavior, 19, 215-241.",
            Some("10.1016/S1090-5138(98)00018-X"),
            true,
        ),
        reference(
            "Acerbi, A., & Bentley, R. A. (2014). Biases in cultural transmission shape the turnover of popular traits. Evolution and Human Behavior, 35, 228-236.",
            Some("10.1016/j.evolhumbehav.2014.02.003"),
            true,
        ),
        reference(
            "Axelrod, R. (1997). The dissemination of culture: a model with local convergence and global polarization. Journal of Conflict Resolution, 41, 203-226.",
            Some("10.1177/0022002797041002001"),
            true,
        ),
        reference(
            "Klemm, K., Eguiluz, V. M., Toral, R., & San Miguel, M. (2003). Global culture: a noise-induced transition in finite systems. Physical Review E, 67, 045101.",
            Some("10.1103/PhysRevE.67.045101"),
            true,
        ),
        reference(
            "Castellano, C., Fortunato, S., & Loreto, V. (2009). Statistical physics of social dynamics. Reviews of Modern Physics, 81, 591.",
            Some("10.1103/RevModPhys.81.591"),
            true,
        ),
        reference(
            "Nguyen, V., Chen, Z., Jin, J., Quinn, T., Tyler, J., & Landsberg, A. S. (2021). Axelrod's model of cultural dissemination with social influence. Journal of Artificial Societies and Social Simulation, 24(4), 5. (Measured numbers for Axelrod's own model on 30 by 30 grids; the survey's table, not re-read.)",
            Some("10.18564/jasss.4633"),
            true,
        ),
        reference(
            "Steels, L. (1995). A self-organizing spatial vocabulary. Artificial Life, 2(3), 319-332. (The language game.)",
            None,
            false,
        ),
        reference(
            "Baronchelli, A., Felici, M., Loreto, V., Caglioti, E., & Steels, L. (2006). Sharp transition towards shared vocabularies in multi-agent systems. Journal of Statistical Mechanics, P06014. (The mean-field scaling of the minimal naming game: see question 5 of the report.)",
            None,
            false,
        ),
        reference(
            "Baronchelli, A., Dall'Asta, L., Barrat, A., & Loreto, V. (2006). Topology-induced coarsening in language games. Physical Review E, 73, 015102(R).",
            Some("10.1103/PhysRevE.73.015102"),
            true,
        ),
        reference(
            "Baronchelli, A., Loreto, V., & Steels, L. (2008). In-depth analysis of the Naming Game dynamics: the homogeneous mixing case. International Journal of Modern Physics C, 19, 785-812.",
            None,
            false,
        ),
        reference(
            "Deffuant, G., Neau, D., Amblard, F., & Weisbuch, G. (2000). Mixing beliefs among interacting agents. Advances in Complex Systems, 3, 87-98.",
            Some("10.1142/S0219525900000078"),
            true,
        ),
        reference(
            "Hegselmann, R., & Krause, U. (2002). Opinion dynamics and bounded confidence: models, analysis and simulation. Journal of Artificial Societies and Social Simulation, 5(3), 2. (https://www.jasss.org/5/3/2.html)",
            None,
            true,
        ),
        reference(
            "Urbig, D., Lorenz, J., & Herzberg, H. (2008). Opinion dynamics: the effect of the number of peers met at once. Journal of Artificial Societies and Social Simulation, 11(2), 4. (https://www.jasss.org/11/2/4.html; the Deffuant versus Hegselmann-Krause differences.)",
            None,
            true,
        ),
        reference(
            "Meadows, M., & Cliff, D. (2012). Reexamining the relative agreement model of opinion dynamics. Journal of Artificial Societies and Social Simulation, 15(4), 4. (Why the relative-agreement variant is left out.)",
            None,
            false,
        ),
    ]
}

#[derive(Debug, Clone, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct MemeticsReporter {
    pub name: String,
    /// The group (`a` to `e`, or `helpers`) the reporter belongs to.
    pub group: String,
    /// `reporter` or `command`.
    pub kind: String,
    pub arguments: Vec<String>,
    pub returns: String,
    pub description: String,
    /// Whether it draws from the caller's random-number generator.
    pub draws_random_numbers: bool,
}

fn rep(
    name: &str,
    group: &str,
    arguments: &[&str],
    returns: &str,
    description: &str,
    draws: bool,
) -> MemeticsReporter {
    MemeticsReporter {
        name: name.into(),
        group: group.into(),
        kind: if returns.is_empty() {
            "command"
        } else {
            "reporter"
        }
        .into(),
        arguments: arguments.iter().map(|s| (*s).into()).collect(),
        returns: returns.into(),
        description: description.into(),
        draws_random_numbers: draws,
    }
}

/// A published or analytic result a model can check the group's rules against. Always an
/// ensemble statement (a mean over seeded replicates against a stated tolerance), never a claim
/// about one run.
#[derive(Debug, Clone, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct MemeticsTarget {
    pub statement: String,
    pub source: String,
    /// `analytic`, `published` or `from-memory`.
    pub kind: String,
    /// What `tests/memetics.rs` checks against it and with what tolerance.
    pub tested: String,
}

fn target(statement: &str, source: &str, kind: &str, tested: &str) -> MemeticsTarget {
    MemeticsTarget {
        statement: statement.into(),
        source: source.into(),
        kind: kind.into(),
        tested: tested.into(),
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct MemeticsGroup {
    pub id: String,
    pub label: String,
    /// The published sources of the rules, short form (full citations are in `references`).
    pub source: String,
    /// The rules, in words and symbols.
    pub rules: Vec<String>,
    /// The random draws they make, in order.
    pub draws: Vec<String>,
    pub targets: Vec<MemeticsTarget>,
}

fn strings(xs: &[&str]) -> Vec<String> {
    xs.iter().map(|s| (*s).into()).collect()
}

#[derive(Debug, Clone, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct MemeticsCatalog {
    pub id: String,
    pub label: String,
    pub description: String,
    pub file: String,
    pub references: Vec<MemeticsReference>,
    pub groups: Vec<MemeticsGroup>,
    pub reporters: Vec<MemeticsReporter>,
    pub method: Vec<String>,
    pub limits: Vec<String>,
}

fn groups() -> Vec<MemeticsGroup> {
    vec![
        MemeticsGroup {
            id: "a".into(),
            label: "Neutral copying with mutation".into(),
            source: "Wright 1931 and Fisher 1930; Moran 1958; Kimura and Crow 1964; Ewens 1972; Hahn and Bentley 2003; Bentley, Hahn and Shennan 2004; Eerkens and Lipo 2005".into(),
            rules: strings(&[
                "Wright-Fisher generation (meme-wf-step): each of the n agents of the new generation either invents a new variant (probability mu) or copies one agent of the old generation chosen uniformly with replacement. Infinite alleles: an invented variant is the next whole number and is never seen before.",
                "Moran step (meme-moran-step): one agent, chosen uniformly, is replaced by a new variant (probability mu) or by a copy of an agent chosen uniformly (possibly itself).",
                "Copying error (meme-copy-error, meme-wf-step-values): a value x is copied as x + z (s + w |x|), z standard normal, s a fixed error size, w a Weber fraction (error proportional to the value). This is the least committal reading of Eerkens and Lipo (2005), written from memory; see question 2.",
            ]),
            draws: strings(&[
                "meme-wf-step, for each new agent in turn: u1 = random-float 1; if u1 < mu the agent is a mutant (no more draws); else u2 = random-float 1 and the parent is old agent floor (u2 n). n to 2n draws.",
                "meme-moran-step: u1, the agent that dies is floor (u1 n); u2, a mutant if u2 < mu; else u3, the source is floor (u3 n). 2 or 3 draws.",
                "meme-copy-error: one random-normal 0 1. meme-wf-step-values: for each new agent, u = random-float 1 for the parent floor (u n), then one random-normal 0 1.",
            ]),
            targets: vec![
                target(
                    "A variant that starts at frequency p0 and has no mutation fixes with probability p0 (neutral drift).",
                    "Wright 1931; Kimura and Crow 1964",
                    "analytic",
                    "200 replicates of n = 20, p0 = 0.3: fixed fraction within 0.08 of 0.3",
                ),
                target(
                    "In the long run the mean heterozygosity (1 minus the sum of squared frequencies) is (1 - 1/n)(1 - F) with F = (1-mu)^2 (1/n) / (1 - (1-mu)^2 (1 - 1/n)), about 1 - 1/(1 + 2 n mu) for large n.",
                    "Kimura and Crow 1964; derived in memetics.nls",
                    "analytic",
                    "60 replicates of n = 50, mu = 0.02, 5 samples each: within 0.03 of the formula (0.660)",
                ),
                target(
                    "The expected number of different variants is the sum over i from 0 to n-1 of theta / (theta + i), theta = 2 n mu (Ewens); its large-n form is about theta ln (n / theta) + theta.",
                    "Ewens 1972; Bentley, Hahn and Shennan 2004",
                    "analytic",
                    "same replicates: mean number of variants within 0.7 of 7.04 (theta = 2)",
                ),
                target(
                    "Pure copying error without selection: the within-population variance of a value copied with an additive error of sd s settles at s^2 (n - 1) (two lineages coalesce in n generations on average, each adding s^2 a generation). This is derived here, not quoted from Eerkens and Lipo.",
                    "derived in the docs; Eerkens and Lipo 2005 is the model it belongs to",
                    "analytic",
                    "40 replicates of n = 30, s = 1, 5 samples each: within 7 of 29",
                ),
            ],
        },
        MemeticsGroup {
            id: "b".into(),
            label: "Transmission biases".into(),
            source: "Boyd and Richerson 1985; Henrich and Boyd 1998; Acerbi and Bentley 2014".into(),
            rules: strings(&[
                "A learner sees k demonstrators. With probability s (strength) it uses the bias; otherwise it copies one demonstrator chosen uniformly (unbiased).",
                "Conformist: the variant most common among the demonstrators (ties broken uniformly). For two variants and k = 3 the expected frequency of A is p + s p (1-p) (2p-1), Henrich and Boyd's conformity function with D = s.",
                "Anti-conformist: the variant least common among the demonstrators present (never an absent variant). For two variants and k = 3: p - 2 s p (1-p) (2p-1).",
                "Prestige or payoff: the variant of the demonstrator with the highest value (ties broken uniformly). Two variants, A with the strictly higher value: (1-s) p + s (1 - (1-p)^k).",
                "Content: the demonstrator is copied with probability proportional to its variant's attractiveness. If the learner sees the whole population, A with attractiveness a times B's: (1-s) p + s p a / (p a + 1 - p).",
                "meme-bias-choose is the chooser: one reporter that dispatches on the bias name (meme-bias-names); meme-bias-step makes a whole generation with innovation at rate mu.",
            ]),
            draws: strings(&[
                "unbiased: u, demonstrator floor (u k). One draw.",
                "the other four: u0; if u0 >= s, one more draw as unbiased. Else conformist and anti-conformist: no draw unless several variants tie, then one draw among them in order of first appearance; prestige: one draw among the tied demonstrators in demonstrator order, if several tie; content: one draw u, the first demonstrator at which the running total of attractiveness exceeds u times the total.",
                "meme-bias-step, per new agent: u1, a mutant if u1 < mu; else k draws for the demonstrators (old agents floor (u n)), then meme-bias-choose's draws.",
            ]),
            targets: vec![
                target(
                    "One learner's expected adoption of A with three demonstrators: conformist p + s p (1-p)(2p-1); anti-conformist p - 2 s p (1-p)(2p-1); prestige (1-s) p + s (1 - (1-p)^3); content (whole population) (1-s) p + s p a / (p a + 1 - p).",
                    "Henrich and Boyd 1998 (conformist); the others derived in memetics.nls from the rules",
                    "analytic",
                    "20000 learners each: conformist (p = 0.3 and 0.7, s = 0.8), anti-conformist (0.7 and 0.3, s = 0.5), prestige (0.3, s = 0.6), content (0.25, a = 3, s = 0.9): each within 0.015 of its formula",
                ),
                target(
                    "Biases change how fast the top-ranked variants turn over relative to neutral copying: conformity slows it, anti-conformity and content bias change it differently.",
                    "Acerbi and Bentley 2014",
                    "published",
                    "not tested here: it needs a model with innovation and a long run (the Transmission biases model)",
                ),
            ],
        },
        MemeticsGroup {
            id: "c".into(),
            label: "Axelrod dissemination of culture".into(),
            source: "Axelrod 1997; Klemm et al. 2003; Castellano, Fortunato and Loreto 2009; Nguyen et al. 2021".into(),
            rules: strings(&[
                "Agents on a lattice each have a culture of F features with q possible traits. A random agent picks a random neighbour; they interact with probability equal to the share of features on which they agree; if they interact (and differ somewhere) the first copies the neighbour's trait on one differing feature chosen uniformly.",
                "A region is a connected set of agents with identical cultures; a state is frozen when no neighbouring pair has an overlap strictly between 0 and 1.",
                "The social-influence variant (Nguyen et al. 2021) is not built: the survey does not state its rule (question 3).",
            ]),
            draws: strings(&[
                "meme-axelrod-step: u1, the agent floor (u1 n); u2, the neighbour floor (u2 deg); then meme-axelrod-interact: u3, interaction if u3 < overlap; if so and the cultures differ, u4, the feature floor (u4 differing) among the differing features in order. 3 or 4 draws (2 for an agent without neighbours). meme-axelrod-agent-step makes the same draws, so the same seed gives the same result.",
            ]),
            targets: vec![
                target(
                    "More traits per feature give more surviving regions: a monoculture for small q, nearly as many regions as agents for large q.",
                    "Axelrod 1997 (qualitative; his own region counts for 10 by 10 grids are from memory and not used)",
                    "published",
                    "6 by 6 grid, F = 5, 8 replicates each: mean regions 1 at q = 2, and increasing through q = 10, 30, 100 (the last at least 28 of 36)",
                ),
                target(
                    "30 by 30 grid, F = 5, q = 10: Axelrod's model averages 1.34 +- 0.06 frozen zones and about 74% of runs end in a monoculture (the survey's reading of Nguyen et al. 2021; their social-influence variant gives 8.0 +- 0.3).",
                    "Nguyen et al. 2021",
                    "published",
                    "not tested here (about 10^7 steps a run): a model can check it with meme-axelrod-agent-step and meme-axelrod-regions",
                ),
                target(
                    "A critical number of traits q_c separates monoculture from fragmentation, and cultural drift (noise) below a threshold of order 1/T keeps a monoculture.",
                    "Klemm et al. 2003; Castellano, Fortunato and Loreto 2009 (from memory)",
                    "from-memory",
                    "not tested here",
                ),
            ],
        },
        MemeticsGroup {
            id: "d".into(),
            label: "The naming game".into(),
            source: "Steels 1995; Baronchelli et al. 2006 (two papers); Baronchelli, Loreto and Steels 2008".into(),
            rules: strings(&[
                "Each agent holds an inventory of words. A speaker and a hearer are chosen. The speaker utters a word chosen uniformly from its inventory (inventing a new one if empty). If the hearer knows it, both keep only that word (success); otherwise the hearer adds it (failure).",
                "meme-ng-step-mixed: well-mixed population; meme-ng-step: the hearer is a random neighbour of the speaker.",
                "Time is counted in interactions.",
            ]),
            draws: strings(&[
                "meme-ng-step-mixed: u1, speaker floor (u1 n); u2, hearer h = floor (u2 (n-1)), then h + 1 if h >= speaker; then meme-ng-interact: u3, the word floor (u3 inventory size) if the inventory is not empty (none if it is). 2 or 3 draws.",
                "meme-ng-step: u1, speaker; u2, the hearer is neighbour floor (u2 deg); then as above.",
            ]),
            targets: vec![
                target(
                    "Well mixed: the time to convergence and the peak memory both scale as N^1.5 (N^(1+2/d) on a lattice of dimension d; about N^1.4 on networks).",
                    "Baronchelli et al. 2006, 2008; the survey (the mean-field exponent verified in an abstract search; the lattice and network exponents as the survey records them)",
                    "published",
                    "10 replicates for each N = 50, 100, 200, 400: fitted exponent of the peak memory in [1.25, 1.65] and of the convergence time in [1.15, 1.65]. The reference script finds finite-size effective exponents of 1.3 (time) and 1.45 (memory) for N up to 1600, rising toward 1.5; a single exponent below 1.5 at these sizes is expected",
                ),
            ],
        },
        MemeticsGroup {
            id: "e".into(),
            label: "Bounded confidence".into(),
            source: "Deffuant et al. 2000; Hegselmann and Krause 2002; Urbig, Lorenz and Herzberg 2008".into(),
            rules: strings(&[
                "Deffuant: two random agents meet; if their opinions differ by less than d, each moves toward the other by mu times the difference (both from the old values): xi + mu (xj - xi), xj + mu (xi - xj).",
                "Hegselmann-Krause: every agent at once takes the mean of the opinions within eps of its own (itself included, |xi - xj| <= eps).",
                "Only the plain versions. The relative-agreement variant is left out (its replication, Meadows and Cliff 2012, differed from the original). The behavior library's bounded-confidence paradigm is a different, damped Hegselmann-Krause update on agents; it is unchanged and independent of this one.",
            ]),
            draws: strings(&[
                "meme-deffuant-step: u1, agent i = floor (u1 n); u2, agent j = floor (u2 (n-1)), then j + 1 if j >= i. 2 draws. meme-deffuant-pair and meme-hk-update draw nothing.",
            ]),
            targets: vec![
                target(
                    "With opinions uniform on [0, 1], the number of clusters is about 1/(2 d) for small d, and one cluster (consensus) for d of about 0.3 and above (Deffuant); Hegselmann-Krause gives a comparable count for eps. Both from memory of the papers.",
                    "Deffuant et al. 2000; Hegselmann and Krause 2002; Urbig et al. 2008",
                    "from-memory",
                    "Deffuant, 100 agents, 6 replicates of 40000 steps, clusters of 5 or more agents: 1 at d = 0.5 (exactly), within 1 of 1/(2d) at d = 0.2 and 0.1. Hegselmann-Krause on 100 evenly spaced opinions: 1 cluster at eps = 0.3, 2 at 0.2, and within 2 of 1/(2 eps) at 0.15, 0.1 and 0.05",
                ),
            ],
        },
    ]
}

pub fn catalog() -> MemeticsCatalog {
    let reporters = vec![
        // helpers
        rep(
            "meme-pick-index",
            "helpers",
            &["m-n"],
            "number",
            "floor (u * n) for one u = random-float 1: an integer 0 to n - 1.",
            true,
        ),
        rep(
            "meme-uniform-item",
            "helpers",
            &["m-xs"],
            "item",
            "An item chosen uniformly; one draw.",
            true,
        ),
        rep(
            "meme-tie-break",
            "helpers",
            &["m-xs"],
            "item",
            "The only item, or one chosen uniformly (a draw only if several).",
            true,
        ),
        rep(
            "meme-as-list",
            "helpers",
            &["m-x"],
            "list",
            "A list or an agentset as a list.",
            false,
        ),
        rep(
            "meme-in-order-sum",
            "helpers",
            &["m-xs"],
            "number",
            "The sum by one running total in list order.",
            false,
        ),
        rep(
            "meme-counts",
            "helpers",
            &["m-xs"],
            "list of [variant count]",
            "Variant counts in order of first appearance.",
            false,
        ),
        rep(
            "meme-richness",
            "helpers",
            &["m-xs"],
            "number",
            "The number of distinct variants.",
            false,
        ),
        rep(
            "meme-heterozygosity",
            "helpers",
            &["m-xs"],
            "number",
            "1 minus the sum of squared variant frequencies.",
            false,
        ),
        rep(
            "meme-ewens-expected-variants",
            "helpers",
            &["m-n", "m-theta"],
            "number",
            "Ewens: the sum over i = 0 to n-1 of theta / (theta + i).",
            false,
        ),
        rep(
            "meme-wf-expected-heterozygosity",
            "helpers",
            &["m-n", "m-mu"],
            "number",
            "The long-run expected meme-heterozygosity of a Wright-Fisher population.",
            false,
        ),
        // (a)
        rep(
            "meme-wf-step",
            "a",
            &["m-variants", "m-mu", "m-next"],
            "list",
            "One Wright-Fisher generation: (list new-variants next).",
            true,
        ),
        rep(
            "meme-moran-step",
            "a",
            &["m-variants", "m-mu", "m-next"],
            "list",
            "One Moran step: (list new-variants next).",
            true,
        ),
        rep(
            "meme-copy-error",
            "a",
            &["m-value", "m-abs-sd", "m-weber"],
            "number",
            "x + z (abs-sd + weber |x|), z = random-normal 0 1.",
            true,
        ),
        rep(
            "meme-wf-step-values",
            "a",
            &["m-values", "m-abs-sd", "m-weber"],
            "list",
            "One Wright-Fisher generation of numeric values, each copied with error.",
            true,
        ),
        // (b)
        rep(
            "meme-bias-names",
            "b",
            &[],
            "list",
            "The chooser's items: unbiased, conformist, anti-conformist, prestige, content.",
            false,
        ),
        rep(
            "meme-bias-choose",
            "b",
            &["m-bias", "m-demos", "m-vals", "m-s"],
            "variant",
            "The variant one learner adopts from the demonstrators' variants with the named bias at strength s.",
            true,
        ),
        rep(
            "meme-bias-step",
            "b",
            &[
                "m-bias",
                "m-variants",
                "m-vals",
                "m-k",
                "m-s",
                "m-mu",
                "m-next",
            ],
            "list",
            "One generation with a bias and innovation: (list new-variants next).",
            true,
        ),
        rep(
            "meme-conformist-expected",
            "b",
            &["m-p", "m-s"],
            "number",
            "p + s p (1-p) (2p-1): two variants, three demonstrators.",
            false,
        ),
        rep(
            "meme-anticonformist-expected",
            "b",
            &["m-p", "m-s"],
            "number",
            "p - 2 s p (1-p) (2p-1): two variants, three demonstrators.",
            false,
        ),
        rep(
            "meme-prestige-expected",
            "b",
            &["m-p", "m-s", "m-k"],
            "number",
            "(1-s) p + s (1 - (1-p)^k) when A has the strictly higher value.",
            false,
        ),
        rep(
            "meme-content-expected",
            "b",
            &["m-p", "m-a", "m-s"],
            "number",
            "(1-s) p + s p a / (p a + 1 - p) when the learner sees the whole population.",
            false,
        ),
        // (c)
        rep(
            "meme-axelrod-overlap",
            "c",
            &["m-a", "m-b"],
            "number",
            "The share of features on which two cultures agree.",
            false,
        ),
        rep(
            "meme-axelrod-interact",
            "c",
            &["m-a", "m-b"],
            "list",
            "Agent a's new culture after meeting b.",
            true,
        ),
        rep(
            "meme-axelrod-step",
            "c",
            &["m-cultures", "m-nbrs"],
            "list",
            "One step on a list of cultures and neighbour-index lists.",
            true,
        ),
        rep(
            "meme-axelrod-agent-step",
            "c",
            &["m-agents", "m-nbr-fn", "m-get", "m-set"],
            "",
            "The same step on agents, through a neighbour reporter, a getter and a setter.",
            true,
        ),
        rep(
            "meme-axelrod-regions",
            "c",
            &["m-cultures", "m-nbrs"],
            "number",
            "The number of connected sets of identical cultures.",
            false,
        ),
        rep(
            "meme-axelrod-active-links",
            "c",
            &["m-cultures", "m-nbrs"],
            "number",
            "Ordered neighbour pairs with overlap above 0 and below 1.",
            false,
        ),
        // (d)
        rep(
            "meme-ng-interact",
            "d",
            &["m-s", "m-h", "m-next"],
            "list",
            "One speaker-hearer interaction: (list speaker hearer next success?).",
            true,
        ),
        rep(
            "meme-ng-apply",
            "d",
            &["m-inv", "m-sp", "m-hr", "m-next"],
            "list",
            "meme-ng-interact on two agents of an inventory list: (list inventories next success?).",
            true,
        ),
        rep(
            "meme-ng-step",
            "d",
            &["m-inv", "m-nbrs", "m-next"],
            "list",
            "One step with a hearer among the speaker's neighbours.",
            true,
        ),
        rep(
            "meme-ng-step-mixed",
            "d",
            &["m-inv", "m-next"],
            "list",
            "One step in a well-mixed population.",
            true,
        ),
        rep(
            "meme-ng-total-words",
            "d",
            &["m-inv"],
            "number",
            "The words held in all (the memory).",
            false,
        ),
        rep(
            "meme-ng-distinct-words",
            "d",
            &["m-inv"],
            "number",
            "The number of different words.",
            false,
        ),
        rep(
            "meme-ng-converged?",
            "d",
            &["m-inv"],
            "boolean",
            "True when every agent holds the same single word.",
            false,
        ),
        // (e)
        rep(
            "meme-deffuant-pair",
            "e",
            &["m-xi", "m-xj", "m-d", "m-mu"],
            "list",
            "The two opinions after a Deffuant meeting.",
            false,
        ),
        rep(
            "meme-deffuant-step",
            "e",
            &["m-xs", "m-d", "m-mu"],
            "list",
            "One Deffuant step on a list of opinions.",
            true,
        ),
        rep(
            "meme-hk-update",
            "e",
            &["m-xs", "m-eps"],
            "list",
            "One Hegselmann-Krause update of all opinions.",
            false,
        ),
        rep(
            "meme-hk-mean",
            "e",
            &["m-xi", "m-xs", "m-eps"],
            "number",
            "The mean of the opinions within eps of xi.",
            false,
        ),
        rep(
            "meme-bc-cluster-sizes",
            "e",
            &["m-xs", "m-tol"],
            "list",
            "Cluster sizes of sorted opinions, a new cluster wherever the gap exceeds tol.",
            false,
        ),
        rep(
            "meme-bc-clusters",
            "e",
            &["m-xs", "m-tol"],
            "number",
            "The number of clusters.",
            false,
        ),
    ];
    MemeticsCatalog {
        id: "memetics".into(),
        label: "Memetics: cultural-transmission rules".into(),
        description: "The copying core that cultural-transmission models share, as plain NetLogo reporters over lists passed in: neutral copying with mutation, transmission biases with a chooser, Axelrod's dissemination of culture, the naming game and bounded confidence. 'Memetics' means cultural transmission, not memetic algorithms.".into(),
        file: NLS_FILE.into(),
        references: references(),
        groups: groups(),
        reporters,
        method: vec![
            "Every rule takes the population's state as arguments (a list of variants, of cultures, of word inventories, of opinions) and reports the new state; the library holds no state.".into(),
            "Random numbers come from the caller's generator. Every discrete choice is floor (u * n) of one random-float 1 and every probability test is u < p, so a rule's draws are a plain sequence of doubles that another program can replay; the group's `draws` say in what order. The copying error draws one random-normal 0 1.".into(),
            "Every sum is a running total in list order (never sum or mean), so the order of floating-point additions is part of each rule. The only operations are arithmetic, floor, abs and comparison (and one random-normal in the copying error): no power operator, logarithm or trigonometry, so the numbers do not depend on a platform's maths library.".into(),
            "Ensemble targets are means over seeded replicates with a stated tolerance; none is a claim about a single run.".into(),
        ],
        limits: vec![
            "Lists are rebuilt on every step, so a step costs time in proportion to the population; meme-axelrod-agent-step changes one agent in place.".into(),
            "The social-influence variant of Axelrod's model, the relative-agreement variant of bounded confidence, networks other than the neighbour lists a model passes, and time-structured transmission (seriation, demography, iterated learning) are not here.".into(),
            "The survey marks some citations as from memory (Axelrod's own region counts, Klemm's critical q_c, the naming game's lattice and network exponents, the classic genetics papers): they carry that mark here.".into(),
        ],
    }
}

/// The text of `memetics.nls`.
pub fn generate_nls() -> String {
    NLS.to_owned()
}

/// Adds `__includes [ "memetics.nls" ]` to the model's code.
pub fn include_in_code(code: &str) -> String {
    library::include_in_code::<Memetics>(code)
}

/// Writes `memetics.nls` into `dir`, renaming the file's locals that clash with names in the
/// model that includes it, and registering it in `logos.toml` if the folder is a project.
pub fn write_files(dir: &Path) -> Result<Vec<AddedFile>, CallError> {
    library::write_files::<Memetics>(dir)
}

pub(crate) fn entries() -> Vec<Entry> {
    library::entries::<Memetics>()
}

/// The memetics library, for the shared capabilities in [`crate::library`].
pub struct Memetics;

impl Library for Memetics {
    const FILE: &'static str = NLS_FILE;
    const FILE_DESCRIPTION: &'static str =
        "NetLogo 7.0.4 memetics (cultural-transmission) reporters";
    const LIST_NAME: &'static str = "memetics.list";
    const LIST_DESCRIPTION: &'static str = "Describe the memetics library: cultural-transmission update rules (neutral copying, transmission biases, Axelrod dissemination, the naming game, bounded confidence) as plain NetLogo reporters, with their references, rules, random draws, published targets and limits.";
    const READ_NAME: &'static str = "memetics.read";
    const READ_DESCRIPTION: &'static str =
        "Read whether the model has memetics.nls beside it and includes it.";
    const APPLY_NAME: &'static str = "memetics.apply";
    const APPLY_DESCRIPTION: &'static str = "Add the memetics library to a model: write memetics.nls beside it and add it to the model's __includes. It adds no variables or widgets; the model calls the meme- reporters (meme-wf-step, meme-bias-choose, meme-axelrod-step, meme-ng-step-mixed, meme-deffuant-step and the others).";
    const APPLY_SUMMARY: &'static str = "Add the memetics (cultural transmission) library";
    type Catalog = MemeticsCatalog;
    type State = MemeticsState;
    type ApplyOutput = MemeticsApplyOutput;

    fn catalog() -> MemeticsCatalog {
        self::catalog()
    }

    fn nls() -> String {
        generate_nls()
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct MemeticsState {
    /// Whether `memetics.nls` is beside the model.
    pub present: bool,
    /// Whether the model's code includes it.
    pub included: bool,
}

impl From<Presence> for MemeticsState {
    fn from(p: Presence) -> Self {
        Self {
            present: p.present,
            included: p.included,
        }
    }
}

#[derive(Debug, Clone, Serialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct MemeticsApplyOutput {
    pub files: Vec<AddedFile>,
    pub change: Change,
    pub summary: String,
}

impl From<Applied> for MemeticsApplyOutput {
    fn from(a: Applied) -> Self {
        Self {
            files: a.files,
            change: a.change,
            summary: a.summary,
        }
    }
}

//! Economics paradigms (`economics-paradigms.nls`): five independent groups of plain NetLogo
//! 7.0.4 reporters for models of finance, trade credit and misreporting. See
//! `docs/economics-library.md` for the sources, the method and the checks.
//!
//! Like the noise-color and fire-spread libraries it has no settings file: the forms are fixed
//! and the model passes everything in as arguments, so applying it writes one file and adds one
//! include. The file declares no globals, breeds or variables, and every name it defines starts
//! `ecp-`. The five groups are separate "paradigms" in the catalog (a model can use one without the
//! others); they share only the in-order sum `ecp-sum`. A form printed in a cited paper is marked
//! `published`; a form built for this library is marked `constructed` and is not attributed to
//! the papers. `verify` marks values read only through a summarizing fetch tool.
//!
//! The file is not the Circular Financing model's `economics.nls` (whose names start `econ-`).

use std::path::Path;

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

use crate::behavior::AddedFile;
use crate::edit::Change;
use crate::library::{self, Applied, Library, Presence};
use crate::{CallError, Entry};

pub const NLS_FILE: &str = "economics-paradigms.nls";
const NLS: &str = include_str!("economics_paradigms.nls");

pub const REF_BECKER: &str = "Becker, G. S. (1968). Crime and punishment: An economic approach. Journal of Political Economy, 76(2), 169-217. (The trade-off: gain against detection probability times penalty. Read through secondary summaries only.)";
pub const REF_BATTISTON: &str = "Battiston, S., Delli Gatti, D., Gallegati, M., Greenwald, B., & Stiglitz, J. E. (2007). Credit chains and bankruptcy propagation in production networks. Journal of Economic Dynamics and Control, 31(6), 2061-2084. (Equations 9-15 and 26-30; section 4.1 parameters.)";
pub const REF_KIYOTAKI_MOORE: &str = "Kiyotaki, N., & Moore, J. (1997). Credit cycles. Journal of Political Economy, 105(2), 211-248. (Equation 3, the collateral constraint; equations 7, 13a, 16 and 18.)";
pub const REF_ARSLAN: &str = "Arslan, I., Caverzasi, E., Gallegati, M., & Duman, A. S. (2016). Long term impacts of bank behavior on financial stability: an agent based modeling approach. Journal of Artificial Societies and Social Simulation, 19(1), 11. (CAR* 0.12, credit capacity, credit demand, recovery rate; read through a summarizing fetch tool, check at the source.)";

/// One reporter of a paradigm.
#[derive(Debug, Clone, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct EconomicsReporter {
    pub name: String,
    pub arguments: Vec<String>,
    pub returns: String,
    pub description: String,
    /// `published` (a form printed in a cited paper) or `constructed` (built for this library).
    pub source: String,
    /// Whether it draws from the caller's random-number generator.
    pub draws_random_numbers: bool,
}

fn rep(
    name: &str,
    arguments: &[&str],
    returns: &str,
    source: &str,
    description: &str,
) -> EconomicsReporter {
    EconomicsReporter {
        name: name.into(),
        arguments: arguments.iter().map(|s| (*s).into()).collect(),
        returns: returns.into(),
        description: description.into(),
        source: source.into(),
        draws_random_numbers: false,
    }
}

fn draws(mut r: EconomicsReporter) -> EconomicsReporter {
    r.draws_random_numbers = true;
    r
}

/// One of the five paradigms: usable without the others.
#[derive(Debug, Clone, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct EconomicsParadigm {
    pub id: String,
    pub label: String,
    /// `published form`, `constructed`, or `published form with constructed parts`.
    pub status: String,
    pub description: String,
    pub references: Vec<String>,
    pub reporters: Vec<EconomicsReporter>,
    pub method: Vec<String>,
    /// Values or forms to check at the source (read only through a summarizing fetch tool).
    pub verify: Vec<String>,
    pub limits: Vec<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct EconomicsCatalog {
    pub id: String,
    pub label: String,
    pub description: String,
    pub file: String,
    pub paradigms: Vec<EconomicsParadigm>,
}

fn strings(v: &[&str]) -> Vec<String> {
    v.iter().map(|s| (*s).into()).collect()
}

fn reporting() -> EconomicsParadigm {
    EconomicsParadigm {
        id: "strategic-reporting".into(),
        label: "Strategic or deceptive reporting with detection risk".into(),
        status: "published form with constructed parts".into(),
        description: "An agent that can overstate what it reports weighs the gain against the chance of being detected times the loss (a penalty and a loss of reputation), and holds beliefs about whether its partners report honestly. The trade-off is Becker's; the detection function, the reputation update and the beliefs are constructed.".into(),
        references: strings(&[REF_BECKER]),
        reporters: vec![
            rep("ecp-detect-probability", &["base", "slope", "stock", "scale"], "number", "constructed", "min(1, max(0, base + slope * stock / max(1e-9, scale))): detection probability rising with the stock of undetected overstatement over a scale such as trailing reported revenue."),
            rep("ecp-expected-penalty", &["p", "penalty"], "number", "published", "Becker's expected punishment: detection probability times penalty."),
            rep("ecp-misreport-value", &["gain", "p", "penalty"], "number", "published", "Becker's trade-off: gain minus the expected punishment."),
            rep("ecp-overstatement-value", &["share", "revenue", "tax", "stock", "base", "slope", "scale", "penalty-rate", "reputation-cost"], "number", "constructed", "The value of overstating by share of revenue: (1 - tax) * share * revenue minus p * (penalty-rate * stock after + reputation-cost), with p from ecp-detect-probability on the stock after."),
            rep("ecp-detected?", &["p", "u"], "boolean", "constructed", "u < p, for a uniform draw u the caller supplies (keeps the draw in the model)."),
            draws(rep("ecp-draw-detection", &["p"], "boolean", "constructed", "random-float 1 < p, from the caller's generator.")),
            rep("ecp-reputation-update", &["rep", "detected?", "loss", "recovery"], "number", "constructed", "After a detection rep * (1 - loss); otherwise rep recovers the share recovery of its distance to 1."),
            rep("ecp-belief-new", &["prior-honest", "prior-dishonest"], "list", "constructed", "A belief about a partner as counts [honest dishonest] (a Beta prior's counts)."),
            rep("ecp-belief-update", &["belief", "honest?"], "list", "constructed", "Adds one observation to the counts."),
            rep("ecp-belief-fade", &["belief", "keep"], "list", "constructed", "Both counts times keep (forgetting)."),
            rep("ecp-belief-honest", &["belief"], "number", "constructed", "honest / (honest + dishonest); an error if the counts add to zero."),
            rep("ecp-best-index", &["values"], "number", "constructed", "The position of the largest value (the first if tied): a choice among options by their values."),
        ],
        method: strings(&[
            "Gain from overstating o of revenue R: (1 - tax) * o * R.",
            "Stock after: stock + o * R. Detection probability p from the stock after, per period.",
            "Loss on detection: penalty-rate * stock after + reputation-cost. Value = gain - p * loss (Becker's gain - p * f).",
            "The caller draws the detection (ecp-draw-detection, or its own uniform with ecp-detected?), then updates reputation and the partners' beliefs.",
        ]),
        verify: strings(&["Becker (1968): read through secondary summaries; the article itself was not read, so check the exact form there."]),
        limits: strings(&[
            "The detection function, the reputation update and the Beta-count beliefs are constructed, not taken from a paper.",
            "Penalty and reputation magnitudes are the model's; Karpoff, Lee and Martin (2008) is a calibration anchor in the doc, not used by the code.",
        ]),
    }
}

fn ties() -> EconomicsParadigm {
    EconomicsParadigm {
        id: "directed-ties".into(),
        label: "Directed cross-breed ties whose decisions read the other side's state".into(),
        status: "constructed".into(),
        description: "Reporters for an agent on one end of directed ties (supplier to customer, lender to borrower) to read the state of the agents on the other end and decide from it. The model declares its own directed link breed; the reporters take the partners as an agentset and a getter as an anonymous reporter.".into(),
        references: vec![],
        reporters: vec![
            rep("ecp-partner-values", &["partners", "getter"], "list", "constructed", "The getter's value for each partner, in who order. getter is [ p -> [capital] of p ]."),
            rep("ecp-weighted-mean", &["values", "weights"], "number", "constructed", "Sum of v * w over sum of w, in list order; 0 if the weights add to zero."),
            rep("ecp-share-at-least", &["values", "threshold"], "number", "constructed", "The share of the values at or above the threshold."),
            rep("ecp-gate", &["values", "threshold"], "list", "constructed", "1 where the partner's state is at least the threshold, else 0."),
            rep("ecp-scale-by-partner", &["amount", "state", "reference"], "number", "constructed", "amount * min(1, max(0, state / reference))."),
            draws(rep("ecp-assign-partners", &["sources", "targets", "k"], "list of [source target]", "constructed", "For each source in who order, k different targets at random; the model creates the links from the pairs.")),
        ],
        method: strings(&[
            "Name the partners: out-link-neighbors or in-link-neighbors of a directed link breed, or any agentset.",
            "Read the other side's state with ecp-partner-values and a getter; aggregate it (weighted mean, share above a threshold, a gate).",
            "Decide from the result: for example, lend only to borrowers whose liquidity passes the gate.",
        ]),
        verify: vec![],
        limits: strings(&[
            "No link breed is declared: the model's own directed breed carries the ties and their weights.",
            "Nothing here is a published paradigm; it is a pattern with small checked helpers.",
        ]),
    }
}

fn payoffs() -> EconomicsParadigm {
    EconomicsParadigm {
        id: "true-and-reported-payoff".into(),
        label: "A true and a reported payoff in the observe step".into(),
        status: "constructed".into(),
        description: "An agent that misreports earns a true payoff and shows a reported one. A learning rule given the reported payoff learns from the misreport. These reporters keep the two apart, state which one is learned (the basis, documented in the record), and give the gap.".into(),
        references: vec![],
        reporters: vec![
            rep("ecp-payoff-record", &["true-payoff", "reported-payoff", "basis"], "list [true reported learned basis]", "constructed", "basis \"true\" or \"reported\" picks the learned payoff; any other basis is an error."),
            rep("ecp-true-payoff", &["rec"], "number", "constructed", "The true payoff of a record."),
            rep("ecp-reported-payoff", &["rec"], "number", "constructed", "The reported payoff of a record."),
            rep("ecp-learned-payoff", &["rec"], "number", "constructed", "The payoff the learning rule is given."),
            rep("ecp-payoff-gap", &["rec"], "number", "constructed", "Reported minus true."),
            rep("ecp-total-gap", &["recs"], "number", "constructed", "The gaps of a list of records, added in list order."),
            rep("ecp-percent-of", &["x", "baseline"], "number", "constructed", "100 * x / baseline, so money-size payoffs fit rules whose parameters assume payoffs near 1 to 100; an error if the baseline is zero."),
        ],
        method: strings(&[
            "In the observe step build rec = ecp-payoff-record true reported basis.",
            "Pass ecp-learned-payoff rec to the learning rule (for example the behavior library's observe command).",
            "Keep rec for output; ecp-payoff-gap says what the misreport added.",
        ]),
        verify: vec![],
        limits: strings(&[
            "A generic rule-piece: it does not change the behavior library, which still learns from the one payoff it is given.",
        ]),
    }
}

fn battiston() -> EconomicsParadigm {
    EconomicsParadigm {
        id: "credit-chain-bankruptcy".into(),
        label: "Credit-chain bankruptcy and its propagation (Battiston et al. 2007)".into(),
        status: "published form with constructed parts".into(),
        description: "Firms in levels, goods flowing down and money flowing up on full trade credit: a firm is paid only after its customers, and a bankrupt customer pays nothing that period, so a failure propagates up to its suppliers. Profit, net worth, the bankruptcy test, the critical price and the bankruptcy probability are the paper's.".into(),
        references: strings(&[REF_BATTISTON]),
        reporters: vec![
            rep("ecp-bat-parameter", &["name"], "number", "published", "The section 4.1 parameters by name: delta-p 0.2, q 0.02, c-s 0.35, c-r 0.35, tau 3, a-init 1, y-init 1, a-entry-share 0.1, b 0.2, rho 0.97, theta 1; scenario 3: eta-loc 1.25, eta-glob 0.75."),
            draws(rep("ecp-bat-prices", &["n", "delta"], "list", "published", "n prices uniform on [1 - delta, 1 + delta].")),
            rep("ecp-bat-costs", &["cs", "cr", "qs", "us", "ys", "expected-output"], "list [supply resource total]", "published", "Eqs. 9-12: c-s * the sum of Q u Y over suppliers, plus c-r * expected output."),
            rep("ecp-bat-profit", &["price", "paid-output", "cost"], "number", "published", "Eq. 13: u * paid output - cost."),
            rep("ecp-bat-net-worth", &["a", "profit", "rho"], "number", "published", "Eq. 14: rho * A + profit."),
            rep("ecp-bat-bankrupt?", &["profit", "a", "b"], "boolean", "published", "Eq. 15: profit / A < -b. A <= 0 is bankrupt by convention (constructed)."),
            rep("ecp-bat-critical-price", &["a", "cost", "paid-output", "b"], "number", "published", "u* = (-b A + C) / paid output."),
            rep("ecp-bat-bankruptcy-probability", &["ustar", "delta"], "number", "published", "Eq. 27: (u* - 1 + delta) / (2 delta), held to 0..1 (the clamp is constructed)."),
            rep("ecp-bat-critical-price-adaptive", &["cs", "cr", "b", "theta"], "number", "published", "Eq. 29: (c-r - b / theta) + c-s: the same for every firm, so no propagation."),
            rep("ecp-bat-chain", &["a", "u", "flows", "levels", "own-costs", "cs", "b"], "list of [paid revenue cost profit bankrupt?]", "constructed", "One period of a chain settled from the highest level down, with the paper's eqs. 13 and 15 for each firm."),
            rep("ecp-bat-next-net-worths", &["a", "results", "rho"], "list", "published", "Eq. 14 for every firm of a chain result."),
            rep("ecp-bat-failures", &["results"], "number", "constructed", "The number of bankrupt firms in a chain result."),
        ],
        method: strings(&[
            "Settle the firms from the highest level (retailers) down: a firm's paid output is what it delivered to customers that did not fail, or to final demand.",
            "revenue = u * paid output; cost = c-s * sum of u_k * units from each supplier k + the firm's own cost; profit = revenue - cost (eq. 13).",
            "Fail if profit / A < -b (eq. 15). A failed firm pays nothing, which lowers its suppliers' paid output and profit.",
            "Net worth next period = rho * A + profit (eq. 14).",
        ]),
        verify: strings(&["The exact right-hand side of eq. 24 (the growth condition) was not read and is not implemented.", "Numbers of individual equations inside the range 26-30 other than 27 and 29 were not separately identified."]),
        limits: strings(&[
            "Inactivity for tau periods and replacement of failed firms with entry net worth are not included (the model decides what a failed firm becomes); tau and the entry share are given as parameters only.",
            "Eq. 16 (non-adaptive resource costs), the order rules 17-19 and the interest-cost feedback of eq. 32 are not implemented; the chain takes deliveries as given.",
            "ecp-bat-chain is a reading of the paper's mechanism for given flows, prices and levels, not the paper's whole simulation.",
        ]),
    }
}

fn collateral() -> EconomicsParadigm {
    EconomicsParadigm {
        id: "collateral-borrowing".into(),
        label: "Collateral-constrained borrowing (Kiyotaki and Moore 1997) with a lender capital-adequacy rule (Arslan et al. 2016)".into(),
        status: "published form with constructed parts".into(),
        description: "A borrower may borrow no more than the value of its collateral next period over the gross rate: R b <= q' k (with a haircut, (1 - tau) q' k). Lenders separately lend only up to capital / CAR* minus loans. Also the land demand, price and dynamic multiplier of Kiyotaki and Moore, and the pro rata sharing of a lending pool.".into(),
        references: strings(&[REF_KIYOTAKI_MOORE, REF_ARSLAN]),
        reporters: vec![
            rep("ecp-km-limit", &["q-next", "k", "r", "haircut"], "number", "published", "Eq. 3 (and the p. 221 haircut form): the most borrowable, (1 - haircut) q' k / R."),
            rep("ecp-km-allows?", &["b", "r", "q-next", "k", "haircut"], "boolean", "published", "R b <= (1 - haircut) q' k."),
            rep("ecp-km-price-capitalized", &["u", "r"], "number", "published", "From eq. 13a, (R - 1) / R q* = u*: q = R / (R - 1) u. Its use as a one-line collateral price is constructed."),
            rep("ecp-km-user-cost", &["q", "q-next", "r"], "number", "published", "Eqs. 7 and 12: u = q - q' / R."),
            rep("ecp-km-demand", &["a", "q", "q-next", "r", "k-prev", "b-prev"], "number", "published", "Eq. 7: k = [(a + q) k(-1) - R b(-1)] / (q - q' / R)."),
            rep("ecp-km-persistence", &["eta", "r"], "number", "published", "Eq. 16: 1 / (1 - eta / (R (1 + eta)))."),
            rep("ecp-km-response", &["delta", "eta", "r"], "number", "published", "Eq. 18: the response of the asset held at the shock date."),
            rep("ecp-arslan-parameter", &["name"], "number", "published", "Table 5 by name: car-star 0.12, recovery 0.5, lqlim 0.4."),
            rep("ecp-car-capacity", &["capital", "loans", "car-star"], "number", "published", "Credit capacity capital / CAR* - loans (eq. 13)."),
            rep("ecp-lending-pool", &["capacities", "cap"], "number", "constructed", "The sum of the capacities that are not negative, held to cap."),
            rep("ecp-credit-request", &["target", "ceiling", "debt", "due"], "number", "constructed", "max(0, min(target, ceiling) - (debt - due)); with no ceiling it is Arslan's eq. 6."),
            rep("ecp-pro-rata", &["requests", "pool"], "list", "constructed", "Each request in full if the pool covers them, otherwise times pool / total."),
            rep("ecp-loss-given-default", &["exposure", "recovery"], "number", "constructed", "(1 - recovery) * exposure, with Arslan's recovery rate RR."),
        ],
        method: strings(&[
            "Per borrower: ceiling = ecp-km-limit q' k R haircut (q' a one-step expectation such as the current price is constructed).",
            "request = ecp-credit-request target ceiling debt due.",
            "Per lender: capacity = ecp-car-capacity capital loans 0.12; pool = ecp-lending-pool of the capacities and the outside limit.",
            "Share the pool with ecp-pro-rata. Only the pool and the shares use the capital-adequacy rule; the ceiling uses the collateral.",
        ]),
        verify: strings(&[
            "Arslan et al. 2016: CAR* 0.12, RR 0.5, lqlim 0.4 (Table 5), eq. 13 (section 2.12) and eq. 6 (section 2.4) read through a summarizing fetch tool; confirm at the source. The liquidity test (eq. 10, with an absolute value as read) is not implemented.",
        ]),
        limits: strings(&[
            "Kiyotaki and Moore's credit-chain section (III on) was not read and is not implemented.",
            "Prices are inputs: no market clearing or land-price dynamics are built; ecp-km-demand and ecp-km-response give single equations.",
        ]),
    }
}

pub fn catalog() -> EconomicsCatalog {
    EconomicsCatalog {
        id: "economics".into(),
        label: "Economics paradigms: strategic reporting, directed ties, true and reported payoffs, credit chains, collateral borrowing".into(),
        description: "Five independent groups of NetLogo reporters (all names start ecp-) for models of finance and trade credit. Numbers are the same in every engine: only + - * / min max and comparisons are used.".into(),
        file: NLS_FILE.into(),
        paradigms: vec![reporting(), ties(), payoffs(), battiston(), collateral()],
    }
}

/// The text of `economics-paradigms.nls`.
pub fn generate_nls() -> String {
    NLS.to_owned()
}

/// Adds `__includes [ "economics-paradigms.nls" ]` to the model's code.
pub fn include_in_code(code: &str) -> String {
    library::include_in_code::<Economics>(code)
}

/// Writes `economics-paradigms.nls` into `dir`, renaming the file's locals that clash with names
/// in the model that includes it, and registering it in `logos.toml` if the folder is a project.
pub fn write_files(dir: &Path) -> Result<Vec<AddedFile>, CallError> {
    library::write_files::<Economics>(dir)
}

pub(crate) fn entries() -> Vec<Entry> {
    library::entries::<Economics>()
}

/// The economics paradigms library, for the shared capabilities in [`crate::library`].
pub struct Economics;

impl Library for Economics {
    const FILE: &'static str = NLS_FILE;
    const FILE_DESCRIPTION: &'static str = "NetLogo 7.0.4 economics paradigm reporters";
    const LIST_NAME: &'static str = "economics.list";
    const LIST_DESCRIPTION: &'static str = "Describe the economics paradigms library: five independent groups of NetLogo reporters (strategic reporting with detection risk, directed cross-breed ties, true and reported payoffs, credit-chain bankruptcy after Battiston et al. 2007, collateral-constrained borrowing after Kiyotaki and Moore 1997 with Arslan et al. 2016's capital-adequacy rule), with references, reporters, method and limits.";
    const READ_NAME: &'static str = "economics.read";
    const READ_DESCRIPTION: &'static str =
        "Read whether the model has economics-paradigms.nls beside it and includes it.";
    const APPLY_NAME: &'static str = "economics.apply";
    const APPLY_DESCRIPTION: &'static str = "Add the economics paradigms library to a model: write economics-paradigms.nls beside it and add it to the model's __includes. It adds no variables or widgets; the model calls the ecp- reporters of the groups it wants.";
    const APPLY_SUMMARY: &'static str = "Add the economics paradigms library";
    type Catalog = EconomicsCatalog;
    type State = EconomicsState;
    type ApplyOutput = EconomicsApplyOutput;

    fn catalog() -> EconomicsCatalog {
        self::catalog()
    }

    fn nls() -> String {
        generate_nls()
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct EconomicsState {
    /// Whether `economics-paradigms.nls` is beside the model.
    pub present: bool,
    /// Whether the model's code includes it.
    pub included: bool,
}

impl From<Presence> for EconomicsState {
    fn from(p: Presence) -> Self {
        Self {
            present: p.present,
            included: p.included,
        }
    }
}

#[derive(Debug, Clone, Serialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct EconomicsApplyOutput {
    pub files: Vec<AddedFile>,
    pub change: Change,
    pub summary: String,
}

impl From<Applied> for EconomicsApplyOutput {
    fn from(a: Applied) -> Self {
        Self {
            files: a.files,
            change: a.change,
            summary: a.summary,
        }
    }
}

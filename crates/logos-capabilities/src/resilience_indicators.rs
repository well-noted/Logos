//! Resilience indicators (`resilience-indicators.nls`): early-warning signals of tipping points
//! (critical slowing down) written as plain NetLogo 7.0.4 reporters, for models that watch a
//! series, or several series of one system, for the signs that it is losing resilience.
//!
//! Like the noise-color library it has no settings file: the methods are fixed (the header of
//! `resilience_indicators.nls` states each one, with the order of every sum) and the model passes
//! its data in as arguments, so applying it writes one file and adds one include. Its names all
//! start `ews-`. Only the statistical signals of O'Brien et al. (2022) are built (the `uniEWS`
//! and `multiEWS` parts of the R package EWSmethods); its EWSNet deep-learning model is not.
//! See `docs/resilience-indicators-library.md` for the sources, the formulas chosen and the checks.

use std::path::Path;

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

use crate::behavior::AddedFile;
use crate::edit::Change;
use crate::library::{self, Applied, Library, Presence};
use crate::{CallError, Entry};

pub const NLS_FILE: &str = "resilience-indicators.nls";
const NLS: &str = include_str!("resilience_indicators.nls");

/// The published sources of the methods, in the form the Info tab cites them.
pub const REFERENCES: &[&str] = &[
    "O'Brien, D. A., Deb, S., Sidheekh, S., Krishnan, N. C., Dutta, P. S., & Clements, C. F. (2022). EWSmethods: an R package to forecast tipping points at the community level using early warning signals and machine learning models. EcoEvoRxiv preprint (posted 10 November 2022). (The list of indicators, the rolling and expanding windows, the composite and the consecutive-signal rule. Only the statistical signals are built here, not EWSNet.)",
    "Dakos, V., Carpenter, S. R., Brock, W. A., Ellison, A. M., Guttal, V., Ives, A. R., Kefi, S., Livina, V., Seekell, D. A., van Nes, E. H., & Scheffer, M. (2012). Methods for detecting early warnings of critical transitions in time series illustrated using simulated ecological data. PLoS ONE, 7(7), e41010. (The univariate indicators and the rolling window with Kendall's tau. Read only through citations: its definitions were not retrievable when this was built.)",
    "Drake, J. M., & Griffen, B. D. (2010). Early warning signals of extinction in deteriorating environments. Nature, 467, 456-459. (The expanding window, standardized by its own earlier mean and SD.)",
    "Weinans, E., Quax, R., van Nes, E. H., & van de Leemput, I. A. (2021). Evaluating the performance of multivariate indicators of resilience loss. Scientific Reports, 11, 9148. (The multivariate indicators. Its definitions were not retrievable when this was built: the forms here are stated in the doc.)",
    "Scheffer, M., Bascompte, J., Brock, W. A., Brovkin, V., Carpenter, S. R., Dakos, V., Held, H., van Nes, E. H., Rietkerk, M., & Sugihara, G. (2009). Early-warning signals for critical transitions. Nature, 461, 53-59. (Critical slowing down.)",
    "Switzer, P., & Green, A. A. (1984). Min/max autocorrelation factors for multivariate spatial imagery. Technical Report 6, Department of Statistics, Stanford University. (Maximum autocorrelation factors.)",
    "Kendall, M. G. (1945). The treatment of ties in ranking problems. Biometrika, 33(3), 239-251. (Kendall's tau-b.)",
    "Theiler, J., Eubank, S., Longtin, A., Galdrikian, B., & Farmer, J. D. (1992). Testing for nonlinearity in time series: the method of surrogate data. Physica D, 58, 77-94. (The shuffled-copy null of ews-permutation-taus.)",
];

#[derive(Debug, Clone, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct ResilienceIndicatorsReporter {
    pub name: String,
    pub arguments: Vec<String>,
    pub returns: String,
    pub description: String,
    /// Whether it draws from the caller's random-number generator.
    pub draws_random_numbers: bool,
}

fn reporter(
    name: &str,
    arguments: &[&str],
    returns: &str,
    description: &str,
    draws: bool,
) -> ResilienceIndicatorsReporter {
    ResilienceIndicatorsReporter {
        name: name.into(),
        arguments: arguments.iter().map(|s| (*s).into()).collect(),
        returns: returns.into(),
        description: description.into(),
        draws_random_numbers: draws,
    }
}

/// One indicator, by the name the reporters take.
#[derive(Debug, Clone, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct ResilienceIndicator {
    pub name: String,
    /// `univariate` (one series) or `multivariate` (a list of columns).
    pub kind: String,
    pub label: String,
    /// What it measures and why it moves near a transition, in plain language, to help choose it.
    pub description: String,
    pub formula: String,
    /// What a rise toward a transition looks like for this indicator, as the literature states it.
    pub expected_near_transition: String,
}

fn indicator(
    name: &str,
    kind: &str,
    label: &str,
    description: &str,
    formula: &str,
    expected: &str,
) -> ResilienceIndicator {
    ResilienceIndicator {
        name: name.into(),
        kind: kind.into(),
        label: label.into(),
        description: description.into(),
        formula: formula.into(),
        expected_near_transition: expected.into(),
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct ResilienceIndicatorsCatalog {
    pub id: String,
    pub label: String,
    pub description: String,
    pub file: String,
    pub references: Vec<String>,
    pub indicators: Vec<ResilienceIndicator>,
    pub reporters: Vec<ResilienceIndicatorsReporter>,
    pub method: Vec<String>,
    pub limits: Vec<String>,
    /// Choices made where the sources could not be read, to be checked against them.
    pub verify: Vec<String>,
}

pub fn catalog() -> ResilienceIndicatorsCatalog {
    let up = "rises";
    let indicators = vec![
        indicator(
            "sd",
            "univariate",
            "Standard deviation",
            "How much the values spread around their average. A system near a tipping point wanders further from its average, so this tends to rise.",
            "sqrt(sum d^2 / (n - 1)), d = x - mean",
            up,
        ),
        indicator(
            "cv",
            "univariate",
            "Coefficient of variation",
            "The spread (standard deviation) as a fraction of the average, so series of different size can be compared. Rises when variability grows relative to the level.",
            "sd / mean (0 if the mean is 0)",
            up,
        ),
        indicator(
            "ar1",
            "univariate",
            "Lag-1 autocorrelation",
            "How strongly each value predicts the next one (lag-1 autocorrelation). Near a tipping point the system recovers slowly, so values carry over and this tends to rise toward 1.",
            "sum d(i) d(i+1) / sum d(i)^2",
            up,
        ),
        indicator(
            "skew",
            "univariate",
            "Skewness",
            "Which way the spread leans, keeping the sign: positive means a long tail of high values, negative a long tail of low ones. Near a tipping point the system spends more time near one side, so the lean grows. Use this one if the direction matters.",
            "(sum d^3 / n) / (sum d^2 / n)^1.5 (signed; \"skew-abs\" is its absolute value, which is the R package's rolling skewness)",
            "grows in size (either sign)",
        ),
        indicator(
            "skew-abs",
            "univariate",
            "Absolute skewness",
            "The size of the lean without its direction (absolute value of skew). This is the R package's rolling skewness. Use it when you only care how strongly the data lean, not which way, or to match the R package.",
            "abs(skew): the R package's rolling skewness; pick it or the signed skew",
            "rises",
        ),
        indicator(
            "kurt",
            "univariate",
            "Kurtosis",
            "How heavy the tails are (not excess; 3 for a normal curve). Rare large swings become more common near a tipping point, so this tends to rise.",
            "(sum d^4 / n) / (sum d^2 / n)^2, not excess",
            up,
        ),
        indicator(
            "rr",
            "univariate",
            "Return rate",
            "The return rate: how fast the system comes back after a push, estimated as 1 / ar1 when ar1 is above 0. It falls as recovery slows near a tipping point.",
            "1 / ar1 when ar1 > 0, else 0",
            "falls (the expanding strength reverses its sign)",
        ),
        indicator(
            "dr",
            "univariate",
            "Density ratio",
            "Density ratio: how much of the series' variation is slow drift rather than fast jitter, from a fitted AR(1) spectrum (spectral reddening). Rises as slow changes take over.",
            "AR(1) spectrum at frequency 0 over that at the highest frequency: ((1 + ar1) / (1 - ar1))^2",
            up,
        ),
        indicator(
            "meanSD",
            "multivariate",
            "Mean SD",
            "Several series at once: the average of their standard deviations. A broad measure that variability is growing across the whole system.",
            "mean of the p standard deviations",
            up,
        ),
        indicator(
            "maxSD",
            "multivariate",
            "Max SD",
            "Several series at once: the largest of their standard deviations. Picks up the one series that is wandering most, even if the others are calm.",
            "largest of the p standard deviations",
            up,
        ),
        indicator(
            "meanAR",
            "multivariate",
            "Mean AR1",
            "Several series at once: the average lag-1 autocorrelation. Shows slowing recovery across the whole system.",
            "mean of the p lag-1 autocorrelations",
            up,
        ),
        indicator(
            "maxAR",
            "multivariate",
            "Max AR1",
            "Several series at once: the largest lag-1 autocorrelation. Picks up the single series that is recovering most slowly.",
            "largest of the p lag-1 autocorrelations",
            up,
        ),
        indicator(
            "eigenMAF",
            "multivariate",
            "Dominant MAF eigenvalue",
            "Several series at once: the strength of the most persistent pattern shared by them (maximum autocorrelation factor). Rises when one slow pattern starts to dominate the system.",
            "- lambda / (sum of eigenvalues), lambda the smallest eigenvalue of G a = lambda S a (G: covariance of first differences, S: covariance, both of the standardized columns)",
            up,
        ),
        indicator(
            "mafAR",
            "multivariate",
            "MAF AR1",
            "Several series at once: the lag-1 autocorrelation of that most persistent pattern. Rises as that pattern recovers more slowly.",
            "lag-1 autocorrelation of the projection on the first maximum autocorrelation factor",
            up,
        ),
        indicator(
            "mafSD",
            "multivariate",
            "MAF SD",
            "Several series at once: the spread of that most persistent pattern. Rises as it wanders further.",
            "SD of that projection of the standardized columns (eigenvector of unit length)",
            up,
        ),
        indicator(
            "pcaAR",
            "multivariate",
            "First PC AR1",
            "Several series at once: the lag-1 autocorrelation of the first principal component, the direction in which the series vary most together.",
            "lag-1 autocorrelation of the first principal component of the standardized columns",
            up,
        ),
        indicator(
            "pcaSD",
            "multivariate",
            "First PC SD",
            "Several series at once: the spread of the first principal component. Rises as the main shared pattern grows in size.",
            "SD of that component",
            up,
        ),
        indicator(
            "pcaVAR",
            "multivariate",
            "First PC explained variance",
            "Several series at once: the share of all variation that the first principal component explains. Rises as the series start moving as one.",
            "largest eigenvalue / sum of the eigenvalues of the correlation matrix",
            up,
        ),
        indicator(
            "eigenCOV",
            "multivariate",
            "Dominant eigenvalue of the covariance matrix",
            "Several series at once: the largest eigenvalue of the correlation matrix, a measure of how strongly the series move together overall.",
            "largest eigenvalue of the correlation matrix",
            up,
        ),
        indicator(
            "maxCOV",
            "multivariate",
            "Maximum covariance",
            "Several series at once: the strongest pairwise correlation between two series. Rises as some pair becomes tightly coupled.",
            "largest off-diagonal element of the correlation matrix",
            up,
        ),
        indicator(
            "mutINFO",
            "multivariate",
            "Mutual information",
            "Several series at once: how much information the series share (multi-information, after sorting each into 5 bins by infotheo's equal-frequency rule, as the R package EWSmethods does; results differ from earlier Logos versions). Rises as the series become more dependent on one another.",
            "multi-information of the columns after equal-frequency binning into 5 bins (infotheo's rule): sum of entropies minus joint entropy",
            up,
        ),
    ];
    let r = reporter;
    let reporters = vec![
        r(
            "ews-uni-metric",
            &["ews-name", "ews-xs"],
            "number",
            "One univariate indicator (sd, cv, ar1, skew, skew-abs, kurt, rr, dr) of one window.",
            false,
        ),
        r(
            "ews-rolling-values",
            &["ews-xs", "ews-name", "ews-pct"],
            "list",
            "The indicator in every rolling window of floor(length * pct / 100) values, moved one value at a time.",
            false,
        ),
        r(
            "ews-rolling-tau",
            &["ews-xs", "ews-name", "ews-pct"],
            "number",
            "Kendall's tau-b of those values against time: the rolling-window warning measure.",
            false,
        ),
        r(
            "ews-expanding-values",
            &["ews-xs", "ews-name", "ews-burn"],
            "list",
            "The indicator in the windows x(1..t), t = burn .. length.",
            false,
        ),
        r(
            "ews-expanding-z",
            &["ews-vals"],
            "list",
            "Each value standardized by the mean and SD of the values up to and including it (0 for the first).",
            false,
        ),
        r(
            "ews-composite",
            &["ews-lists"],
            "list",
            "The entry-by-entry sum of several lists.",
            false,
        ),
        r(
            "ews-expanding-strength",
            &["ews-xs", "ews-names", "ews-burn"],
            "list",
            "The strength of the named indicators in expanding windows: each indicator's series standardized (rr with its sign reversed), summed, and standardized again.",
            false,
        ),
        r(
            "ews-signals",
            &["ews-str", "ews-threshold", "ews-tail"],
            "list of 0/1",
            "1 where the strength exceeds the threshold (tail \"one\") or its size does (tail \"two\").",
            false,
        ),
        r(
            "ews-warnings",
            &["ews-sig", "ews-consecutive?"],
            "list of 0/1",
            "The signals, or with the consecutive rule only those that follow a signal.",
            false,
        ),
        r(
            "ews-expanding-warnings",
            &[
                "ews-xs",
                "ews-names",
                "ews-burn",
                "ews-threshold",
                "ews-tail",
                "ews-consecutive?",
            ],
            "list of 0/1",
            "The warnings from the strength of the named indicators in expanding windows.",
            false,
        ),
        r(
            "ews-multi-metric",
            &["ews-name", "ews-cols"],
            "number",
            "One multivariate indicator of one window of a list of columns.",
            false,
        ),
        r(
            "ews-multi-rolling-values",
            &["ews-cols", "ews-name", "ews-pct"],
            "list",
            "A multivariate indicator in every rolling window.",
            false,
        ),
        r(
            "ews-multi-rolling-tau",
            &["ews-cols", "ews-name", "ews-pct"],
            "number",
            "Kendall's tau-b of those values against time.",
            false,
        ),
        r(
            "ews-multi-expanding-values",
            &["ews-cols", "ews-name", "ews-burn"],
            "list",
            "A multivariate indicator in expanding windows.",
            false,
        ),
        r(
            "ews-multi-expanding-strength",
            &["ews-cols", "ews-name", "ews-burn"],
            "list",
            "Its strength: the series standardized twice (as the R package does for one multivariate indicator).",
            false,
        ),
        r(
            "ews-maf-lambda",
            &["ews-cols"],
            "number",
            "The smallest eigenvalue lambda of G a = lambda S a.",
            false,
        ),
        r(
            "ews-permutation-taus",
            &["ews-xs", "ews-name", "ews-pct", "ews-k", "ews-seed"],
            "list",
            "The rolling taus of k shuffled copies. Runs inside with-local-randomness after random-seed seed: the caller's generator is untouched and the copies depend on seed alone.",
            false,
        ),
        r(
            "ews-permutation-score",
            &["ews-xs", "ews-name", "ews-pct", "ews-k", "ews-seed"],
            "number",
            "(tau - mean of the shuffled taus) / their standard deviation.",
            false,
        ),
        r(
            "ews-permutation-p",
            &["ews-xs", "ews-name", "ews-pct", "ews-k", "ews-seed"],
            "number",
            "(1 + number of shuffled taus at least as large as tau) / (k + 1).",
            false,
        ),
        r(
            "ews-detrend-linear",
            &["ews-xs"],
            "list",
            "The residuals of the least-squares straight line.",
            false,
        ),
        r(
            "ews-mean",
            &["ews-xs"],
            "number",
            "The mean by one running total in list order.",
            false,
        ),
        r(
            "ews-sd",
            &["ews-xs"],
            "number",
            "The sample standard deviation, sums in list order.",
            false,
        ),
        r(
            "ews-ar1",
            &["ews-xs"],
            "number",
            "The lag-1 autocorrelation.",
            false,
        ),
        r(
            "ews-kendall-tau",
            &["ews-ys"],
            "number",
            "Kendall's tau-b of a list against its positions.",
            false,
        ),
        r(
            "ews-ar1-series",
            &["ews-n", "ews-phi", "ews-sigma"],
            "list",
            "A test series: x(t) = phi x(t-1) + sigma e(t), e standard normal.",
            true,
        ),
        r(
            "ews-drifting-ar1",
            &["ews-n", "ews-phi0", "ews-phi1", "ews-sigma"],
            "list",
            "A test series whose phi rises in equal steps from phi0 to phi1: a system slowing down.",
            true,
        ),
    ];
    ResilienceIndicatorsCatalog {
        id: "resilience-indicators".into(),
        label: "Resilience indicators: early-warning signals of tipping points".into(),
        description: "Statistical signals of critical slowing down (variance, autocorrelation, skewness, kurtosis, return rate, spectral reddening, and twelve multivariate indicators), computed in rolling windows (warning measure: Kendall's tau against time) or expanding windows (warning measure: standardized strength above a threshold, optionally on consecutive signals, optionally a composite).".into(),
        file: NLS_FILE.into(),
        references: REFERENCES.iter().map(|s| (*s).into()).collect(),
        indicators,
        reporters,
        method: vec![
            "Rolling: window = round(length * pct / 100) values, moved one value at a time; the warning measure is Kendall's tau-b of the indicator values against time.".into(),
            "Expanding: windows x(1..t) for t = burn .. length; each indicator series is standardized by its own expanding mean and SD, the standardized series are summed into a composite, and the composite is standardized again: that is the strength.".into(),
            "A signal is a strength above the threshold (default 2 in the literature); with the consecutive rule a warning needs a signal and the one before it.".into(),
            "Multivariate indicators use sample covariances, a cyclic Jacobi eigen solver and a Cholesky factor, all in a stated order; maximum autocorrelation factors solve G a = lambda S a.".into(),
            "Seeded permutation null: shuffled copies in with-local-randomness; the caller's generator is untouched.".into(),
        ],
        limits: vec![
            "The file does not detrend or deseason: use ews-detrend-linear or detrend first. A trend inflates variance and autocorrelation.".into(),
            "A window needs at least 4 values; a multivariate window needs more than variables + 1 values (so EWSmethods' default burn-in of 5 cannot run with 4 variables), and for mutINFO at least 5 values (one per bin; a shorter window stops with an error); no constant variable except for mutINFO, which gives 0 for a constant column (other multivariate indicators stop with an error); exactly collinear variables make the covariance matrix singular and may stop with an error or give meaningless values.".into(),
            "Not built: EWSNet (deep learning), maximum-likelihood, potential-analysis and sensitivity methods, trait-composite, Gaussian-kernel detrending.".into(),
            "Early-warning signals can fail to appear before a transition and can appear without one; a warning is evidence, not a forecast.".into(),
        ],
        verify: vec![
            "Compared with the R package EWSmethods 1.3.4 (MIT license, run as a black box on its bundled simTransComms data): every univariate indicator in rolling windows, the expanding strengths of five indicators and two composites, and all twelve multivariate indicators, rolling and expanding, agree to 1e-9 or better (mutINFO to about 1e-14, see below; see the doc).".into(),
            "Differences from the R package: its rolling skewness is the absolute value of the skewness (this file's \"skew\" is signed; use \"skew-abs\" to match it); its expanding return rate z-scores 1 / ar1's z-score (this file takes the z-score of 1 / ar1 with its sign reversed); its expanding density ratio is not compared.".into(),
            "mutINFO reproduces the equal-frequency rule of the R package infotheo (discEF, version 1.2.0.1) as EWSmethods calls it (5 bins, empirical entropies): bins are cut at sorted values, equal values share a bin, and the bins are not equal in size when the window length is not a multiple of 5 or values repeat. On 784 windows of the probe data the values agree with infotheo::multiinformation(infotheo::discretize(window, nbins = 5), method = \"emp\") to about 1e-14; they are not bit-identical because the entropy terms are summed in a different order. Results of mutINFO differ from those of earlier Logos versions, which binned by rank (ties split by position).".into(),
            "The primary sources (Dakos et al. 2012; Weinans et al. 2021; Drake and Griffen 2010) could not be fetched when this was built: the forms follow the paper's one-line descriptions and the R package's behavior, not those papers' text. Check them there.".into(),
            "Not checked: whether the 2-sigma threshold on the second standardization is what Clements and Ozgul (2016) and Southall et al. (2022) describe; it is what the R package does.".into(),
        ],
    }
}

/// The text of `resilience-indicators.nls`.
pub fn generate_nls() -> String {
    NLS.to_owned()
}

/// Adds `__includes [ "resilience-indicators.nls" ]` to the model's code.
pub fn include_in_code(code: &str) -> String {
    library::include_in_code::<ResilienceIndicators>(code)
}

/// Writes `resilience-indicators.nls` into `dir`, renaming the file's locals that clash with names
/// in the model that includes it, and registering it in `logos.toml` if the folder is a project.
pub fn write_files(dir: &Path) -> Result<Vec<AddedFile>, CallError> {
    library::write_files::<ResilienceIndicators>(dir)
}

pub(crate) fn entries() -> Vec<Entry> {
    library::entries::<ResilienceIndicators>()
}

/// The resilience-indicators library, for the shared capabilities in [`crate::library`].
pub struct ResilienceIndicators;

impl Library for ResilienceIndicators {
    const FILE: &'static str = NLS_FILE;
    const FILE_DESCRIPTION: &'static str =
        "NetLogo 7.0.4 resilience-indicators (early-warning signal) reporters";
    const LIST_NAME: &'static str = "resilience_indicators.list";
    const LIST_DESCRIPTION: &'static str = "Describe the resilience-indicators library: early-warning signals of tipping points (rolling and expanding windows, univariate and multivariate) as plain NetLogo reporters, with its references, indicators, reporters, method and limits.";
    const READ_NAME: &'static str = "resilience_indicators.read";
    const READ_DESCRIPTION: &'static str =
        "Read whether the model has resilience-indicators.nls beside it and includes it.";
    const APPLY_NAME: &'static str = "resilience_indicators.apply";
    const APPLY_DESCRIPTION: &'static str = "Add the resilience-indicators library to a model: write resilience-indicators.nls beside it and add it to the model's __includes. It adds no variables or widgets; the model calls ews-rolling-tau, ews-expanding-warnings and the other ews- reporters.";
    const APPLY_SUMMARY: &'static str = "Add the resilience-indicators library";
    type Catalog = ResilienceIndicatorsCatalog;
    type State = ResilienceIndicatorsState;
    type ApplyOutput = ResilienceIndicatorsApplyOutput;

    fn catalog() -> ResilienceIndicatorsCatalog {
        self::catalog()
    }

    fn nls() -> String {
        generate_nls()
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct ResilienceIndicatorsState {
    /// Whether `resilience-indicators.nls` is beside the model.
    pub present: bool,
    /// Whether the model's code includes it.
    pub included: bool,
}

impl From<Presence> for ResilienceIndicatorsState {
    fn from(p: Presence) -> Self {
        Self {
            present: p.present,
            included: p.included,
        }
    }
}

#[derive(Debug, Clone, Serialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct ResilienceIndicatorsApplyOutput {
    pub files: Vec<AddedFile>,
    pub change: Change,
    pub summary: String,
}

impl From<Applied> for ResilienceIndicatorsApplyOutput {
    fn from(a: Applied) -> Self {
        Self {
            files: a.files,
            change: a.change,
            summary: a.summary,
        }
    }
}

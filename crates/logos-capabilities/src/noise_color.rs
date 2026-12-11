//! Noise-color library (`noise-color.nls`): detrended fluctuation analysis (DFA) written as plain
//! NetLogo 7.0.4 reporters, for a model that measures the "color" of a series (white, pink or
//! red noise) and tests it against a shuffled copy of itself.
//!
//! Unlike the behavior and ecology libraries it has no settings file: the method is fixed (the
//! header of `noise_color.nls` states it step by step, with the order of every sum) and there
//! is nothing for a model to choose, so applying it writes one file and adds one include. Its
//! code is the file `dfa.nls` of the Conversation Noise model, whose reporters were checked
//! bit for bit against an independent reference (F(n) exactly, alpha with the logarithm NetLogo
//! uses), and it adds no variables, sliders or breeds. Its names all start `dfa-`.

use std::path::Path;

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

use crate::behavior::AddedFile;
use crate::edit::Change;
use crate::library::{self, Applied, Library, Presence};
use crate::{CallError, Entry};

pub const NLS_FILE: &str = "noise-color.nls";
const NLS: &str = include_str!("noise_color.nls");

/// The published sources of the method, in the form the Info tab cites them.
pub const REFERENCES: &[&str] = &[
    "Peng, C.-K., Buldyrev, S. V., Havlin, S., Simons, M., Stanley, H. E., & Goldberger, A. L. (1994). Mosaic organization of DNA nucleotides. Physical Review E, 49(2), 1685-1689. (Detrended fluctuation analysis.)",
    "Kantelhardt, J. W., Koscielny-Bunde, E., Rego, H. H. A., Havlin, S., & Bunde, A. (2001). Detecting long-range correlations with detrended fluctuation analysis. Physica A, 295(3-4), 441-454. (How DFA's exponent relates to the spectrum.)",
    "Voss, R. F., & Clarke, J. (1975). '1/f noise' in music and speech. Nature, 258, 317-318. (Pink noise in human signals.)",
    "Gilden, D. L., Thornton, T., & Mallon, M. W. (1995). 1/f noise in human cognition. Science, 267(5205), 1837-1839. (Pink noise in repeated human responses.)",
    "Theiler, J., Eubank, S., Longtin, A., Galdrikian, B., & Farmer, J. D. (1992). Testing for nonlinearity in time series: the method of surrogate data. Physica D, 58, 77-94. (The shuffled-copy null.)",
    "Hosking, J. R. M. (1984). Modeling persistence in hydrological time series using fractional differencing. Water Resources Research, 20(12), 1898-1908. (The exact fractional Gaussian noise generator, dfa-fgn.)",
];

#[derive(Debug, Clone, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct NoiseColorReporter {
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
) -> NoiseColorReporter {
    NoiseColorReporter {
        name: name.into(),
        arguments: arguments.iter().map(|s| (*s).into()).collect(),
        returns: returns.into(),
        description: description.into(),
        draws_random_numbers: draws,
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct NoiseColorGuide {
    pub color: String,
    /// The exponent DFA gives a noise of this color.
    pub alpha: f64,
    pub meaning: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct NoiseColorCatalog {
    pub id: String,
    pub label: String,
    pub description: String,
    pub file: String,
    pub references: Vec<String>,
    pub colors: Vec<NoiseColorGuide>,
    pub reporters: Vec<NoiseColorReporter>,
    pub method: Vec<String>,
    pub limits: Vec<String>,
}

pub fn catalog() -> NoiseColorCatalog {
    let colors = [
        ("white", 0.5, "No memory: each value is independent of the last."),
        (
            "pink (1/f)",
            1.0,
            "Correlations at every time scale; the signature the papers above report in speech, music and repeated human responses.",
        ),
        (
            "red (Brownian)",
            1.5,
            "The running total of white noise: each value drifts from the last.",
        ),
    ]
    .into_iter()
    .map(|(c, a, m)| NoiseColorGuide {
        color: c.into(),
        alpha: a,
        meaning: m.into(),
    })
    .collect();
    let reporters = vec![
        reporter(
            "dfa-box-sizes",
            &["n-len"],
            "list",
            "The box sizes used for a series of that length: quarter-octave integers from 4 to length / 4.",
            false,
        ),
        reporter(
            "dfa-fluctuations",
            &["series"],
            "list of [n F(n)]",
            "The fluctuation F(n) at every box size.",
            false,
        ),
        reporter(
            "dfa-fit",
            &["pairs", "lo", "hi"],
            "number",
            "The slope of ln F on ln n over the box sizes from lo to hi (0 if a size has F = 0).",
            false,
        ),
        reporter(
            "dfa-alpha",
            &["series"],
            "number",
            "The scaling exponent alpha over every box size.",
            false,
        ),
        reporter(
            "dfa-summary",
            &["series"],
            "list",
            "alpha, alpha-short (box sizes 4 to 16) and alpha-long (16 to length / 4).",
            false,
        ),
        reporter(
            "dfa-shuffle-alphas",
            &["series", "k", "seed"],
            "list",
            "The alphas of k shuffled copies of the series. Runs inside with-local-randomness after random-seed seed: the caller's generator is untouched and the copies depend on seed alone.",
            false,
        ),
        reporter(
            "dfa-shuffle-score",
            &["series", "k", "seed"],
            "number",
            "(alpha - mean of the shuffled alphas) / their standard deviation.",
            false,
        ),
        reporter(
            "dfa-in-order-mean",
            &["xs"],
            "number",
            "The mean by one running total in list order.",
            false,
        ),
        reporter(
            "dfa-in-order-sd",
            &["xs"],
            "number",
            "The sample standard deviation, sums in list order.",
            false,
        ),
        reporter(
            "dfa-white-noise",
            &["n-len"],
            "list",
            "A test series of white noise: one random-normal 0 1 per value.",
            true,
        ),
        reporter(
            "dfa-random-walk",
            &["n-len"],
            "list",
            "A test series of red noise: the running total of white noise.",
            true,
        ),
        reporter(
            "dfa-fgn",
            &["n-len", "h"],
            "list",
            "Fractional Gaussian noise with Hurst exponent h (0 to 1), exact by Hosking's method; DFA of it gives alpha = h.",
            true,
        ),
    ];
    NoiseColorCatalog {
        id: "noise-color".into(),
        label: "Noise color by detrended fluctuation analysis (DFA)".into(),
        description: "Measures how a series' fluctuations grow with the length of the stretch they are measured over: alpha is about 0.5 for white noise, 1.0 for pink noise and 1.5 for red noise. A shuffled copy keeps the values and destroys their order, so the score against shuffled copies says whether the order matters.".into(),
        file: NLS_FILE.into(),
        references: REFERENCES.iter().map(|s| (*s).into()).collect(),
        colors,
        reporters,
        method: vec![
            "Mean m of the series, by an in-order running total.".into(),
            "Profile Y(i): the running total of x(i) - m.".into(),
            "Box sizes: quarter-octave integers 4, 5, 6, 7, 8, 10, 12, 14, 16, ... up to length / 4.".into(),
            "For each size n: floor(length / n) boxes from the start, then the same number from the end.".into(),
            "In each box, a least-squares line on the local index; the box variance is the mean squared residual.".into(),
            "F(n) = sqrt of the mean of the box variances.".into(),
            "alpha = the least-squares slope of ln F(n) on ln n, one weight per box size.".into(),
        ],
        limits: vec![
            "A series needs at least 16 values.".into(),
            "A constant series has F(n) = 0 and no exponent: dfa-fit reports 0.".into(),
            "DFA1 removes linear trends only; a strong slow trend raises alpha.".into(),
        ],
    }
}

/// The text of `noise-color.nls`.
pub fn generate_nls() -> String {
    NLS.to_owned()
}

/// Adds `__includes [ "noise-color.nls" ]` to the model's code.
pub fn include_in_code(code: &str) -> String {
    library::include_in_code::<NoiseColor>(code)
}

/// Writes `noise-color.nls` into `dir`, renaming the file's locals that clash with names in the
/// model that includes it, and registering it in `logos.toml` if the folder is a project.
pub fn write_files(dir: &Path) -> Result<Vec<AddedFile>, CallError> {
    library::write_files::<NoiseColor>(dir)
}

pub(crate) fn entries() -> Vec<Entry> {
    library::entries::<NoiseColor>()
}

/// The noise-color library, for the shared capabilities in [`crate::library`].
pub struct NoiseColor;

impl Library for NoiseColor {
    const FILE: &'static str = NLS_FILE;
    const FILE_DESCRIPTION: &'static str = "NetLogo 7.0.4 noise-color (DFA) reporters";
    const LIST_NAME: &'static str = "noise_color.list";
    const LIST_DESCRIPTION: &'static str = "Describe the noise-color library: detrended fluctuation analysis (Peng et al. 1994) as plain NetLogo reporters, with its references, the exponent each noise color gives, its reporters, method and limits.";
    const READ_NAME: &'static str = "noise_color.read";
    const READ_DESCRIPTION: &'static str =
        "Read whether the model has noise-color.nls beside it and includes it.";
    const APPLY_NAME: &'static str = "noise_color.apply";
    const APPLY_DESCRIPTION: &'static str = "Add the noise-color library to a model: write noise-color.nls beside it and add it to the model's __includes. It adds no variables or widgets; the model calls dfa-alpha, dfa-summary and the other dfa- reporters.";
    const APPLY_SUMMARY: &'static str = "Add the noise-color (DFA) library";
    type Catalog = NoiseColorCatalog;
    type State = NoiseColorState;
    type ApplyOutput = NoiseColorApplyOutput;

    fn catalog() -> NoiseColorCatalog {
        self::catalog()
    }

    fn nls() -> String {
        generate_nls()
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct NoiseColorState {
    /// Whether `noise-color.nls` is beside the model.
    pub present: bool,
    /// Whether the model's code includes it.
    pub included: bool,
}

impl From<Presence> for NoiseColorState {
    fn from(p: Presence) -> Self {
        Self {
            present: p.present,
            included: p.included,
        }
    }
}

#[derive(Debug, Clone, Serialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct NoiseColorApplyOutput {
    pub files: Vec<AddedFile>,
    pub change: Change,
    pub summary: String,
}

impl From<Applied> for NoiseColorApplyOutput {
    fn from(a: Applied) -> Self {
        Self {
            files: a.files,
            change: a.change,
            summary: a.summary,
        }
    }
}

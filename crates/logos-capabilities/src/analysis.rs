//! `analysis.*`: the statistics on run outputs that Logos documents, as capabilities, so the
//! app, the assistant, the local API, MCP, notebooks and `logos analyze` reach the same
//! functions (docs/morans-i.md, ripley-k-l.md, theil-index.md, aoristic-analysis.md,
//! power-spectrum.md, common-random-numbers.md and the Brainerd-Robinson coefficient of
//! docs/archaeology-similarity.md).
//!
//! Each takes its numbers in the call and gives its numbers back. Nothing here runs a model,
//! reads a file or draws a random number, so a call with the same parameters always gives the
//! same result.

use logos_experiment::{aoristic, archaeology, common_random_numbers, dfa, inequality};
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

use crate::{CallError, Capability, Category, Context, Entry, ErrorKind, entry};

pub(crate) fn entries() -> Vec<Entry> {
    vec![
        entry::<AnalysisMoransI>(),
        entry::<AnalysisRipley>(),
        entry::<AnalysisInequality>(),
        entry::<AnalysisAoristic>(),
        entry::<AnalysisPowerSpectrum>(),
        entry::<AnalysisDfa>(),
        entry::<AnalysisBrainerdRobinson>(),
        entry::<AnalysisPairedComparison>(),
        entry::<AnalysisBrainerdRobinsonNetwork>(),
        entry::<AnalysisSumCalibration>(),
    ]
}

/// The names of the capabilities in this module, without the `analysis.` prefix: what
/// `logos analyze` accepts.
pub const NAMES: &[&str] = &[
    "morans_i",
    "ripley",
    "inequality",
    "aoristic",
    "power_spectrum",
    "dfa",
    "brainerd_robinson",
    "paired_comparison",
    "brainerd_robinson_network",
    "sum_calibration",
];

fn invalid(m: impl Into<String>) -> CallError {
    CallError::new(ErrorKind::InvalidParams, m)
}

// ------------------------------------------------------------------------------ Moran's I

#[derive(Debug, Clone, Copy, Default, Deserialize, JsonSchema)]
#[serde(rename_all = "lowercase")]
pub enum Neighborhood {
    /// The four patches sharing an edge.
    #[default]
    Rook,
    /// The eight patches sharing an edge or a corner.
    Queen,
}

#[derive(Debug, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct MoransIParams {
    /// Patches across.
    pub width: usize,
    /// Patches down.
    pub height: usize,
    /// One value per patch, row by row; `null` is a patch without data.
    pub values: Vec<Option<f64>>,
    /// `rook` (default) or `queen`.
    #[serde(default)]
    pub neighborhood: Neighborhood,
    /// The west and east edges are joined.
    #[serde(default)]
    pub wrap_x: bool,
    /// The north and south edges are joined.
    #[serde(default)]
    pub wrap_y: bool,
}

#[derive(Debug, Serialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct MoransIOutput {
    /// Moran's I: near 1 where like values sit together, near -1 where they alternate, about
    /// -1/(n-1) with no pattern.
    pub i: f64,
    /// Patches with data.
    pub patches: usize,
}

pub struct AnalysisMoransI;

impl Capability for AnalysisMoransI {
    const NAME: &'static str = "analysis.morans_i";
    const DESCRIPTION: &'static str = "Moran's I (Moran 1950; Cliff and Ord 1981), the spatial autocorrelation of one value per patch on a grid, with rook or queen neighbors and optional wrapping.";
    const CATEGORIES: &'static [Category] = &[Category::Read];
    type Params = MoransIParams;
    type Output = MoransIOutput;

    fn call(_: &Context, p: MoransIParams) -> Result<MoransIOutput, CallError> {
        let cells = p
            .width
            .checked_mul(p.height)
            .ok_or_else(|| invalid("the grid is too large"))?;
        if p.values.len() != cells {
            return Err(invalid(format!(
                "values has {} entries; a grid {} by {} has {cells}",
                p.values.len(),
                p.width,
                p.height
            )));
        }
        let grid = logos_landscape::Grid::new(p.width, p.height, 1.0)
            .map_err(|e| invalid(e.to_string()))?
            .wrapping(p.wrap_x, p.wrap_y);
        let values: Vec<f64> = p.values.iter().map(|v| v.unwrap_or(f64::NAN)).collect();
        let hood = match p.neighborhood {
            Neighborhood::Rook => logos_landscape::Neighborhood::Rook,
            Neighborhood::Queen => logos_landscape::Neighborhood::Queen,
        };
        let i =
            logos_landscape::morans_i(&grid, &values, hood).map_err(|e| invalid(e.to_string()))?;
        Ok(MoransIOutput {
            i,
            patches: values.iter().filter(|v| !grid.is_missing(**v)).count(),
        })
    }
}

// ------------------------------------------------------------------------------- Ripley

#[derive(Debug, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Window {
    pub min_x: f64,
    pub max_x: f64,
    pub min_y: f64,
    pub max_y: f64,
}

#[derive(Debug, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct RipleyParams {
    /// The points, each `[x, y]`.
    pub points: Vec<[f64; 2]>,
    /// The rectangle the points were observed in.
    pub window: Window,
    /// The radii to estimate at; each must be less than the window's shorter side (a quarter
    /// of it is the usual largest).
    pub radii: Vec<f64>,
}

#[derive(Debug, Serialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct RipleyRow {
    pub radius: f64,
    /// Ripley's K with translation edge correction.
    pub k: f64,
    /// `sqrt(K / pi)` (Besag 1977).
    pub l: f64,
}

#[derive(Debug, Serialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct RipleyOutput {
    pub rows: Vec<RipleyRow>,
}

pub struct AnalysisRipley;

impl Capability for AnalysisRipley {
    const NAME: &'static str = "analysis.ripley";
    const DESCRIPTION: &'static str = "Ripley's K and L (translation edge correction; Ohser and Stoyan 1981) of a point pattern in a rectangular window, at each radius given.";
    const CATEGORIES: &'static [Category] = &[Category::Read];
    type Params = RipleyParams;
    type Output = RipleyOutput;

    fn call(_: &Context, p: RipleyParams) -> Result<RipleyOutput, CallError> {
        let window = logos_geo::Envelope::new(
            p.window.min_x,
            p.window.max_x,
            p.window.min_y,
            p.window.max_y,
        );
        let points: Vec<(f64, f64)> = p.points.iter().map(|q| (q[0], q[1])).collect();
        let mut rows = Vec::with_capacity(p.radii.len());
        for &radius in &p.radii {
            let k =
                logos_geo::ripley_k(&points, window, radius).map_err(|e| invalid(e.to_string()))?;
            let l =
                logos_geo::ripley_l(&points, window, radius).map_err(|e| invalid(e.to_string()))?;
            rows.push(RipleyRow { radius, k, l });
        }
        Ok(RipleyOutput { rows })
    }
}

// ------------------------------------------------------------------------------ inequality

#[derive(Debug, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct InequalityParams {
    /// Non-negative values (wealth, harvests, house sizes), at least one positive.
    pub values: Vec<f64>,
    /// The group of each value (a number from 0), to split Theil's T into between and within
    /// groups (Shorrocks 1980).
    pub groups: Option<Vec<usize>>,
}

#[derive(Debug, Serialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct Decomposition {
    pub between: f64,
    pub within: f64,
}

#[derive(Debug, Serialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct InequalityOutput {
    pub gini: f64,
    /// Theil's T (Theil 1967): 0 for equal values, `ln N` when one of N holds everything.
    pub theil: f64,
    /// Points `[population share, value share]` of the Lorenz curve.
    pub lorenz: Vec<[f64; 2]>,
    pub decomposition: Option<Decomposition>,
}

pub struct AnalysisInequality;

impl Capability for AnalysisInequality {
    const NAME: &'static str = "analysis.inequality";
    const DESCRIPTION: &'static str = "The Gini coefficient, Lorenz curve and Theil's T index of a list of non-negative values, and with groups Theil's T split into between and within groups.";
    const CATEGORIES: &'static [Category] = &[Category::Read];
    type Params = InequalityParams;
    type Output = InequalityOutput;

    fn call(_: &Context, p: InequalityParams) -> Result<InequalityOutput, CallError> {
        let gini = inequality::gini(&p.values).map_err(invalid)?;
        let theil = inequality::theil_index(&p.values).map_err(invalid)?;
        let lorenz = inequality::lorenz(&p.values)
            .map_err(invalid)?
            .into_iter()
            .map(|(a, b)| [a, b])
            .collect();
        let decomposition = match &p.groups {
            Some(groups) => {
                if groups.len() != p.values.len() {
                    return Err(invalid("groups needs one entry for each value"));
                }
                let (between, within) =
                    inequality::theil_decomposition(&p.values, groups).map_err(invalid)?;
                Some(Decomposition { between, within })
            }
            None => None,
        };
        Ok(InequalityOutput {
            gini,
            theil,
            lorenz,
            decomposition,
        })
    }
}

// -------------------------------------------------------------------------------- aoristic

#[derive(Debug, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct AoristicParams {
    /// Each site's possible dates, `[start, end]` in the same units as the bins (years, say).
    pub ranges: Vec<[f64; 2]>,
    /// The time bins, `[start, end)`, sorted and not overlapping.
    pub bins: Vec<[f64; 2]>,
}

#[derive(Debug, Serialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct AoristicOutput {
    /// The expected number of sites in each bin.
    pub sums: Vec<f64>,
}

pub struct AnalysisAoristic;

impl Capability for AnalysisAoristic {
    const NAME: &'static str = "analysis.aoristic";
    const DESCRIPTION: &'static str = "Aoristic sums (Ratcliffe 2000; Crema 2012): each site's one unit of probability spread uniformly over its date range and added up in each time bin.";
    const CATEGORIES: &'static [Category] = &[Category::Read];
    type Params = AoristicParams;
    type Output = AoristicOutput;

    fn call(_: &Context, p: AoristicParams) -> Result<AoristicOutput, CallError> {
        let ranges: Vec<aoristic::DateRange> = p
            .ranges
            .iter()
            .map(|r| aoristic::DateRange {
                start: r[0],
                end: r[1],
            })
            .collect();
        let bins: Vec<aoristic::TimeBin> = p
            .bins
            .iter()
            .map(|r| aoristic::TimeBin {
                start: r[0],
                end: r[1],
            })
            .collect();
        let sums = aoristic::aoristic_sum(&ranges, &bins).ok_or_else(|| {
            invalid(
                "the ranges or bins are not usable: bounds must be finite, ranges not inverted, \
                 bins of positive width, sorted and not overlapping",
            )
        })?;
        Ok(AoristicOutput { sums })
    }
}

// ----------------------------------------------------------------------- noise color

#[derive(Debug, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct PowerSpectrumParams {
    /// A time series of the model's measurements.
    pub series: Vec<f64>,
    /// The lowest frequency bin fitted (from 1; frequency is `k / N` cycles per sample).
    pub min_frequency: usize,
    /// The highest bin fitted, at most `N / 2`.
    pub max_frequency: usize,
}

#[derive(Debug, Serialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct PowerSpectrumOutput {
    /// The slope of log10 power on log10 frequency: about 0 for white noise, -1 for pink and
    /// -2 for brown.
    pub slope: f64,
    /// The `[log10 frequency, log10 power]` points fitted.
    pub points: Vec<[f64; 2]>,
}

pub struct AnalysisPowerSpectrum;

impl Capability for AnalysisPowerSpectrum {
    const NAME: &'static str = "analysis.power_spectrum";
    const DESCRIPTION: &'static str = "The log-log slope of a time series' periodogram (Priestley 1981), which says its noise colour: white about 0, pink about -1, brown about -2.";
    const CATEGORIES: &'static [Category] = &[Category::Read];
    type Params = PowerSpectrumParams;
    type Output = PowerSpectrumOutput;

    fn call(_: &Context, p: PowerSpectrumParams) -> Result<PowerSpectrumOutput, CallError> {
        let r = dfa::power_spectrum_slope(&p.series, p.min_frequency, p.max_frequency).ok_or_else(
            || {
                invalid(
                    "no slope: the series needs at least 4 values with some variance and finite, \
                     and 1 <= min_frequency <= max_frequency <= N / 2",
                )
            },
        )?;
        Ok(PowerSpectrumOutput {
            slope: r.slope,
            points: r.points.into_iter().map(|(a, b)| [a, b]).collect(),
        })
    }
}

#[derive(Debug, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct DfaParams {
    pub series: Vec<f64>,
    /// The smallest box size (at least 4).
    pub min_box: usize,
    pub max_box: usize,
    /// How many box sizes between them.
    pub n_boxes: usize,
}

#[derive(Debug, Serialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct DfaOutput {
    /// The scaling exponent: about 0.5 for white noise, 1 for pink, 1.5 for brown.
    pub alpha: f64,
    /// The `[log10 box size, log10 fluctuation]` points fitted.
    pub points: Vec<[f64; 2]>,
}

pub struct AnalysisDfa;

impl Capability for AnalysisDfa {
    const NAME: &'static str = "analysis.dfa";
    const DESCRIPTION: &'static str = "Detrended fluctuation analysis (DFA-1) of a time series: its scaling exponent alpha, another measure of noise colour.";
    const CATEGORIES: &'static [Category] = &[Category::Read];
    type Params = DfaParams;
    type Output = DfaOutput;

    fn call(_: &Context, p: DfaParams) -> Result<DfaOutput, CallError> {
        let r = dfa::dfa_alpha(&p.series, p.min_box, p.max_box, p.n_boxes).ok_or_else(|| {
            invalid("no exponent: check the series (finite, with variance) and the box sizes")
        })?;
        Ok(DfaOutput {
            alpha: r.alpha,
            points: r.points.into_iter().map(|(a, b)| [a, b]).collect(),
        })
    }
}

// -------------------------------------------------------------------- Brainerd-Robinson

#[derive(Debug, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct BrainerdRobinsonParams {
    /// One row of artifact-type counts for each assemblage, the types in the same order.
    pub assemblages: Vec<Vec<f64>>,
    /// Names of the assemblages, for the result; numbers from 0 when left out.
    pub names: Option<Vec<String>>,
}

#[derive(Debug, Serialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct BrainerdRobinsonOutput {
    pub names: Vec<String>,
    /// `matrix[i][j]` is the coefficient of assemblages i and j: 200 for identical
    /// percentage profiles, 0 for none in common, `null` for an assemblage with no artifacts.
    pub matrix: Vec<Vec<Option<f64>>>,
}

fn check_assemblages(assemblages: &[Vec<f64>]) -> Result<(), CallError> {
    if assemblages.is_empty() {
        return Err(invalid("give at least one assemblage"));
    }
    let width = assemblages[0].len();
    for (i, row) in assemblages.iter().enumerate() {
        if row.len() != width {
            return Err(invalid(format!(
                "assemblage {i} has {} types; the first has {width}",
                row.len()
            )));
        }
        if row.iter().any(|c| !c.is_finite() || *c < 0.0) {
            return Err(invalid(format!(
                "assemblage {i} has a count that is negative or not a number"
            )));
        }
    }
    Ok(())
}

fn assemblage_names(names: Option<Vec<String>>, n: usize) -> Result<Vec<String>, CallError> {
    match names {
        Some(names) if names.len() == n => Ok(names),
        Some(_) => Err(invalid("names needs one entry for each assemblage")),
        None => Ok((0..n).map(|i| i.to_string()).collect()),
    }
}

pub struct AnalysisBrainerdRobinson;

impl Capability for AnalysisBrainerdRobinson {
    const NAME: &'static str = "analysis.brainerd_robinson";
    const DESCRIPTION: &'static str = "The Brainerd-Robinson similarity coefficient (Brainerd 1951; Robinson 1951) between every pair of assemblages, from their artifact-type counts.";
    const CATEGORIES: &'static [Category] = &[Category::Read];
    type Params = BrainerdRobinsonParams;
    type Output = BrainerdRobinsonOutput;

    fn call(_: &Context, p: BrainerdRobinsonParams) -> Result<BrainerdRobinsonOutput, CallError> {
        check_assemblages(&p.assemblages)?;
        let names = assemblage_names(p.names, p.assemblages.len())?;
        let matrix = archaeology::brainerd_robinson_matrix(&p.assemblages)
            .into_iter()
            .map(|r| r.into_iter().map(|v| v.is_finite().then_some(v)).collect())
            .collect();
        Ok(BrainerdRobinsonOutput { names, matrix })
    }
}

// ------------------------------------------------------------------- paired comparison

#[derive(Debug, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct PairedComparisonParams {
    /// The seeds both settings were run with.
    pub seeds: Vec<i64>,
    /// An output of the first setting for each seed.
    pub first: Vec<f64>,
    /// The same output of the second setting, run with the same seeds.
    pub second: Vec<f64>,
}

pub struct AnalysisPairedComparison;

impl Capability for AnalysisPairedComparison {
    const NAME: &'static str = "analysis.paired_comparison";
    const DESCRIPTION: &'static str = "Compares two parameter settings run with common random numbers (the same seeds): the paired differences first minus second, their mean and a 95% t-interval for it.";
    const CATEGORIES: &'static [Category] = &[Category::Read];
    type Params = PairedComparisonParams;
    type Output = serde_json::Value;

    fn call(_: &Context, p: PairedComparisonParams) -> Result<serde_json::Value, CallError> {
        let report = common_random_numbers::from_values(&p.seeds, &p.first, &p.second)
            .map_err(|e| invalid(e.to_string()))?;
        serde_json::to_value(report).map_err(|e| CallError::failed(e.to_string()))
    }
}

// ------------------------------------------------------------------ Brainerd-Robinson network

#[derive(Debug, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct BrainerdRobinsonNetworkParams {
    /// One row of artifact-type counts for each assemblage, the types in the same order.
    pub assemblages: Vec<Vec<f64>>,
    /// Names of the assemblages; numbers from 0 when left out.
    pub names: Option<Vec<String>>,
    /// Join two assemblages when their coefficient is at least this (0 to 200). Left out, every
    /// pair that has a coefficient is joined and the coefficient is the tie's weight.
    pub threshold: Option<f64>,
}

#[derive(Debug, Serialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct NetworkTie {
    pub a: String,
    pub b: String,
    /// The Brainerd-Robinson coefficient, 0 to 200.
    pub coefficient: f64,
    /// The coefficient over 200.
    pub weight: f64,
}

#[derive(Debug, Serialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct NetworkNode {
    pub name: String,
    pub degree: usize,
    /// The sum of the weights of its ties.
    pub strength: f64,
    /// Its connected component, numbered from 0.
    pub component: usize,
}

#[derive(Debug, Serialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct BrainerdRobinsonNetworkOutput {
    pub nodes: Vec<NetworkNode>,
    pub ties: Vec<NetworkTie>,
    pub components: usize,
}

pub struct AnalysisBrainerdRobinsonNetwork;

impl Capability for AnalysisBrainerdRobinsonNetwork {
    const NAME: &'static str = "analysis.brainerd_robinson_network";
    const DESCRIPTION: &'static str = "The network of assemblages joined by Brainerd-Robinson similarity (Peeples and Roberts 2013): ties at or above a threshold, or every pair weighted by its coefficient, with each assemblage's degree, strength and connected component.";
    const CATEGORIES: &'static [Category] = &[Category::Read];
    type Params = BrainerdRobinsonNetworkParams;
    type Output = BrainerdRobinsonNetworkOutput;

    fn call(
        _: &Context,
        p: BrainerdRobinsonNetworkParams,
    ) -> Result<BrainerdRobinsonNetworkOutput, CallError> {
        check_assemblages(&p.assemblages)?;
        if let Some(t) = p.threshold
            && !(0.0..=200.0).contains(&t)
        {
            return Err(invalid("the threshold is a coefficient, from 0 to 200"));
        }
        let names = assemblage_names(p.names, p.assemblages.len())?;
        let n = archaeology::network::network(&p.assemblages, p.threshold);
        let components = n.component.iter().max().map_or(0, |m| m + 1);
        Ok(BrainerdRobinsonNetworkOutput {
            nodes: (0..names.len())
                .map(|i| NetworkNode {
                    name: names[i].clone(),
                    degree: n.degree[i],
                    strength: n.strength[i],
                    component: n.component[i],
                })
                .collect(),
            ties: n
                .ties
                .iter()
                .map(|t| NetworkTie {
                    a: names[t.a].clone(),
                    b: names[t.b].clone(),
                    coefficient: t.coefficient,
                    weight: t.weight,
                })
                .collect(),
            components,
        })
    }
}

// --------------------------------------------------------------------------- sum calibration

#[derive(Debug, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct SumCalibrationParams {
    /// The radiocarbon dates, each `[age BP, error]`.
    pub dates: Vec<[f64; 2]>,
    /// The calibration curve as rows of `[calendar age BP, radiocarbon age BP, sigma]`. Give
    /// this or `curve_file`.
    pub curve: Option<Vec<[f64; 3]>>,
    /// A calibration curve file in the project (IntCal20, SHCal20 or Marine20 `.14c`, or a
    /// table of `cal BP, 14C BP, sigma`), relative to the model's folder.
    pub curve_file: Option<String>,
    /// The first calendar year (BP) of the result.
    pub from: f64,
    /// The last calendar year (BP) of the result.
    pub to: f64,
    /// The step between calendar years (default 1).
    pub step: Option<f64>,
    /// Divide the sum by the number of dates, so it integrates to 1.
    #[serde(default)]
    pub normalize: bool,
    /// Also give, for each date, the shortest ranges holding this probability (0.954 for the
    /// usual 2-sigma range).
    pub ranges: Option<f64>,
}

#[derive(Debug, Serialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct DateRanges {
    /// The date, `[age BP, error]`.
    pub date: [f64; 2],
    /// `[from, to]` calendar years BP.
    pub ranges: Vec<[f64; 2]>,
}

#[derive(Debug, Serialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct SumCalibrationOutput {
    /// The calendar years BP.
    pub years: Vec<f64>,
    /// The summed probability for each year, per year.
    pub sum: Vec<f64>,
    pub ranges: Option<Vec<DateRanges>>,
}

pub struct AnalysisSumCalibration;

impl Capability for AnalysisSumCalibration {
    const NAME: &'static str = "analysis.sum_calibration";
    const DESCRIPTION: &'static str = "Calibrates radiocarbon dates on a calibration curve you supply (Stuiver and Reimer 1993; Bronk Ramsey 2009) and adds up their probabilities: the summed probability distribution used as a proxy for activity through time.";
    const CATEGORIES: &'static [Category] = &[Category::Read];
    type Params = SumCalibrationParams;
    type Output = SumCalibrationOutput;

    fn call(cx: &Context, p: SumCalibrationParams) -> Result<SumCalibrationOutput, CallError> {
        use archaeology::sum_calibration::{
            Curve, CurvePoint, Grid, RadiocarbonDate, calibrate, hpd_ranges, sum_calibrated,
        };
        let curve = match (&p.curve, &p.curve_file) {
            (Some(rows), None) => Curve::new(
                rows.iter()
                    .map(|r| CurvePoint {
                        cal_bp: r[0],
                        c14_bp: r[1],
                        sigma: r[2],
                    })
                    .collect(),
            ),
            (None, Some(file)) => {
                let path = cx.resolve(file)?;
                let text = cx
                    .host
                    .text(&path)
                    .ok_or_else(|| CallError::not_found(format!("cannot read {file}")))?;
                Curve::parse(&text)
            }
            _ => {
                return Err(invalid(
                    "give the curve as rows or as a file, not both or neither",
                ));
            }
        }
        .map_err(invalid)?;
        let grid = Grid {
            from: p.from,
            to: p.to,
            step: p.step.unwrap_or(1.0),
        };
        let dates: Vec<RadiocarbonDate> = p
            .dates
            .iter()
            .map(|d| RadiocarbonDate {
                c14_bp: d[0],
                error: d[1],
            })
            .collect();
        let sum = sum_calibrated(&curve, &dates, grid, p.normalize).map_err(invalid)?;
        let ranges = match p.ranges {
            None => None,
            Some(probability) => {
                let mut all = Vec::new();
                for (d, date) in p.dates.iter().zip(&dates) {
                    let density = calibrate(&curve, *date, grid).map_err(invalid)?;
                    let r = hpd_ranges(&density, grid, probability).map_err(invalid)?;
                    all.push(DateRanges {
                        date: *d,
                        ranges: r.into_iter().map(|(a, b)| [a, b]).collect(),
                    });
                }
                Some(all)
            }
        };
        Ok(SumCalibrationOutput {
            years: grid.years().map_err(invalid)?,
            sum,
            ranges,
        })
    }
}

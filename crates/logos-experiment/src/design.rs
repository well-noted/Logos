//! Experiment designs beyond BehaviorSpace:
//! full factorial (BehaviorSpace's), Latin hypercube, Sobol with Saltelli's scheme,
//! and Morris elementary-effects trajectories.
//!
//! A design uses a BehaviorSpace experiment in the model for its setup, go, metrics, stop
//! condition and repetitions, and stores its sampling settings and generated parameter table in
//! `<model name>.experiments.toml`. The `.nlogox` file is never changed. When
//! running or exporting to BehaviorSpace, each row of the design becomes a
//! `<subExperiment>` in a BehaviorSpace XML setup file or a copy of the model.

use serde::{Deserialize, Serialize};
use toml_edit::{Array, DocumentMut, Item, Table, value};

use crate::behaviorspace::{Experiment, RunSettings};

/// Which sampling method an experiment uses.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum DesignMethod {
    /// BehaviorSpace's full factorial grid from the model file.
    #[default]
    Factorial,
    /// Stratified Latin hypercube sampling over variable ranges.
    LatinHypercube,
    /// Saltelli's Sobol quasi-random sequence for first-order, second-order and total-order
    /// sensitivity indices.
    Sobol,
    /// Morris method of elementary effects over a p-level grid.
    Morris,
}

impl DesignMethod {
    pub fn as_str(self) -> &'static str {
        match self {
            DesignMethod::Factorial => "factorial",
            DesignMethod::LatinHypercube => "latin-hypercube",
            DesignMethod::Sobol => "sobol",
            DesignMethod::Morris => "morris",
        }
    }

    pub fn parse(s: &str) -> Option<DesignMethod> {
        match s {
            "factorial" => Some(DesignMethod::Factorial),
            "latin-hypercube" | "lhs" => Some(DesignMethod::LatinHypercube),
            "sobol" | "saltelli" => Some(DesignMethod::Sobol),
            "morris" => Some(DesignMethod::Morris),
            _ => None,
        }
    }
}

/// The continuous range `[min, max]` of one varied variable in a space-filling design.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct VariableRange {
    pub name: String,
    pub min: f64,
    pub max: f64,
}

/// The sampling design stored for an experiment in `<model name>.experiments.toml`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Design {
    #[serde(default)]
    pub method: DesignMethod,
    /// Base sample size `N`:
    /// - Latin hypercube: `N` rows.
    /// - Sobol (Saltelli): `N * (2D + 2)` rows with second-order indices, or `N * (D + 2)`
    ///   without (`D` = number of variables).
    /// - Morris: `N` trajectories, giving `N * (D + 1)` rows.
    #[serde(default = "default_samples")]
    pub samples: usize,
    /// Random seed for Latin hypercube and Morris sampling.
    #[serde(default = "default_seed")]
    pub seed: u64,
    /// For Sobol: whether to include the `BA` cross-sample rows for second-order indices.
    #[serde(default = "default_true")]
    pub second_order: bool,
    /// For Morris: number of grid levels `p` (must be even and >= 2; default 4).
    #[serde(default = "default_levels")]
    pub levels: usize,
    /// For Latin hypercube: number of seeded candidate designs to compare by minimum distance.
    /// Values below 1 use one candidate (the default).
    #[serde(default = "default_maximin_tries")]
    pub maximin_tries: usize,
    /// Varied variables and their `[min, max]` bounds.
    #[serde(default)]
    pub ranges: Vec<VariableRange>,
    /// The generated parameter table (one row per parameter set, values in `ranges` order),
    /// stored in `<model name>.experiments.toml`.
    #[serde(default)]
    pub table: Vec<Vec<f64>>,
}

fn default_samples() -> usize {
    16
}
fn default_seed() -> u64 {
    42
}
fn default_true() -> bool {
    true
}
fn default_levels() -> usize {
    4
}
fn default_maximin_tries() -> usize {
    1
}

impl Default for Design {
    fn default() -> Self {
        Design {
            method: DesignMethod::Factorial,
            samples: default_samples(),
            seed: default_seed(),
            second_order: true,
            levels: default_levels(),
            maximin_tries: default_maximin_tries(),
            ranges: Vec::new(),
            table: Vec::new(),
        }
    }
}

impl Design {
    pub fn is_active(&self) -> bool {
        self.method != DesignMethod::Factorial && !self.ranges.is_empty()
    }

    /// Number of parameter sets (rows) this design produces before `repetitions`.
    pub fn row_count(&self, base_factorial_rows: usize) -> usize {
        let d = self.ranges.len();
        if d == 0 {
            return base_factorial_rows;
        }
        let n = self.samples.max(1);
        match self.method {
            DesignMethod::Factorial => base_factorial_rows,
            DesignMethod::LatinHypercube => n,
            DesignMethod::Sobol => {
                if self.second_order {
                    n * (2 * d + 2)
                } else {
                    n * (d + 2)
                }
            }
            DesignMethod::Morris => n * (d + 1),
        }
    }

    /// Generates the parameter table from `method`, `samples`, `seed`, `second_order`,
    /// `levels` and `ranges`.
    pub fn generate(&self) -> Result<Vec<Vec<f64>>, String> {
        if self.ranges.is_empty() {
            return Err("add at least one variable range to generate a design".into());
        }
        for r in &self.ranges {
            if !r.min.is_finite() || !r.max.is_finite() || r.min >= r.max {
                return Err(format!(
                    "range for {} must have finite min < max (got [{}..{}])",
                    r.name, r.min, r.max
                ));
            }
        }
        let n = self.samples.max(1);
        let unit = match self.method {
            DesignMethod::Factorial => return Ok(Vec::new()),
            DesignMethod::LatinHypercube => {
                lhs_unit_maximin(n, self.ranges.len(), self.seed, self.maximin_tries)
            }
            DesignMethod::Sobol => saltelli_unit(n, self.ranges.len(), self.second_order)?,
            DesignMethod::Morris => morris_unit(n, self.ranges.len(), self.levels, self.seed)?,
        };
        Ok(scale_rows(&unit, &self.ranges))
    }

    /// Expands this design (or `base` when `Factorial`) into BehaviorSpace `RunSettings`,
    /// respecting `base.repetitions` and `base.sequential_run_order`.
    pub fn runs(&self, base: &Experiment) -> Result<Vec<RunSettings>, String> {
        if !self.is_active() {
            return Ok(base.runs());
        }
        let rows =
            if !self.table.is_empty() && self.table.iter().all(|r| r.len() == self.ranges.len()) {
                self.table.clone()
            } else {
                self.generate()?
            };
        let combo = |row: &[f64]| -> Vec<(String, String)> {
            self.ranges
                .iter()
                .zip(row)
                .map(|(r, &v)| (r.name.clone(), format_netlogo_float(v)))
                .collect()
        };
        let mut ordered = Vec::new();
        let reps = base.repetitions.max(1);
        if base.sequential_run_order {
            for r in &rows {
                let c = combo(r);
                for _ in 0..reps {
                    ordered.push(c.clone());
                }
            }
        } else {
            for _ in 0..reps {
                ordered.extend(rows.iter().map(|r| combo(r)));
            }
        }
        Ok(ordered
            .into_iter()
            .enumerate()
            .map(|(i, values)| RunSettings {
                run_number: i as u64 + 1,
                values,
            })
            .collect())
    }

    /// Which 1-based row of the design table `run_number` belongs to.
    pub fn design_row_of(&self, run_number: u64, repetitions: u64, sequential: bool) -> u64 {
        let reps = repetitions.max(1);
        let rows = if !self.table.is_empty() {
            self.table.len() as u64
        } else {
            self.row_count(1) as u64
        }
        .max(1);
        if sequential {
            (run_number.saturating_sub(1)) / reps + 1
        } else {
            (run_number.saturating_sub(1)) % rows + 1
        }
    }

    /// The table the design runs: `table` when it fits the ranges, otherwise generated.
    pub fn rows(&self) -> Result<Vec<Vec<f64>>, String> {
        if !self.table.is_empty() && self.table.iter().all(|r| r.len() == self.ranges.len()) {
            Ok(self.table.clone())
        } else {
            self.generate()
        }
    }
}

/// The 1-based row of `table` whose values match a run's settings of the design's variables
/// (`names`, in table order), given as (name, text) pairs. NetLogo crosses each row with the
/// experiment's other swept values and repeats it, so the run number alone doesn't give the row.
pub fn row_of_settings<'a>(
    names: &[String],
    table: &[Vec<f64>],
    settings: impl IntoIterator<Item = (&'a str, &'a str)> + Clone,
) -> Option<u64> {
    let values: Vec<f64> = names
        .iter()
        .map(|n| {
            settings
                .clone()
                .into_iter()
                .find(|(name, _)| name.eq_ignore_ascii_case(n))
                .and_then(|(_, text)| text.trim().parse::<f64>().ok())
        })
        .collect::<Option<_>>()?;
    let close = |a: f64, b: f64| (a - b).abs() <= 1e-9 * a.abs().max(b.abs()).max(1.0);
    table
        .iter()
        .position(|row| {
            row.len() == values.len() && row.iter().zip(&values).all(|(&a, &b)| close(a, b))
        })
        .map(|i| i as u64 + 1)
}

impl Design {
    /// Reads `[experiments.<name>.design]` from `<model name>.experiments.toml`.
    pub fn from_doc(doc: &DocumentMut, experiment: &str) -> Design {
        let Some(t) = doc
            .get("experiments")
            .and_then(|e| e.get(experiment))
            .and_then(|e| e.get("design"))
            .and_then(Item::as_table_like)
        else {
            return Design::default();
        };
        let mut d = Design::default();
        if let Some(m) = t
            .get("method")
            .and_then(Item::as_str)
            .and_then(DesignMethod::parse)
        {
            d.method = m;
        }
        if let Some(n) = t.get("samples").and_then(Item::as_integer)
            && n > 0
        {
            d.samples = n as usize;
        }
        if let Some(s) = t.get("seed").and_then(Item::as_integer) {
            d.seed = s as u64;
        }
        if let Some(b) = t.get("second_order").and_then(Item::as_bool) {
            d.second_order = b;
        }
        if let Some(l) = t.get("levels").and_then(Item::as_integer)
            && l >= 2
        {
            d.levels = l as usize;
        }
        if let Some(k) = t.get("maximin_tries").and_then(Item::as_integer)
            && k > 0
        {
            d.maximin_tries = k as usize;
        }
        if let Some(arr) = t.get("ranges").and_then(Item::as_array) {
            for item in arr {
                if let Some(inline) = item.as_inline_table() {
                    let name = inline.get("name").and_then(|v| v.as_str()).unwrap_or("");
                    let min = inline.get("min").and_then(as_f64);
                    let max = inline.get("max").and_then(as_f64);
                    if !name.is_empty()
                        && let (Some(min), Some(max)) = (min, max)
                    {
                        d.ranges.push(VariableRange {
                            name: name.to_owned(),
                            min,
                            max,
                        });
                    }
                }
            }
        }
        if let Some(rows) = t.get("table").and_then(Item::as_array) {
            for row in rows {
                if let Some(a) = row.as_array() {
                    let vals: Vec<f64> = a.iter().filter_map(as_f64).collect();
                    if vals.len() == d.ranges.len() && !vals.is_empty() {
                        d.table.push(vals);
                    }
                }
            }
        }
        d
    }

    /// Writes `[experiments.<name>.design]` into `<model name>.experiments.toml`.
    pub fn to_doc(&self, doc: &mut DocumentMut, experiment: &str) {
        let Some(exp_table) = doc
            .get_mut("experiments")
            .and_then(Item::as_table_mut)
            .and_then(|t| t.get_mut(experiment))
            .and_then(Item::as_table_mut)
        else {
            return;
        };
        if self.method == DesignMethod::Factorial && self.ranges.is_empty() {
            exp_table.remove("design");
            return;
        }
        let mut dt = Table::new();
        dt["method"] = value(self.method.as_str());
        dt["samples"] = value(self.samples as i64);
        dt["seed"] = value(self.seed as i64);
        dt["second_order"] = value(self.second_order);
        dt["levels"] = value(self.levels as i64);
        dt["maximin_tries"] = value(self.maximin_tries as i64);

        let mut ranges_arr = Array::new();
        for r in &self.ranges {
            let mut it = toml_edit::InlineTable::new();
            it.insert("name", r.name.as_str().into());
            it.insert("min", r.min.into());
            it.insert("max", r.max.into());
            ranges_arr.push(it);
        }
        dt["ranges"] = value(ranges_arr);

        let rows = if !self.table.is_empty() {
            self.table.clone()
        } else {
            self.generate().unwrap_or_default()
        };
        let mut table_arr = Array::new();
        for r in &rows {
            let mut row_arr = Array::new();
            for &v in r {
                row_arr.push(v);
            }
            table_arr.push(row_arr);
        }
        dt["table"] = value(table_arr);
        exp_table["design"] = Item::Table(dt);
    }
}

fn as_f64(v: &toml_edit::Value) -> Option<f64> {
    v.as_float().or_else(|| v.as_integer().map(|i| i as f64))
}

pub fn format_netlogo_float(x: f64) -> String {
    if x == 0.0 {
        "0".into()
    } else if x.fract() == 0.0 && x.abs() < 1e15 {
        format!("{}", x as i64)
    } else {
        format!("{x}")
    }
}

fn scale_rows(unit: &[Vec<f64>], ranges: &[VariableRange]) -> Vec<Vec<f64>> {
    unit.iter()
        .map(|row| {
            row.iter()
                .zip(ranges)
                .map(|(&u, r)| r.min + u * (r.max - r.min))
                .collect()
        })
        .collect()
}

// ---- BehaviorSpace XML with `<subExperiment>` per row --------

fn xml_escape_text(s: &str) -> String {
    s.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
}

fn xml_escape_attr(s: &str) -> String {
    xml_escape_text(s)
        .replace('"', "&quot;")
        .replace('\'', "&apos;")
}

/// Builds a BehaviorSpace `<experiment>` XML element where each parameter combination in `rows`
/// is a `<subExperiment>`. Any unvaried constants from `base` stay in `<constants>`.
pub fn experiment_xml_with_rows(
    base: &Experiment,
    varied_names: &[String],
    rows: &[Vec<String>],
) -> String {
    let mut out = format!(
        "  <experiment name=\"{}\" repetitions=\"{}\" sequentialRunOrder=\"{}\" runMetricsEveryStep=\"{}\"{}>\n",
        xml_escape_attr(&base.name),
        base.repetitions,
        base.sequential_run_order,
        base.run_metrics_every_step,
        // NetLogo 7.0.4 reads the step limit from an attribute of `<experiment>`.
        if base.time_limit > 0 {
            format!(" timeLimit=\"{}\"", base.time_limit)
        } else {
            String::new()
        }
    );
    if !base.setup.is_empty() {
        out.push_str(&format!(
            "    <setup>{}</setup>\n",
            xml_escape_text(&base.setup)
        ));
    } else {
        out.push_str("    <setup></setup>\n");
    }
    if !base.go.is_empty() {
        out.push_str(&format!("    <go>{}</go>\n", xml_escape_text(&base.go)));
    } else {
        out.push_str("    <go></go>\n");
    }
    if !base.exit_condition.is_empty() {
        out.push_str(&format!(
            "    <exitCondition>{}</exitCondition>\n",
            xml_escape_text(&base.exit_condition)
        ));
    }
    out.push_str("    <metrics>\n");
    for m in &base.metrics {
        out.push_str(&format!("      <metric>{}</metric>\n", xml_escape_text(m)));
    }
    out.push_str("    </metrics>\n");
    out.push_str("    <constants>\n");
    for v in &base.variables {
        if varied_names.iter().any(|n| n.eq_ignore_ascii_case(&v.name)) {
            continue;
        }
        out.push_str(&format!(
            "      <enumeratedValueSet variable=\"{}\">\n",
            xml_escape_attr(&v.name)
        ));
        for val in &v.values {
            out.push_str(&format!(
                "        <value value=\"{}\"></value>\n",
                xml_escape_attr(val)
            ));
        }
        out.push_str("      </enumeratedValueSet>\n");
    }
    out.push_str("    </constants>\n");
    // NetLogo 7 reads sub-experiments only inside `<subExperiments>`, as it writes them:
    // without it, NetLogo's loader finds no experiment in the file (the bridge's code 1004).
    if !rows.is_empty() {
        out.push_str("    <subExperiments>\n");
    }
    for row in rows {
        out.push_str("    <subExperiment>\n");
        for (name, val) in varied_names.iter().zip(row).filter(|(_, v)| !v.is_empty()) {
            out.push_str(&format!(
                "      <enumeratedValueSet variable=\"{}\">\n        <value value=\"{}\"></value>\n      </enumeratedValueSet>\n",
                xml_escape_attr(name),
                xml_escape_attr(val)
            ));
        }
        out.push_str("    </subExperiment>\n");
    }
    if !rows.is_empty() {
        out.push_str("    </subExperiments>\n");
    }
    out.push_str("  </experiment>");
    out
}

/// Wraps `experiment_xml_with_rows` in a standalone `<experiments>` setup file for NetLogo's
/// loader (`--setup-file`).
pub fn setup_file_xml(base: &Experiment, design: &Design) -> Result<String, String> {
    let (names, rows) = design_string_rows(base, design)?;
    let exp_xml = experiment_xml_with_rows(base, &names, &rows);
    Ok(format!(
        "<?xml version=\"1.0\" encoding=\"utf-8\"?>\n<experiments>\n{exp_xml}\n</experiments>\n"
    ))
}

/// Replaces `<experiment name="...">` in a copy of `model_xml` with the `<subExperiment>`
/// expansion of `design` ("Export to BehaviorSpace").
pub fn export_to_behaviorspace(
    model_xml: &str,
    experiment_name: &str,
    design: &Design,
) -> Result<String, String> {
    let base = crate::behaviorspace::find_experiment(model_xml, experiment_name)
        .map_err(|e| e.to_string())?;
    let (names, rows) = design_string_rows(&base, design)?;
    let exp_xml = experiment_xml_with_rows(&base, &names, &rows);
    let mut nlogox =
        logos_nlogox::Nlogox::parse(model_xml.to_owned()).map_err(|e| e.to_string())?;
    let idx = nlogox
        .experiment_index(experiment_name)
        .ok_or_else(|| format!("no experiment named {experiment_name}"))?;
    let section = nlogox
        .section_path("experiments")
        .ok_or_else(|| "model has no <experiments> section".to_owned())?;
    nlogox.delete_experiment(idx).map_err(|e| e.to_string())?;
    let count = nlogox.experiment_elements().len();
    let before = (idx < count).then_some(idx);
    nlogox
        .insert_element(&section, before, exp_xml.trim_start())
        .map_err(|e| e.to_string())?;
    Ok(nlogox.into_text())
}

pub fn design_string_rows(
    base: &Experiment,
    design: &Design,
) -> Result<(Vec<String>, Vec<Vec<String>>), String> {
    if !design.is_active() {
        // One row per BehaviorSpace combination.
        let mut one_rep = base.clone();
        one_rep.repetitions = 1;
        let runs = one_rep.runs();
        let names: Vec<String> = base.variables.iter().map(|v| v.name.clone()).collect();
        // A run of a sub-experiment may leave a variable unset: an empty cell.
        let rows: Vec<Vec<String>> = runs
            .into_iter()
            .map(|r| {
                names
                    .iter()
                    .map(|name| {
                        r.values
                            .iter()
                            .find(|(n, _)| n == name)
                            .map_or_else(String::new, |(_, v)| v.clone())
                    })
                    .collect()
            })
            .collect();
        return Ok((names, rows));
    }
    let table = design.rows()?;
    let names: Vec<String> = design.ranges.iter().map(|r| r.name.clone()).collect();
    let rows: Vec<Vec<String>> = table
        .into_iter()
        .map(|r| r.into_iter().map(format_netlogo_float).collect())
        .collect();
    Ok((names, rows))
}

// ---- Seeded PRNG (SplitMix64) for deterministic LHS and Morris --------------------------

pub(crate) struct Rng(pub(crate) u64);

impl Rng {
    pub(crate) fn new(seed: u64) -> Self {
        Self(seed)
    }

    pub(crate) fn next_u64(&mut self) -> u64 {
        self.0 = self.0.wrapping_add(0x9e3779b97f4a7c15);
        let mut z = self.0;
        z = (z ^ (z >> 30)).wrapping_mul(0xbf58476d1ce4e5b9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94d049bb133111eb);
        z ^ (z >> 31)
    }

    /// Uniform float in `[0, 1)`.
    pub(crate) fn next_f64(&mut self) -> f64 {
        ((self.next_u64() >> 11) as f64) * (1.0 / ((1u64 << 53) as f64))
    }

    pub(crate) fn usize_below(&mut self, bound: usize) -> usize {
        (self.next_u64() % (bound as u64)) as usize
    }

    fn shuffle<T>(&mut self, slice: &mut [T]) {
        for i in (1..slice.len()).rev() {
            let j = self.usize_below(i + 1);
            slice.swap(i, j);
        }
    }
}

// ---- Latin Hypercube Sampling -------------------------------------------------------

/// Stratified Latin hypercube sample in `[0, 1)^d` using one candidate design.
pub fn lhs_unit(n: usize, d: usize, seed: u64) -> Vec<Vec<f64>> {
    lhs_unit_maximin(n, d, seed, 1)
}

/// Generates `tries` seeded Latin hypercube candidates and returns the one with the largest
/// minimum pairwise Euclidean distance. Each variable's range is divided into `n` equal strata
/// `[k/n, (k+1)/n)`, and each stratum is used exactly once per variable.
pub fn lhs_unit_maximin(n: usize, d: usize, seed: u64, tries: usize) -> Vec<Vec<f64>> {
    if n == 0 || d == 0 {
        return vec![vec![0.0; d]; n];
    }
    let tries = tries.max(1);
    let mut best = lhs_candidate(n, d, seed);
    let mut best_distance = min_pairwise_distance_squared(&best);
    for candidate_idx in 1..tries {
        let candidate_seed =
            seed.wrapping_add((candidate_idx as u64).wrapping_mul(0x9e3779b97f4a7c15));
        let candidate = lhs_candidate(n, d, candidate_seed);
        let distance = min_pairwise_distance_squared(&candidate);
        if distance > best_distance {
            best = candidate;
            best_distance = distance;
        }
    }
    best
}

fn lhs_candidate(n: usize, d: usize, seed: u64) -> Vec<Vec<f64>> {
    let mut rng = Rng::new(seed);
    let mut cols: Vec<Vec<f64>> = Vec::with_capacity(d);
    for _ in 0..d {
        let mut perm: Vec<usize> = (0..n).collect();
        rng.shuffle(&mut perm);
        let col: Vec<f64> = perm
            .into_iter()
            .map(|stratum| (stratum as f64 + rng.next_f64()) / (n as f64))
            .collect();
        cols.push(col);
    }
    (0..n)
        .map(|i| (0..d).map(|j| cols[j][i]).collect())
        .collect()
}

fn min_pairwise_distance_squared(points: &[Vec<f64>]) -> f64 {
    let mut minimum = f64::INFINITY;
    for (i, left) in points.iter().enumerate() {
        for right in &points[i + 1..] {
            let distance = left
                .iter()
                .zip(right)
                .map(|(&a, &b)| (a - b) * (a - b))
                .sum();
            minimum = minimum.min(distance);
        }
    }
    minimum
}

// ---- Morris Elementary-Effects Trajectories -----------------------------------------

/// Generates `n` Morris trajectories in `[0, 1]^d` over a `p`-level grid, each of `d + 1` rows
/// where consecutive rows differ in exactly one coordinate by `+- p / (2 * (p - 1))`.
pub fn morris_unit(n: usize, d: usize, levels: usize, seed: u64) -> Result<Vec<Vec<f64>>, String> {
    if levels < 2 || !levels.is_multiple_of(2) {
        return Err(format!(
            "Morris grid levels must be an even integer >= 2 (got {levels})"
        ));
    }
    let mut rng = Rng::new(seed);
    let delta_steps = levels / 2;
    let denom = (levels - 1) as f64;
    let max_base_idx = levels - 1 - delta_steps;
    let mut out = Vec::with_capacity(n * (d + 1));

    for _ in 0..n {
        // Base point x* chosen uniformly from {0, 1/(p-1), ..., 1 - delta} so x* + delta <= 1.
        let mut current: Vec<usize> = (0..d).map(|_| rng.usize_below(max_base_idx + 1)).collect();
        // Random permutation of the d dimensions for this trajectory.
        let mut order: Vec<usize> = (0..d).collect();
        rng.shuffle(&mut order);

        out.push(current.iter().map(|&idx| (idx as f64) / denom).collect());
        for &dim in &order {
            // Randomly step +delta or -delta when both stay on the grid; from x* in
            // 0..=max_base_idx, +delta_steps is always in 0..levels. If current[dim] >= delta_steps
            // and current[dim] + delta_steps < levels, pick randomly; otherwise step in the
            // valid direction.
            let can_up = current[dim] + delta_steps < levels;
            let can_down = current[dim] >= delta_steps;
            let up = match (can_up, can_down) {
                (true, true) => (rng.next_u64() & 1) == 0,
                (true, false) => true,
                (false, true) => false,
                (false, false) => true,
            };
            if up {
                current[dim] += delta_steps;
            } else {
                current[dim] -= delta_steps;
            }
            out.push(current.iter().map(|&idx| (idx as f64) / denom).collect());
        }
    }
    Ok(out)
}

// ---- Sobol (Joe & Kuo direction numbers) + Saltelli's scheme ------------------------

/// Joe & Kuo (`new-joe-kuo-6.21201`) primitive polynomials `(s, a, m_init)` for dimensions
/// 2..=40 (covering up to 20 model variables in Saltelli's `2D`-dimensional Sobol sequence).
/// Dimension 1 uses the standard van der Corput sequence (`v[i] = 1 << (32 - i)`).
const JOE_KUO: &[(u32, u32, &[u32])] = &[
    (1, 0, &[1]),
    (2, 1, &[1, 3]),
    (3, 1, &[1, 3, 1]),
    (3, 2, &[1, 1, 1]),
    (4, 1, &[1, 1, 3, 3]),
    (4, 4, &[1, 3, 5, 13]),
    (5, 2, &[1, 1, 5, 5, 17]),
    (5, 4, &[1, 1, 5, 5, 5]),
    (5, 7, &[1, 1, 7, 11, 19]),
    (5, 11, &[1, 1, 5, 1, 1]),
    (5, 13, &[1, 1, 1, 3, 11]),
    (5, 14, &[1, 3, 5, 5, 31]),
    (6, 1, &[1, 3, 3, 9, 7, 49]),
    (6, 13, &[1, 1, 1, 15, 21, 21]),
    (6, 16, &[1, 3, 1, 13, 27, 49]),
    (6, 19, &[1, 1, 1, 15, 7, 5]),
    (6, 22, &[1, 3, 1, 15, 13, 25]),
    (6, 25, &[1, 1, 5, 5, 19, 61]),
    (7, 1, &[1, 3, 7, 11, 23, 15, 103]),
    (7, 4, &[1, 3, 7, 13, 13, 15, 69]),
    (7, 7, &[1, 1, 3, 13, 7, 35, 63]),
    (7, 8, &[1, 3, 5, 9, 1, 25, 53]),
    (7, 14, &[1, 3, 1, 13, 9, 35, 107]),
    (7, 19, &[1, 3, 1, 5, 27, 61, 31]),
    (7, 21, &[1, 1, 5, 11, 19, 41, 61]),
    (7, 28, &[1, 3, 5, 3, 3, 13, 69]),
    (7, 31, &[1, 1, 7, 13, 1, 19, 1]),
    (7, 32, &[1, 3, 7, 5, 13, 19, 59]),
    (7, 37, &[1, 1, 3, 9, 25, 29, 41]),
    (7, 41, &[1, 3, 5, 13, 23, 1, 55]),
    (7, 42, &[1, 3, 7, 3, 13, 59, 17]),
    (7, 50, &[1, 1, 5, 13, 11, 43, 55]),
    (7, 55, &[1, 3, 5, 5, 29, 35, 95]),
    (7, 56, &[1, 1, 7, 11, 9, 41, 13]),
    (7, 59, &[1, 3, 5, 1, 9, 9, 29]),
    (7, 62, &[1, 1, 3, 5, 1, 37, 33]),
    (8, 14, &[1, 1, 7, 7, 29, 27, 115, 19]),
    (8, 21, &[1, 3, 7, 7, 3, 29, 115, 233]),
    (8, 22, &[1, 1, 5, 9, 15, 35, 61, 189]),
];

fn direction_numbers(dim: usize) -> Vec<u32> {
    let mut v = vec![0u32; 32];
    if dim == 0 {
        for (i, vi) in v.iter_mut().enumerate() {
            *vi = 1u32 << (31 - i);
        }
        return v;
    }
    let (s, a, m) = JOE_KUO[dim - 1];
    let s = s as usize;
    for i in 0..s {
        v[i] = m[i] << (31 - i);
    }
    for i in s..32 {
        let mut next = v[i - s] ^ (v[i - s] >> s);
        for k in 1..s {
            if ((a >> (s - 1 - k)) & 1) != 0 {
                next ^= v[i - k];
            }
        }
        v[i] = next;
    }
    v
}

/// Generates the first `n` points of the unscrambled `total_dims`-dimensional Sobol sequence
/// in `[0, 1)^total_dims`, using Gray-code order (matching `scipy.stats.qmc.Sobol(scramble=False)`).
pub fn sobol_sequence(n: usize, total_dims: usize) -> Result<Vec<Vec<f64>>, String> {
    if total_dims > JOE_KUO.len() + 1 {
        return Err(format!(
            "Sobol supports up to {} variables ({} total dimensions)",
            JOE_KUO.len().div_ceil(2),
            JOE_KUO.len() + 1
        ));
    }
    let dirs: Vec<Vec<u32>> = (0..total_dims).map(direction_numbers).collect();
    let mut x = vec![0u32; total_dims];
    let scale = 1.0 / ((1u64 << 32) as f64);
    let mut out = Vec::with_capacity(n);
    for i in 0..n {
        if i > 0 {
            // Position of the rightmost zero bit of (i - 1).
            let c = ((i - 1) as u32).trailing_ones() as usize;
            for j in 0..total_dims {
                x[j] ^= dirs[j][c];
            }
        }
        out.push(x.iter().map(|&xj| (xj as f64) * scale).collect());
    }
    Ok(out)
}

/// Saltelli's sampling scheme over `[0, 1)^d`, matching `SALib.sample.saltelli.sample` with
/// unscrambled Sobol points.
pub fn saltelli_unit(n: usize, d: usize, second_order: bool) -> Result<Vec<Vec<f64>>, String> {
    let base = sobol_sequence(n, 2 * d)?;
    let rows_per_sample = if second_order { 2 * d + 2 } else { d + 2 };
    let mut out = Vec::with_capacity(n * rows_per_sample);
    for pt in &base {
        let a = &pt[..d];
        let b = &pt[d..2 * d];
        // Matrix A row
        out.push(a.to_vec());
        // Cross-sample AB^k rows
        for k in 0..d {
            let mut ab = a.to_vec();
            ab[k] = b[k];
            out.push(ab);
        }
        // Cross-sample BA^k rows (when calc_second_order is enabled)
        if second_order {
            for k in 0..d {
                let mut ba = b.to_vec();
                ba[k] = a[k];
                out.push(ba);
            }
        }
        // Matrix B row
        out.push(b.to_vec());
    }
    Ok(out)
}

/// First-order and total-order Sobol indices estimated with Saltelli's sampling scheme.
///
/// The closure receives each parameter vector in `[0, 1)^d`. The design is the deterministic,
/// unscrambled Sobol sequence (there is no seed); `n` is the base sample size and the closure
/// runs `n * (d + 2)` times. First order is `V_i = (1/N) sum f(B) (f(AB_i) - f(A))` and total
/// order (Jansen) is `V_Ti = (1/2N) sum (f(A) - f(AB_i))^2`, both divided by the variance of the
/// outputs over A and B (Saltelli et al. 2010, Computer Physics Communications 181, 259,
/// table 2). Outputs are standardized first, as SALib does, and the variance divides by `2N`.
#[derive(Debug, Clone, PartialEq)]
pub struct SobolIndices {
    pub first_order: Vec<f64>,
    pub total_order: Vec<f64>,
}

/// Evaluates `f` over a Saltelli design and estimates first- and total-order indices.
pub fn sobol_indices<F>(n: usize, d: usize, f: F) -> Result<SobolIndices, String>
where
    F: Fn(&[f64]) -> f64,
{
    if n < 2 {
        return Err("Sobol sample size must be at least 2".into());
    }
    if d == 0 {
        return Err("Sobol requires at least one variable".into());
    }

    let rows = saltelli_unit(n, d, false)?;
    // Each block of `saltelli_unit(.., false)` is `[A, AB_1, ..., AB_d, B]`, where AB_i is A
    // with column i taken from B; the estimators below index it that way.
    let step = d + 2;
    if rows.len() != n * step {
        return Err("the Saltelli design has an unexpected number of rows".into());
    }
    let values: Vec<f64> = rows.iter().map(|row| f(row)).collect();
    if values.iter().any(|value| !value.is_finite()) {
        return Err("Sobol closure returned a non-finite value".into());
    }

    // SALib standardizes all model outputs before applying the estimators. This also makes the
    // calculations translation invariant for finite samples.
    let mean = values.iter().sum::<f64>() / values.len() as f64;
    let variance_population = values
        .iter()
        .map(|value| (value - mean).powi(2))
        .sum::<f64>()
        / values.len() as f64;
    if !variance_population.is_finite() || variance_population <= 0.0 {
        return Err("Sobol closure has zero or unrepresentable output variance".into());
    }
    let std = variance_population.sqrt();
    let normalized: Vec<f64> = values.iter().map(|value| (value - mean) / std).collect();

    let a = |i: usize| normalized[i * step];
    let b = |i: usize| normalized[i * step + step - 1];
    let mean_ab = mean_normalized(&normalized, n, step);
    let variance = normalized
        .iter()
        .enumerate()
        .filter(|(index, _)| *index % step == 0 || *index % step == step - 1)
        .map(|(_, value)| (value - mean_ab).powi(2))
        .sum::<f64>()
        / (2 * n) as f64;
    if !variance.is_finite() || variance <= 0.0 {
        return Err("Sobol closure has no output variance over the A and B samples".into());
    }

    let mut first_order = Vec::with_capacity(d);
    let mut total_order = Vec::with_capacity(d);
    for variable in 0..d {
        let ab = |i: usize| normalized[i * step + 1 + variable];
        let first = (0..n).map(|i| b(i) * (ab(i) - a(i))).sum::<f64>() / n as f64 / variance;
        let total = (0..n).map(|i| 0.5 * (a(i) - ab(i)).powi(2)).sum::<f64>() / n as f64 / variance;
        first_order.push(first);
        total_order.push(total);
    }
    Ok(SobolIndices {
        first_order,
        total_order,
    })
}

fn mean_normalized(values: &[f64], n: usize, step: usize) -> f64 {
    values
        .iter()
        .enumerate()
        .filter(|(index, _)| *index % step == 0 || *index % step == step - 1)
        .map(|(_, value)| *value)
        .sum::<f64>()
        / (2 * n) as f64
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::behaviorspace::find_experiment;

    /// A run's design row comes from its settings, whatever other swept values it was crossed
    /// with and whatever its run number; the values round-trip through NetLogo's text.
    #[test]
    fn row_of_settings_matches_the_runs_values() {
        let names = vec!["a".to_owned(), "b".to_owned()];
        let table = vec![
            vec![0.1, 2.0],
            vec![0.30000000000000004, 5.5],
            vec![0.7, 1e-5],
        ];
        fn run<'a>(a: &'a str, b: &'a str) -> Vec<(&'a str, &'a str)> {
            vec![("seed", "7"), ("A", a), ("b", b)]
        }
        let row = |i: usize| -> Vec<String> {
            table[i].iter().map(|&v| format_netlogo_float(v)).collect()
        };
        let (r1, r2) = (row(1), row(2));
        let r = run(&r1[0], &r1[1]);
        assert_eq!(row_of_settings(&names, &table, r.iter().copied()), Some(2));
        let r = run(&r2[0], &r2[1]);
        assert_eq!(row_of_settings(&names, &table, r.iter().copied()), Some(3));
        let r = run("0.5", "2");
        assert_eq!(row_of_settings(&names, &table, r.iter().copied()), None);
        let missing = [("a", "0.1")];
        assert_eq!(
            row_of_settings(&names, &table, missing.iter().copied()),
            None
        );
    }

    /// With scrambling off, the Saltelli sample for a given base size equals SALib's for
    /// the same problem, value for value.
    #[test]
    fn saltelli_sobol_matches_salib_value_for_value() {
        // Problem: 3 variables on [0, 1], base sample size N = 4, calc_second_order = true ->
        // N * (2D + 2) = 4 * 8 = 32 rows; calc_second_order = false -> N * (D + 2) = 20 rows.
        // Expected base 6D Sobol points from Joe & Kuo (`scipy.stats.qmc.Sobol(6, scramble=False).random(4)`):
        // i=0: [0.0,   0.0,   0.0,   0.0,   0.0,   0.0]
        // i=1: [0.5,   0.5,   0.5,   0.5,   0.5,   0.5]
        // i=2: [0.75,  0.25,  0.25,  0.25,  0.75,  0.75]
        // i=3: [0.25,  0.75,  0.75,  0.75,  0.25,  0.25]
        let base = sobol_sequence(4, 6).unwrap();
        assert_eq!(base[0], vec![0.0, 0.0, 0.0, 0.0, 0.0, 0.0]);
        assert_eq!(base[1], vec![0.5, 0.5, 0.5, 0.5, 0.5, 0.5]);
        assert_eq!(base[2], vec![0.75, 0.25, 0.25, 0.25, 0.75, 0.75]);
        assert_eq!(base[3], vec![0.25, 0.75, 0.75, 0.75, 0.25, 0.25]);

        let s = saltelli_unit(4, 3, true).unwrap();
        assert_eq!(s.len(), 32);
        // Sample i=2 (rows 16..24): A = [0.75, 0.25, 0.25], B = [0.25, 0.75, 0.75]
        assert_eq!(s[16], vec![0.75, 0.25, 0.25]); // A
        assert_eq!(s[17], vec![0.25, 0.25, 0.25]); // AB_0
        assert_eq!(s[18], vec![0.75, 0.75, 0.25]); // AB_1
        assert_eq!(s[19], vec![0.75, 0.25, 0.75]); // AB_2
        assert_eq!(s[20], vec![0.75, 0.75, 0.75]); // BA_0
        assert_eq!(s[21], vec![0.25, 0.25, 0.75]); // BA_1
        assert_eq!(s[22], vec![0.25, 0.75, 0.25]); // BA_2
        assert_eq!(s[23], vec![0.25, 0.75, 0.75]); // B

        // Scaled to Ishigami bounds [-pi, pi]:
        let design = Design {
            method: DesignMethod::Sobol,
            samples: 4,
            seed: 42,
            second_order: false,
            levels: 4,
            maximin_tries: 1,
            ranges: vec![
                VariableRange {
                    name: "x1".into(),
                    min: -10.0,
                    max: 10.0,
                },
                VariableRange {
                    name: "x2".into(),
                    min: 0.0,
                    max: 100.0,
                },
            ],
            table: Vec::new(),
        };
        let table = design.generate().unwrap();
        assert_eq!(table.len(), 4 * (2 + 2));
        assert_eq!(table[0], vec![-10.0, 0.0]);
        assert_eq!(table[4], vec![0.0, 50.0]);
    }

    #[test]
    fn sobol_indices_match_ishigami_analytical_values() {
        // Ishigami function, a = 7, b = 0.1; closed-form indices from Homma and Saltelli (1996),
        // Reliability Engineering and System Safety 52, 1-17, and Saltelli et al. (2008), Global
        // Sensitivity Analysis: The Primer. By hand: V = 49/8 + pi^4/50 + pi^8/1800 + 1/2 =
        // 13.84459, V1 = 0.5 (1 + pi^4/50)^2 = 4.34589, V2 = 49/8 = 6.125, V13 = 8 b^2 pi^8 / 225
        // = 3.37370, so S = (0.3139, 0.4424, 0) and ST = (0.5576, 0.4424, 0.2437).
        let a: f64 = 7.0;
        let b: f64 = 0.1;
        let pi: f64 = std::f64::consts::PI;
        let variance = a.powi(2) / 8.0 + b * pi.powi(4) / 5.0 + b.powi(2) * pi.powi(8) / 18.0 + 0.5;
        let expected_first = [
            0.5 * (1.0 + b * pi.powi(4) / 5.0).powi(2) / variance,
            a.powi(2) / 8.0 / variance,
            0.0,
        ];
        let interaction_13 = 8.0 * b.powi(2) * pi.powi(8) / 225.0 / variance;
        let expected_total = [
            expected_first[0] + interaction_13,
            expected_first[1],
            interaction_13,
        ];

        let indices = sobol_indices(2048, 3, |unit| {
            let x1 = -pi + 2.0 * pi * unit[0];
            let x2 = -pi + 2.0 * pi * unit[1];
            let x3 = -pi + 2.0 * pi * unit[2];
            x1.sin() + a * x2.sin().powi(2) + b * x3.powi(4) * x1.sin()
        })
        .unwrap();

        let by_hand_first = [0.3139, 0.4424, 0.0];
        let by_hand_total = [0.5576, 0.4424, 0.2437];
        for i in 0..3 {
            assert!((expected_first[i] - by_hand_first[i]).abs() < 1e-4);
            assert!((expected_total[i] - by_hand_total[i]).abs() < 1e-4);
            assert!(
                (indices.first_order[i] - expected_first[i]).abs() < 0.03,
                "S{i}"
            );
            assert!(
                (indices.total_order[i] - expected_total[i]).abs() < 0.03,
                "ST{i}"
            );
        }
    }

    #[test]
    fn sobol_indices_of_an_additive_function_by_hand() {
        // f = x0 + 2 x1 on U[0,1)^2: Var(x0) = 1/12 and Var(2 x1) = 4/12, so the total is 5/12
        // and S = ST = (1/5, 4/5). There is no interaction, so first and total order agree.
        let indices = sobol_indices(1024, 2, |x| x[0] + 2.0 * x[1]).unwrap();
        for (got, want) in indices.first_order.iter().zip([0.2, 0.8]) {
            assert!((got - want).abs() < 0.02, "{got} {want}");
        }
        for (got, want) in indices.total_order.iter().zip([0.2, 0.8]) {
            assert!((got - want).abs() < 0.02, "{got} {want}");
        }
        // Shifting and scaling the output changes no index.
        let scaled = sobol_indices(1024, 2, |x| 3.0 * (x[0] + 2.0 * x[1]) + 10.0).unwrap();
        for i in 0..2 {
            assert!((scaled.first_order[i] - indices.first_order[i]).abs() < 1e-9);
            assert!((scaled.total_order[i] - indices.total_order[i]).abs() < 1e-9);
        }
    }

    #[test]
    fn sobol_indices_reject_unusable_closures_and_sizes() {
        assert!(sobol_indices(64, 2, |_| 1.0).is_err());
        assert!(sobol_indices(64, 2, |_| f64::NAN).is_err());
        assert!(sobol_indices(64, 2, |x| x[0] * 1.0e200).is_err());
        assert!(sobol_indices(1, 2, |x| x[0]).is_err());
        assert!(sobol_indices(64, 0, |_| 1.0).is_err());
    }

    /// Every variable's range is divided into as many strata as rows, and each stratum is
    /// used exactly once; the same seed gives the same table.
    #[test]
    fn latin_hypercube_uses_every_stratum_once_and_is_seeded() {
        let n = 25;
        let design = Design {
            method: DesignMethod::LatinHypercube,
            samples: n,
            seed: 12345,
            second_order: true,
            levels: 4,
            maximin_tries: 1,
            ranges: vec![
                VariableRange {
                    name: "a".into(),
                    min: 10.0,
                    max: 60.0,
                },
                VariableRange {
                    name: "b".into(),
                    min: -5.0,
                    max: 5.0,
                },
                VariableRange {
                    name: "c".into(),
                    min: 0.0,
                    max: 1.0,
                },
            ],
            table: Vec::new(),
        };
        let t1 = design.generate().unwrap();
        let t2 = design.generate().unwrap();
        assert_eq!(t1, t2, "same seed gives the exact same table");
        assert_eq!(t1.len(), n);

        let mut other = design.clone();
        other.seed = 12346;
        assert_ne!(t1, other.generate().unwrap());

        for (col_idx, r) in design.ranges.iter().enumerate() {
            let mut strata = vec![false; n];
            for row in &t1 {
                let v = row[col_idx];
                assert!(v >= r.min && v < r.max);
                let u = (v - r.min) / (r.max - r.min);
                let s = (u * (n as f64)).floor() as usize;
                assert!(!strata[s], "stratum {s} used twice in column {col_idx}");
                strata[s] = true;
            }
            assert!(strata.into_iter().all(|b| b));
        }
    }

    #[test]
    fn maximin_is_seeded_and_selects_a_better_candidate() {
        // The maximin criterion (the Latin hypercube with the largest minimum point distance)
        // is Morris, M. D. and Mitchell, T. J. (1995), J. Stat. Plann. Inference 43, 381-402,
        // after the maximin designs of Johnson, Moore and Ylvisaker (1990), JSPI 26, 131-148.
        // The stratification is McKay, Beckman and Conover (1979), Technometrics 21, 239-245.
        let baseline = lhs_unit(16, 3, 7);
        let selected = lhs_unit_maximin(16, 3, 7, 12);
        assert_eq!(selected, lhs_unit_maximin(16, 3, 7, 12));
        assert_eq!(lhs_unit_maximin(16, 3, 7, 0), baseline);
        assert_eq!(lhs_unit_maximin(16, 3, 7, 1), baseline);

        // More candidates never make the minimum distance smaller, and some number of
        // candidates picks a design other than the first.
        let mut previous = min_pairwise_distance_squared(&baseline);
        let mut changed = false;
        for tries in 2..=12 {
            let design = lhs_unit_maximin(16, 3, 7, tries);
            let distance = min_pairwise_distance_squared(&design);
            assert!(
                distance >= previous,
                "tries {tries}: {distance} < {previous}"
            );
            previous = distance;
            changed |= design != baseline;
        }
        assert!(changed);

        for column in 0..3 {
            let mut strata = [false; 16];
            for row in &selected {
                strata[(row[column] * 16.0).floor() as usize] = true;
            }
            assert!(strata.into_iter().all(|used| used));
        }
    }

    #[test]
    fn minimum_pairwise_distance_by_hand() {
        // (0,0), (0.5,0.5), (1,0): squared distances 0.5, 1.0 and 0.5, so the minimum is 0.5.
        let points = [vec![0.0, 0.0], vec![0.5, 0.5], vec![1.0, 0.0]];
        assert_eq!(min_pairwise_distance_squared(&points), 0.5);
        assert_eq!(min_pairwise_distance_squared(&[vec![0.3]]), f64::INFINITY);
        // Degenerate sizes: no rows, or rows with no variables.
        assert!(lhs_unit_maximin(0, 3, 1, 5).is_empty());
        assert_eq!(lhs_unit_maximin(2, 0, 1, 5), vec![Vec::<f64>::new(); 2]);
        assert_eq!(lhs_unit_maximin(1, 2, 1, 5).len(), 1);
    }

    /// Morris trajectories have the step and level structure SALib's Morris analysis expects.
    #[test]
    fn morris_trajectories_have_one_elementary_effect_step_per_variable() {
        let d = 4;
        let trajectories = 8;
        let levels = 4;
        let unit = morris_unit(trajectories, d, levels, 99).unwrap();
        assert_eq!(unit.len(), trajectories * (d + 1));
        let expected_delta = (levels as f64) / (2.0 * ((levels - 1) as f64)); // 2/3

        for t in 0..trajectories {
            let slice = &unit[t * (d + 1)..(t + 1) * (d + 1)];
            let mut changed_dims = vec![false; d];
            for step in 0..d {
                let prev = &slice[step];
                let next = &slice[step + 1];
                let diffs: Vec<(usize, f64)> = (0..d)
                    .map(|j| (j, (next[j] - prev[j]).abs()))
                    .filter(|(_, diff)| *diff > 1e-12)
                    .collect();
                assert_eq!(diffs.len(), 1, "exactly one coordinate changes per step");
                let (dim, diff) = diffs[0];
                assert!(
                    (diff - expected_delta).abs() < 1e-12,
                    "step size {diff} != {expected_delta}"
                );
                assert!(
                    !changed_dims[dim],
                    "dimension {dim} changed twice in trajectory"
                );
                changed_dims[dim] = true;
            }
            assert!(changed_dims.into_iter().all(|b| b));
        }
    }

    /// A design with one row per BehaviorSpace combination gives a run list identical to
    /// the BehaviorSpace experiment it came from, and exports cleanly to BehaviorSpace XML.
    #[test]
    fn runs_like_behaviorspace_and_exports_subexperiments() {
        const AA4: &str = include_str!("../../../corpus/own/aa4-combined/AA4-Combined.nlogox");
        let base = find_experiment(AA4, "N3-limit1").unwrap();
        let default_design = Design::default();
        assert_eq!(default_design.runs(&base).unwrap(), base.runs());

        let exported = export_to_behaviorspace(
            AA4,
            "N3-limit1",
            &Design {
                method: DesignMethod::LatinHypercube,
                samples: 3,
                seed: 7,
                ranges: vec![VariableRange {
                    name: "fertility".into(),
                    min: 0.1,
                    max: 0.2,
                }],
                ..Design::default()
            },
        )
        .unwrap();
        assert!(exported.contains("<subExperiment>"));
        assert!(logos_nlogox::Nlogox::parse(exported.clone()).is_ok());
        // NetLogo 7.0.4 reads the rows only inside `<subExperiments>`, as it writes them.
        let at = |s: &str| exported.find(s).unwrap();
        assert!(at("<subExperiments>") < at("<subExperiment>"));
        assert!(at("</subExperiment>") < at("</subExperiments>"));
        // Logos reads the export back with the design's rows.
        let back = find_experiment(&exported, "N3-limit1").unwrap();
        assert_eq!(back.sub_experiments.len(), 3);
    }

    /// The design's setup file, which NetLogo reads (`--setup-file`, the bridge's
    /// `experiments.load`), has its rows inside `<subExperiments>`: without the wrapper NetLogo
    /// 7.0.4 says the file has no such experiment (checked with its own headless BehaviorSpace).
    /// Logos reads the rows back from it.
    #[test]
    fn the_setup_file_wraps_its_rows_as_netlogo_7_does() {
        const AA4: &str = include_str!("../../../corpus/own/aa4-combined/AA4-Combined.nlogox");
        let base = find_experiment(AA4, "N3-limit1").unwrap();
        let design = Design {
            method: DesignMethod::LatinHypercube,
            samples: 4,
            seed: 3,
            ranges: vec![VariableRange {
                name: "fertility".into(),
                min: 0.1,
                max: 0.2,
            }],
            ..Design::default()
        };
        let xml = setup_file_xml(&base, &design).unwrap();
        assert_eq!(xml.matches("<subExperiments>").count(), 1, "{xml}");
        assert_eq!(xml.matches("</subExperiments>").count(), 1, "{xml}");
        let back = crate::behaviorspace::parse_experiments(&xml).unwrap();
        assert_eq!(back[0].sub_experiments.len(), 4);
        // No rows: no wrapper (NetLogo writes none for an experiment without sub-experiments).
        assert!(!experiment_xml_with_rows(&base, &[], &[]).contains("subExperiments"));
    }
}

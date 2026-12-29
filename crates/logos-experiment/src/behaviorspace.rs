//! BehaviorSpace experiments as stored in `.nlogox` files.
//!
//! Reads `enumeratedValueSet` and `steppedValueSet`, sub-experiments, run order, repetitions,
//! a time limit, the stop condition, metrics and setup/go commands, enough to list an
//! experiment's runs without starting NetLogo. Anything else is reported as unsupported rather
//! than ignored.
//! Running an experiment doesn't use this parser: the bridge reads experiments with NetLogo's
//! own loader (PROTOCOL.md section 5.4).

use quick_xml::Reader;
use quick_xml::events::{BytesStart, Event};

#[derive(Debug, thiserror::Error, PartialEq, Eq)]
pub enum ExperimentError {
    #[error("XML error: {0}")]
    Xml(String),
    #[error("experiment `{experiment}` uses {feature}, which is not supported yet")]
    Unsupported { experiment: String, feature: String },
    #[error("experiment `{0}` not found")]
    NotFound(String),
    #[error("bad value in experiment `{experiment}`: {detail}")]
    BadValue { experiment: String, detail: String },
}

/// One BehaviorSpace experiment.
#[derive(Debug, Clone, PartialEq)]
pub struct Experiment {
    pub name: String,
    pub repetitions: u64,
    pub sequential_run_order: bool,
    pub run_metrics_every_step: bool,
    pub setup: String,
    pub go: String,
    /// Maximum number of steps; 0 means no limit.
    pub time_limit: u64,
    pub exit_condition: String,
    /// A reporter checked after setup and each step; metrics are measured when it reports
    /// true. Only [`parse_experiments_full`] reads it.
    pub run_metrics_condition: String,
    /// Commands run before the first run, after each run, and after the last. Only
    /// [`parse_experiments_full`] reads them.
    pub pre_experiment: String,
    pub post_run: String,
    pub post_experiment: String,
    pub metrics: Vec<String>,
    /// Every variable the runs set, in the order of the output's columns: the experiment's
    /// constants (the first `constants`), then the variables only its sub-experiments set, in
    /// the order they first appear and with every value they give them. Names that differ in
    /// case are different variables, as in NetLogo's table.
    pub variables: Vec<Variable>,
    pub constants: usize,
    /// Sub-experiments (a design's rows, say): each runs the constants with its own value
    /// sets in place of those of the same name, one after another.
    pub sub_experiments: Vec<Vec<Variable>>,
}

/// A variable and the NetLogo literals it takes, in order.
#[derive(Debug, Clone, PartialEq)]
pub struct Variable {
    pub name: String,
    pub values: Vec<String>,
}

/// The variable settings for one run.
#[derive(Debug, Clone, PartialEq)]
pub struct RunSettings {
    /// BehaviorSpace's run number, starting at 1.
    pub run_number: u64,
    /// (variable, NetLogo literal) pairs in the experiment's variable order. A variable that
    /// only other sub-experiments set has no pair here.
    pub values: Vec<(String, String)>,
}

impl RunSettings {
    /// The commands that set this run's variables, one `set` per variable.
    pub fn set_commands(&self) -> String {
        self.values
            .iter()
            .map(|(name, literal)| format!("set {name} {literal}"))
            .collect::<Vec<_>>()
            .join("\n")
    }
}

impl Experiment {
    /// Whether it has pre-experiment, post-run or post-experiment commands or a metrics
    /// condition: what [`parse_experiments`] refuses, and what a file of the experiment's rows
    /// (`design::experiment_xml_with_rows`) doesn't carry. Only [`parse_experiments_full`]
    /// reads them; with the strict reading this is always false.
    pub fn has_hooks(&self) -> bool {
        [
            &self.pre_experiment,
            &self.post_run,
            &self.post_experiment,
            &self.run_metrics_condition,
        ]
        .iter()
        .any(|s| !s.trim().is_empty())
    }

    /// The runs of this experiment in BehaviorSpace order (`LabProtocol.refElements` at
    /// v7.0.4).
    ///
    /// With sequential run order, the last variable changes fastest and each combination is
    /// repeated `repetitions` times before moving to the next one. Otherwise the first variable
    /// changes fastest and the whole set of combinations is repeated.
    ///
    /// With sub-experiments, each one's combinations come in turn. A sub-experiment's value set
    /// takes the place of the constant of that name (the first one, if it names a variable
    /// twice), so the order of the variables, and which of them changes fastest, stays
    /// [`Experiment::variables`]'.
    pub fn runs(&self) -> Vec<RunSettings> {
        let elements: Vec<Vec<(String, String)>> = if self.sub_experiments.is_empty() {
            self.combinations(&self.variables.iter().collect::<Vec<_>>())
        } else {
            self.sub_experiments
                .iter()
                .flat_map(|sub| {
                    let sets: Vec<&Variable> = self
                        .variables
                        .iter()
                        .enumerate()
                        .filter_map(|(i, v)| {
                            sub.iter()
                                .find(|s| s.name == v.name)
                                .or((i < self.constants).then_some(v))
                        })
                        .collect();
                    self.combinations(&sets)
                })
                .collect()
        };
        let mut ordered = Vec::new();
        if self.sequential_run_order {
            for c in &elements {
                for _ in 0..self.repetitions {
                    ordered.push(c.clone());
                }
            }
        } else {
            for _ in 0..self.repetitions {
                ordered.extend(elements.iter().cloned());
            }
        }
        ordered
            .into_iter()
            .enumerate()
            .map(|(i, values)| RunSettings {
                run_number: i as u64 + 1,
                values,
            })
            .collect()
    }

    /// The combinations of `sets`' values: with sequential run order the last variable changes
    /// fastest, else the first.
    fn combinations(&self, sets: &[&Variable]) -> Vec<Vec<(String, String)>> {
        let count: usize = sets.iter().map(|v| v.values.len()).product();
        let combo = |mut i: usize| -> Vec<(String, String)> {
            let mut digits = vec![0; sets.len()];
            let order: Vec<usize> = if self.sequential_run_order {
                (0..sets.len()).rev().collect()
            } else {
                (0..sets.len()).collect()
            };
            for k in order {
                let n = sets[k].values.len();
                digits[k] = i % n;
                i /= n;
            }
            sets.iter()
                .zip(digits)
                .map(|(v, d)| (v.name.clone(), v.values[d].clone()))
                .collect()
        };
        (0..count).map(combo).collect()
    }
}

/// Reads every experiment in a `.nlogox` document, refusing what listing the runs can't
/// show: a metrics condition and pre-experiment, post-run and post-experiment commands.
pub fn parse_experiments(xml: &str) -> Result<Vec<Experiment>, ExperimentError> {
    parse(xml, true, None)
}

/// Reads every experiment, including a metrics condition and the pre-experiment, post-run and
/// post-experiment commands, as the native engine's runner needs them. Sub-experiments are
/// still refused.
pub fn parse_experiments_full(xml: &str) -> Result<Vec<Experiment>, ExperimentError> {
    parse(xml, false, None)
}

/// `only` reads just the experiment of that name, so another experiment in the file that
/// uses something unsupported doesn't stop this one.
fn parse(xml: &str, strict: bool, only: Option<&str>) -> Result<Vec<Experiment>, ExperimentError> {
    let mut reader = Reader::from_str(xml);
    let mut out = Vec::new();
    let mut current: Option<Experiment> = None;
    let mut text_target: Option<&'static str> = None;
    let mut text = String::new();
    let mut variable: Option<Variable> = None;
    let mut stepped: Option<(String, Decimal, Decimal, Decimal)> = None;
    let mut skipping = false;
    // Inside a `<subExperiment>`: its value sets go to the experiment's last sub-experiment.
    let mut in_sub = false;

    loop {
        let event = reader
            .read_event()
            .map_err(|e| ExperimentError::Xml(e.to_string()))?;
        if skipping {
            match &event {
                Event::End(e) if e.name().as_ref() == b"experiment" => skipping = false,
                Event::Eof => break,
                _ => {}
            }
            continue;
        }
        match event {
            Event::Start(ref e) | Event::Empty(ref e) if current.is_none() => {
                if e.name().as_ref() == b"experiment" {
                    let name = attr(e, "name")?.unwrap_or_default();
                    if only.is_some_and(|o| o != name) {
                        skipping = matches!(event, Event::Start(_));
                        continue;
                    }
                    current = Some(Experiment {
                        name,
                        repetitions: attr(e, "repetitions")?
                            .and_then(|r| r.parse().ok())
                            .unwrap_or(1),
                        sequential_run_order: attr(e, "sequentialRunOrder")?.as_deref()
                            != Some("false"),
                        run_metrics_every_step: attr(e, "runMetricsEveryStep")?.as_deref()
                            == Some("true"),
                        setup: String::new(),
                        go: String::new(),
                        // NetLogo 7 writes the limit as an attribute; an older
                        // `<timeLimit steps="...">` element is still read below.
                        time_limit: attr(e, "timeLimit")?
                            .and_then(|s| s.parse().ok())
                            .unwrap_or(0),
                        exit_condition: String::new(),
                        run_metrics_condition: String::new(),
                        pre_experiment: String::new(),
                        post_run: String::new(),
                        post_experiment: String::new(),
                        metrics: Vec::new(),
                        variables: Vec::new(),
                        constants: 0,
                        sub_experiments: Vec::new(),
                    });
                }
            }
            Event::Start(ref e) | Event::Empty(ref e) => {
                let empty = matches!(event, Event::Empty(_));
                let exp = current.as_mut().expect("inside an experiment");
                let unsupported = |feature: &str| ExperimentError::Unsupported {
                    experiment: exp.name.clone(),
                    feature: feature.to_owned(),
                };
                match e.name().as_ref() {
                    // An empty element like <setup/> has no text and no end tag.
                    b"setup"
                    | b"go"
                    | b"metric"
                    | b"exitCondition"
                    | b"preExperiment"
                    | b"postRun"
                    | b"postExperiment"
                    | b"runMetricsCondition"
                        if empty => {}
                    b"setup" => text_target = Some("setup"),
                    b"go" => text_target = Some("go"),
                    b"metric" => text_target = Some("metric"),
                    b"exitCondition" => text_target = Some("exitCondition"),
                    b"timeLimit" => {
                        exp.time_limit = attr(e, "steps")?.and_then(|s| s.parse().ok()).unwrap_or(0)
                    }
                    b"enumeratedValueSet" => {
                        variable = Some(Variable {
                            name: attr(e, "variable")?.unwrap_or_default(),
                            values: Vec::new(),
                        });
                        if empty {
                            finish_value_set(exp, in_sub, variable.take(), stepped.take())?;
                        }
                    }
                    b"value" => {
                        if let (Some(v), Some(value)) = (variable.as_mut(), attr(e, "value")?) {
                            v.values.push(value);
                        }
                    }
                    b"steppedValueSet" => {
                        let num = |name: &str| -> Result<Decimal, ExperimentError> {
                            attr(e, name)?
                                .and_then(|s| Decimal::parse(&s))
                                .ok_or_else(|| ExperimentError::BadValue {
                                    experiment: exp.name.clone(),
                                    detail: format!("steppedValueSet needs a numeric {name}"),
                                })
                        };
                        stepped = Some((
                            attr(e, "variable")?.unwrap_or_default(),
                            num("first")?,
                            num("step")?,
                            num("last")?,
                        ));
                        // `<steppedValueSet .../>` has no end tag to finish it at.
                        if empty {
                            finish_value_set(exp, in_sub, variable.take(), stepped.take())?;
                        }
                    }
                    b"preExperiment" | b"postRun" | b"postExperiment" => {
                        text_target = Some("ignored-if-empty")
                    }
                    b"runMetricsCondition" if strict => {
                        return Err(unsupported("a run metrics condition"));
                    }
                    b"runMetricsCondition" => text_target = Some("runMetricsCondition"),
                    b"subExperiment" => {
                        exp.sub_experiments.push(Vec::new());
                        in_sub = !empty;
                    }
                    _ => {}
                }
            }
            Event::Text(t) => {
                if text_target.is_some() {
                    text.push_str(
                        &t.decode()
                            .map_err(|e| ExperimentError::Xml(e.to_string()))?,
                    );
                }
            }
            Event::CData(t) => {
                if text_target.is_some() {
                    text.push_str(&String::from_utf8_lossy(&t));
                }
            }
            Event::GeneralRef(r) => {
                if text_target.is_some() {
                    let name = String::from_utf8_lossy(&r).into_owned();
                    text.push_str(match name.as_str() {
                        "lt" => "<",
                        "gt" => ">",
                        "amp" => "&",
                        "quot" => "\"",
                        "apos" => "'",
                        _ => return Err(ExperimentError::Xml(format!("unknown entity &{name};"))),
                    });
                }
            }
            Event::End(e) => {
                let Some(exp) = current.as_mut() else {
                    continue;
                };
                match e.name().as_ref() {
                    b"setup"
                    | b"go"
                    | b"metric"
                    | b"exitCondition"
                    | b"preExperiment"
                    | b"postRun"
                    | b"postExperiment"
                    | b"runMetricsCondition" => {
                        let value = std::mem::take(&mut text);
                        match text_target.take() {
                            Some("setup") => exp.setup = value,
                            Some("go") => exp.go = value,
                            Some("metric") => exp.metrics.push(value),
                            Some("exitCondition") => exp.exit_condition = value,
                            Some("runMetricsCondition") => exp.run_metrics_condition = value,
                            _ if !strict => match e.name().as_ref() {
                                b"preExperiment" => exp.pre_experiment = value,
                                b"postRun" => exp.post_run = value,
                                _ => exp.post_experiment = value,
                            },
                            _ => {
                                if !value.trim().is_empty() {
                                    return Err(ExperimentError::Unsupported {
                                        experiment: exp.name.clone(),
                                        feature: format!(
                                            "<{}> commands",
                                            String::from_utf8_lossy(e.name().as_ref())
                                        ),
                                    });
                                }
                            }
                        }
                    }
                    b"enumeratedValueSet" | b"steppedValueSet" => {
                        finish_value_set(exp, in_sub, variable.take(), stepped.take())?;
                    }
                    b"subExperiment" => in_sub = false,
                    b"experiment" => {
                        let mut exp = current.take().expect("inside an experiment");
                        exp.constants = exp.variables.len();
                        // The variables only sub-experiments set, with every value they get.
                        for v in exp.sub_experiments.iter().flatten() {
                            let at = exp.variables[exp.constants..]
                                .iter()
                                .position(|x| x.name == v.name);
                            let known = exp.variables[..exp.constants]
                                .iter()
                                .any(|x| x.name == v.name);
                            match at {
                                Some(i) => {
                                    let into = &mut exp.variables[exp.constants + i].values;
                                    for value in &v.values {
                                        if !into.contains(value) {
                                            into.push(value.clone());
                                        }
                                    }
                                }
                                None if !known => exp.variables.push(v.clone()),
                                None => {}
                            }
                        }
                        out.push(exp);
                    }
                    _ => {}
                }
            }
            Event::Eof => break,
            _ => {}
        }
    }
    Ok(out)
}

/// Adds the value set just read (an enumerated or a stepped one) to the experiment, or to its
/// last sub-experiment when inside one.
fn finish_value_set(
    exp: &mut Experiment,
    in_sub: bool,
    variable: Option<Variable>,
    stepped: Option<(String, Decimal, Decimal, Decimal)>,
) -> Result<(), ExperimentError> {
    let v = match (variable, stepped) {
        (Some(v), _) => v,
        (None, Some((name, first, step, last))) => {
            stepped_values(&exp.name, name, first, step, last)?
        }
        (None, None) => return Ok(()),
    };
    match exp.sub_experiments.last_mut() {
        Some(sub) if in_sub => sub.push(v),
        _ => exp.variables.push(v),
    }
    Ok(())
}

/// Expands a stepped value set the way NetLogo 7.0.4's BehaviorSpace does (measured as a black
/// box, `tests::stepped_values_are_netlogos`): first, first + step, first + 2 step, ... in exact
/// decimal arithmetic on the numbers as the file writes them, while the value does not pass
/// `last` (exactly, so `0 0.1 0.3` ends with 0.3), each then rounded to the nearest double and
/// written as NetLogo prints it (`0.075`, `1.0E-7`). A model's global is set to that number, the
/// one the table shows. Adding doubles, or multiplying them, gives 0.07500000000000001 for the
/// fourth value of `0 0.025 1`, and drops the last value of `0 0.1 0.3`.
fn stepped_values(
    experiment: &str,
    name: String,
    first: Decimal,
    step: Decimal,
    last: Decimal,
) -> Result<Variable, ExperimentError> {
    let bad = |detail: String| ExperimentError::BadValue {
        experiment: experiment.to_owned(),
        detail,
    };
    let scale = first.exponent.min(step.exponent).min(last.exponent);
    let (Some(f), Some(s), Some(l)) = (first.at(scale), step.at(scale), last.at(scale)) else {
        return Err(bad(format!(
            "stepped values for {name} have too many digits"
        )));
    };
    if s == 0 || (l - f).signum() * s.signum() < 0 {
        return Err(bad(format!(
            "stepped values for {name} never reach {}",
            last.text()
        )));
    }
    let mut values = Vec::new();
    let mut v = f;
    while (s > 0 && v <= l) || (s < 0 && v >= l) {
        values.push(logos_engine_native::dump::number(
            Decimal::new(v, scale).to_f64(),
        ));
        v = v
            .checked_add(s)
            .ok_or_else(|| bad(format!("stepped values for {name} have too many digits")))?;
    }
    Ok(Variable { name, values })
}

/// A decimal number as written, exactly: `mantissa` times 10 to the `exponent`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct Decimal {
    mantissa: i128,
    exponent: i32,
}

impl Decimal {
    fn new(mantissa: i128, exponent: i32) -> Decimal {
        Decimal { mantissa, exponent }
    }

    /// A number as a file writes one: a sign, digits with a point anywhere, and an exponent
    /// (`-0.25`, `.5`, `1E-7`, `2.5e3`). None for anything else, or for more than 30 digits.
    fn parse(text: &str) -> Option<Decimal> {
        let t = text.trim();
        let (body, exp) = match t.find(['e', 'E']) {
            Some(at) => (&t[..at], t[at + 1..].parse::<i32>().ok()?),
            None => (t, 0),
        };
        let (negative, body) = match body.strip_prefix('-') {
            Some(rest) => (true, rest),
            None => (false, body.strip_prefix('+').unwrap_or(body)),
        };
        let (whole, fraction) = body.split_once('.').unwrap_or((body, ""));
        if whole.is_empty() && fraction.is_empty() {
            return None;
        }
        let digits = format!("{whole}{fraction}");
        if digits.len() > 30 || !digits.bytes().all(|b| b.is_ascii_digit()) {
            return None;
        }
        let mantissa: i128 = digits.parse().ok()?;
        let exponent = exp.checked_sub(i32::try_from(fraction.len()).ok()?)?;
        Some(Decimal::new(
            if negative { -mantissa } else { mantissa },
            exponent,
        ))
    }

    /// The mantissa at a smaller exponent, if it fits.
    fn at(self, exponent: i32) -> Option<i128> {
        let shift = u32::try_from(self.exponent.checked_sub(exponent)?).ok()?;
        self.mantissa.checked_mul(10i128.checked_pow(shift)?)
    }

    /// The nearest double (Rust reads a decimal string correctly rounded).
    fn to_f64(self) -> f64 {
        format!("{}e{}", self.mantissa, self.exponent)
            .parse()
            .expect("a decimal reads as a number")
    }

    fn text(self) -> String {
        logos_engine_native::dump::number(self.to_f64())
    }
}

fn attr(e: &BytesStart, name: &str) -> Result<Option<String>, ExperimentError> {
    for a in e.attributes() {
        let a = a.map_err(|e| ExperimentError::Xml(e.to_string()))?;
        if a.key.as_ref() == name.as_bytes() {
            let v = a
                .unescape_value()
                .map_err(|e| ExperimentError::Xml(e.to_string()))?;
            return Ok(Some(v.into_owned()));
        }
    }
    Ok(None)
}

/// Finds one experiment by name.
pub fn find_experiment(xml: &str, name: &str) -> Result<Experiment, ExperimentError> {
    // Another experiment in the file that uses something unsupported doesn't stop this one.
    parse(xml, true, Some(name))?
        .into_iter()
        .find(|e| e.name == name)
        .ok_or_else(|| ExperimentError::NotFound(name.to_owned()))
}

/// Finds one experiment by name, as [`parse_experiments_full`] reads it.
pub fn find_experiment_full(xml: &str, name: &str) -> Result<Experiment, ExperimentError> {
    parse(xml, false, Some(name))?
        .into_iter()
        .find(|e| e.name == name)
        .ok_or_else(|| ExperimentError::NotFound(name.to_owned()))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn self_closing_value_sets_are_read() {
        let xml = r#"<experiments>
  <experiment name="S" repetitions="1" timeLimit="1">
    <setup>setup</setup><go>go</go>
    <constants>
      <enumeratedValueSet variable="a"><value value="1"/></enumeratedValueSet>
      <steppedValueSet variable="seed" first="1" step="1" last="3"/>
    </constants>
  </experiment>
</experiments>"#;
        let e = find_experiment_full(xml, "S").unwrap();
        let names: Vec<&str> = e.variables.iter().map(|v| v.name.as_str()).collect();
        assert_eq!(names, ["a", "seed"]);
        assert_eq!(e.variables[1].values, ["1", "2", "3"]);
        assert_eq!(e.runs().len(), 3);
    }

    /// NetLogo 7.0.4's stepped values, from its tables (headless BehaviorSpace, a global set by
    /// each set; the model's global was the number the table shows in every run).
    #[test]
    fn stepped_values_are_netlogos() {
        let cases: &[(&str, &str, &str, &[&str])] = &[
            (
                "0",
                "0.1",
                "1",
                &[
                    "0", "0.1", "0.2", "0.3", "0.4", "0.5", "0.6", "0.7", "0.8", "0.9", "1",
                ],
            ),
            (
                "0",
                "0.025",
                "1",
                &[
                    "0", "0.025", "0.05", "0.075", "0.1", "0.125", "0.15", "0.175", "0.2", "0.225",
                    "0.25", "0.275", "0.3", "0.325", "0.35", "0.375", "0.4", "0.425", "0.45",
                    "0.475", "0.5", "0.525", "0.55", "0.575", "0.6", "0.625", "0.65", "0.675",
                    "0.7", "0.725", "0.75", "0.775", "0.8", "0.825", "0.85", "0.875", "0.9",
                    "0.925", "0.95", "0.975", "1",
                ],
            ),
            ("0.1", "0.2", "0.9", &["0.1", "0.3", "0.5", "0.7", "0.9"]),
            ("1", "-0.25", "0", &["1", "0.75", "0.5", "0.25", "0"]),
            ("0", "0.1", "0.3", &["0", "0.1", "0.2", "0.3"]),
            (
                "0",
                "0.0000001",
                "0.0000005",
                &["0", "1.0E-7", "2.0E-7", "3.0E-7", "4.0E-7", "5.0E-7"],
            ),
            ("0.5", "0.5", "3", &["0.5", "1", "1.5", "2", "2.5", "3"]),
            (
                "100",
                "0.3",
                "101.5",
                &["100", "100.3", "100.6", "100.9", "101.2", "101.5"],
            ),
            (
                "0",
                "0.07",
                "0.7",
                &[
                    "0", "0.07", "0.14", "0.21", "0.28", "0.35", "0.42", "0.49", "0.56", "0.63",
                    "0.7",
                ],
            ),
            (
                "-1",
                "0.1",
                "-0.5",
                &["-1", "-0.9", "-0.8", "-0.7", "-0.6", "-0.5"],
            ),
            ("0", "3", "10", &["0", "3", "6", "9"]),
            ("0.3", "0.1", "0.6", &["0.3", "0.4", "0.5", "0.6"]),
            (
                "0",
                "0.1",
                "0.95",
                &[
                    "0", "0.1", "0.2", "0.3", "0.4", "0.5", "0.6", "0.7", "0.8", "0.9",
                ],
            ),
            (
                "1E-7",
                "1E-7",
                "5E-7",
                &["1.0E-7", "2.0E-7", "3.0E-7", "4.0E-7", "5.0E-7"],
            ),
            (
                "0.1",
                "0.1",
                "1.2",
                &[
                    "0.1", "0.2", "0.3", "0.4", "0.5", "0.6", "0.7", "0.8", "0.9", "1", "1.1",
                    "1.2",
                ],
            ),
            (
                "2",
                "0.0001",
                "2.0012",
                &[
                    "2", "2.0001", "2.0002", "2.0003", "2.0004", "2.0005", "2.0006", "2.0007",
                    "2.0008", "2.0009", "2.001", "2.0011", "2.0012",
                ],
            ),
            (
                "10",
                "-0.7",
                "5",
                &["10", "9.3", "8.6", "7.9", "7.2", "6.5", "5.8", "5.1"],
            ),
        ];
        for (first, step, last, want) in cases {
            let d = |t: &str| Decimal::parse(t).unwrap();
            let got = stepped_values("e", "x".into(), d(first), d(step), d(last)).unwrap();
            assert_eq!(got.values, *want, "{first} {step} {last}");
        }
        assert!(Decimal::parse("1.2.3").is_none());
        assert!(Decimal::parse("").is_none());
        assert_eq!(Decimal::parse(".5"), Some(Decimal::new(5, -1)));
        assert_eq!(Decimal::parse("-2.5e3"), Some(Decimal::new(-25, 2)));
    }

    const XML: &str = r#"<?xml version="1.0" encoding="utf-8"?>
<model version="NetLogo 7.0.4">
  <code><![CDATA[to setup end to go end]]></code>
  <experiments>
    <experiment name="E1" repetitions="2" sequentialRunOrder="true" runMetricsEveryStep="false">
      <setup>setup</setup>
      <go>go</go>
      <timeLimit steps="100"></timeLimit>
      <metrics>
        <metric>count turtles</metric>
        <metric>mean [x] of patches with [ x &lt; 3 ]</metric>
      </metrics>
      <constants>
        <enumeratedValueSet variable="a">
          <value value="1"></value>
          <value value="2"></value>
        </enumeratedValueSet>
        <enumeratedValueSet variable="mode">
          <value value="&quot;zones&quot;"></value>
        </enumeratedValueSet>
        <steppedValueSet variable="s" first="0" step="0.1" last="0.3"></steppedValueSet>
      </constants>
    </experiment>
    <experiment name="E2" repetitions="1" sequentialRunOrder="false" runMetricsEveryStep="false">
      <setup><![CDATA[setup
set x 1]]></setup>
      <go>go</go>
    </experiment>
  </experiments>
</model>"#;

    #[test]
    fn parses_experiments() {
        let all = parse_experiments(XML).unwrap();
        assert_eq!(all.len(), 2);
        let e = &all[0];
        assert_eq!(e.name, "E1");
        assert_eq!(e.repetitions, 2);
        assert_eq!(e.time_limit, 100);
        assert_eq!(e.metrics[1], "mean [x] of patches with [ x < 3 ]");
        assert_eq!(e.variables[1].values, vec!["\"zones\""]);
        assert_eq!(e.variables[2].values, vec!["0", "0.1", "0.2", "0.3"]);
        assert_eq!(all[1].setup, "setup\nset x 1");
        assert!(!all[1].sequential_run_order);
    }

    #[test]
    fn runs_follow_behaviorspace_order() {
        let e = find_experiment(XML, "E1").unwrap();
        let runs = e.runs();
        // 2 values of a x 1 of mode x 4 of s x 2 repetitions.
        assert_eq!(runs.len(), 16);
        assert_eq!(runs[0].run_number, 1);
        // Sequential order: each combination twice in a row, last variable fastest.
        assert_eq!(runs[0].values, runs[1].values);
        assert_eq!(runs[2].values[2], ("s".to_owned(), "0.1".to_owned()));
        assert_eq!(runs[8].values[0], ("a".to_owned(), "2".to_owned()));
        assert_eq!(
            runs[0].set_commands(),
            "set a 1\nset mode \"zones\"\nset s 0"
        );
    }

    #[test]
    fn interleaved_runs_change_the_first_variable_fastest() {
        let mut e = find_experiment(XML, "E1").unwrap();
        e.sequential_run_order = false;
        let runs = e.runs();
        assert_eq!(runs.len(), 16);
        let a_s = |r: &RunSettings| (r.values[0].1.clone(), r.values[2].1.clone());
        assert_eq!(a_s(&runs[0]), ("1".into(), "0".into()));
        assert_eq!(a_s(&runs[1]), ("2".into(), "0".into()));
        assert_eq!(a_s(&runs[2]), ("1".into(), "0.1".into()));
        // The second repetition starts over.
        assert_eq!(runs[8].values, runs[0].values);
    }

    #[test]
    fn the_full_reader_reads_commands_and_a_condition_and_skips_what_it_isnt_asked_for() {
        let xml = XML.replace(
            "<go>go</go>\n      <timeLimit",
            "<preExperiment>set a 1</preExperiment>\n      <go>go</go>\n      \
             <postRun>stop</postRun>\n      \
             <runMetricsCondition>ticks mod 2 = 0</runMetricsCondition>\n      <timeLimit",
        );
        let e = find_experiment_full(&xml, "E1").unwrap();
        assert_eq!(e.pre_experiment, "set a 1");
        assert_eq!(e.post_run, "stop");
        assert_eq!(e.run_metrics_condition, "ticks mod 2 = 0");
        // The listing reader still refuses them.
        assert!(parse_experiments(&xml).is_err());
    }

    /// Sub-experiments run in turn, each with the constants it doesn't set (a design's rows,
    /// crossed with the experiment's other swept values), as `LabProtocol.refElements` does.
    #[test]
    fn sub_experiments_run_in_turn_with_the_constants_they_dont_set() {
        let xml = r#"<experiments>
    <experiment name="D" repetitions="2" sequentialRunOrder="true" runMetricsEveryStep="false">
      <setup>setup</setup><go>go</go>
      <constants>
        <enumeratedValueSet variable="kind"><value value="&quot;x&quot;"></value><value value="&quot;y&quot;"></value></enumeratedValueSet>
        <enumeratedValueSet variable="b"><value value="0.5"></value></enumeratedValueSet>
      </constants>
      <subExperiment>
        <enumeratedValueSet variable="a"><value value="1"></value></enumeratedValueSet>
      </subExperiment>
      <subExperiment>
        <enumeratedValueSet variable="a"><value value="2"></value></enumeratedValueSet>
        <steppedValueSet variable="b" first="0" step="1" last="1"></steppedValueSet>
      </subExperiment>
      <subExperiment/>
    </experiment>
  </experiments>"#;
        let e = find_experiment_full(xml, "D").unwrap();
        assert_eq!(e.constants, 2);
        let names: Vec<&str> = e.variables.iter().map(|v| v.name.as_str()).collect();
        assert_eq!(names, ["kind", "b", "a"]);
        assert_eq!(e.variables[2].values, ["1", "2"]);
        assert_eq!(e.sub_experiments.len(), 3);
        let runs: Vec<String> = e
            .runs()
            .iter()
            .map(|r| {
                r.values
                    .iter()
                    .map(|(n, v)| format!("{n}={v}"))
                    .collect::<Vec<_>>()
                    .join(" ")
            })
            .collect();
        let expected = [
            // The first sub-experiment: kind × b (constant) × a = 1.
            "kind=\"x\" b=0.5 a=1",
            "kind=\"y\" b=0.5 a=1",
            // The second sets b itself, which keeps the constant's place.
            "kind=\"x\" b=0 a=2",
            "kind=\"x\" b=1 a=2",
            "kind=\"y\" b=0 a=2",
            "kind=\"y\" b=1 a=2",
            // An empty one runs the constants.
            "kind=\"x\" b=0.5",
            "kind=\"y\" b=0.5",
        ];
        let twice: Vec<String> = expected
            .iter()
            .flat_map(|r| [r.to_string(), r.to_string()])
            .collect();
        assert_eq!(runs, twice);
        assert!(parse_experiments(xml).is_ok());
    }

    /// The expected runs are NetLogo 7.0.4's table for the same sub-experiments: a value set
    /// for a constant takes its place, names match by case, and the first of two sets for one
    /// variable counts.
    #[test]
    fn a_sub_experiments_values_take_the_constants_places() {
        let set = |name: &str, values: &[&str]| {
            let values: String = values
                .iter()
                .map(|v| format!("<value value=\"{v}\"/>"))
                .collect();
            format!("<enumeratedValueSet variable=\"{name}\">{values}</enumeratedValueSet>")
        };
        let xml = format!(
            "<experiments><experiment name=\"D\" repetitions=\"1\"><setup/><go/>\
             <constants>{}{}{}</constants><subExperiments>\
             <subExperiment>{}{}</subExperiment>\
             <subExperiment>{}{}{}</subExperiment>\
             </subExperiments></experiment></experiments>",
            set("a", &["1"]),
            set("b", &["2", "4"]),
            set("c", &["3"]),
            set("c", &["30", "31"]),
            set("a", &["12"]),
            set("A", &["7"]),
            set("b", &["8"]),
            set("b", &["9", "10"]),
        );
        let e = find_experiment_full(&xml, "D").unwrap();
        let names: Vec<&str> = e.variables.iter().map(|v| v.name.as_str()).collect();
        assert_eq!(names, ["a", "b", "c", "A"]);
        let runs: Vec<String> = e.runs().iter().map(|r| r.set_commands()).collect();
        let expected = [
            "set a 12\nset b 2\nset c 30",
            "set a 12\nset b 2\nset c 31",
            "set a 12\nset b 4\nset c 30",
            "set a 12\nset b 4\nset c 31",
            "set a 1\nset b 8\nset c 3\nset A 7",
        ];
        assert_eq!(runs, expected);
    }

    #[test]
    fn rejects_unsupported_features() {
        let xml = XML.replace(
            "<go>go</go>\n      <timeLimit",
            "<go>go</go>\n      <runMetricsCondition>true</runMetricsCondition>\n      <timeLimit",
        );
        assert!(matches!(
            parse_experiments(&xml),
            Err(ExperimentError::Unsupported { .. })
        ));
        assert_eq!(
            find_experiment(XML, "nope"),
            Err(ExperimentError::NotFound("nope".into()))
        );
    }
}

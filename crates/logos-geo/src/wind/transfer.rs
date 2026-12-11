//! Using one place's wind at another.
//!
//! A wind record from somewhere else is not a record of this place. Three ways of carrying its
//! speeds across, from least to most processing, and a choice about its directions:
//!
//! - **Raw copy** ([`Speed::Raw`]): the record as it is.
//! - **Rescaled** ([`Speed::Rescale`]): each month's speeds multiplied so that their mean is the
//!   mean of a record near the target (the *reference*). The source's calms and storms stay, only
//!   weaker or stronger.
//! - **Quantile mapped** ([`Speed::QuantileMap`], the default): within each calendar month, each
//!   speed is replaced by the reference's speed of the same rank. The result has the reference's
//!   distribution (its mean, spread and tail) and the source's timing (the storm on the same
//!   day). A speed is never mapped past the reference's strongest or weakest: the tail is flat
//!   there, not extrapolated.
//! - **Directions** are kept ([`Direction::Kept`]), turned by an angle ([`Direction::Rotated`]),
//!   or mapped onto the reference's directions by rank ([`Direction::RoseMapped`]). The last two
//!   are what-ifs, not records, and say so.
//!
//! Every transfer carries its recipe ([`Table`], written into the series file's
//! `dictionary.toml` as its `[transfer]` table) and its warnings in plain words ([`notices`]).
//!
//! **Ranks.** The rank of a value among `n` values is the share of them below it plus half the
//! share equal to it, so the `i`-th of `n` distinct values (from 0) has rank `(i + 0.5) / n`.
//! The value of rank `p` among `m` sorted values runs in straight lines between the values at
//! their own ranks `(j + 0.5) / m`, and is the least or the greatest value outside them.

use crate::wind::series::{Place, Record, Series};
use crate::{Error, Result};

/// The fewest reference values a calendar month needs for a transfer month by month.
pub const MIN_REFERENCE: usize = 30;

/// The distance beyond which a transfer gets the stronger warning, km.
pub const FAR_KM: f64 = 300.0;

/// The height of ground between the two places, above the higher of them, beyond which a
/// transfer gets the stronger warning, m.
pub const RIDGE_M: f64 = 500.0;

/// How the speeds are carried across.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Speed {
    Raw,
    /// Multiplied to the reference's mean: month by month, or by one factor for the whole
    /// record.
    Rescale {
        by_month: bool,
    },
    /// Mapped onto the reference's distribution by rank, month by month.
    QuantileMap,
}

/// How the directions are carried across.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Direction {
    Kept,
    /// Every direction turned clockwise by this many degrees.
    Rotated {
        degrees: f64,
    },
    /// Mapped onto the reference's directions by rank, month by month, counting from north
    /// clockwise. Where north falls in the count is arbitrary; this is the roughest what-if.
    RoseMapped,
}

/// What to do.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Recipe {
    pub speed: Speed,
    pub direction: Direction,
    /// [`MIN_REFERENCE`] unless told.
    pub min_reference: usize,
    /// [`FAR_KM`] unless told.
    pub far_km: f64,
}

impl Default for Recipe {
    /// Quantile mapping month by month with the directions kept.
    fn default() -> Self {
        Recipe {
            speed: Speed::QuantileMap,
            direction: Direction::Kept,
            min_reference: MIN_REFERENCE,
            far_km: FAR_KM,
        }
    }
}

/// What was done, for the series file's dictionary.
#[derive(Clone, Debug, PartialEq)]
pub struct Table {
    /// `"raw"`, `"rescale"` or `"quantile-map"`.
    pub method: &'static str,
    /// Whether the speeds were treated month by month.
    pub by_month: bool,
    /// `"kept"`, `"rotated"` or `"rose-mapped"`.
    pub direction: &'static str,
    pub rotated_degrees: f64,
    pub source: Place,
    pub target: Place,
    pub distance_km: f64,
    /// The first and last year of the source record.
    pub source_years: Option<(i32, i32)>,
    /// The reference record's place and years, where one was used.
    pub reference: Option<Place>,
    pub reference_years: Option<(i32, i32)>,
    /// The factor each month's speeds were multiplied by (rescaling), January first; 1 for a
    /// month with no speeds.
    pub factors: Option<[f64; 12]>,
    /// Speeds given a new value.
    pub mapped: usize,
    /// Of those, how many lay beyond the reference's strongest and were held at it.
    pub held_at_top: usize,
    /// The highest ground between the places above the higher of the two, m, where the
    /// caller gave the ground between them.
    pub ridge_m: Option<f64>,
}

/// A transferred series with its recipe and warnings.
#[derive(Clone, Debug, PartialEq)]
pub struct Transferred {
    pub series: Series,
    pub table: Table,
    /// The warnings, in plain words, in the order to show them.
    pub notices: Vec<String>,
}

/// The rank of `value` among `sorted` (rising): the share below it plus half the share equal
/// to it.
pub fn rank(sorted: &[f64], value: f64) -> f64 {
    let below = sorted.partition_point(|&v| v < value);
    let through = sorted.partition_point(|&v| v <= value);
    (below as f64 + 0.5 * (through - below) as f64) / sorted.len() as f64
}

/// The value of rank `p` among `sorted` (rising, not empty): in straight lines between the
/// values at their own ranks `(j + 0.5) / m`, and the least or greatest value outside them.
pub fn quantile(sorted: &[f64], p: f64) -> f64 {
    let m = sorted.len();
    let at = p * m as f64 - 0.5;
    if at <= 0.0 {
        return sorted[0];
    }
    if at >= (m - 1) as f64 {
        return sorted[m - 1];
    }
    let below = at.floor() as usize;
    let part = at - below as f64;
    sorted[below] + part * (sorted[below + 1] - sorted[below])
}

fn sorted(mut values: Vec<f64>) -> Vec<f64> {
    values.sort_by(|a, b| a.total_cmp(b));
    values
}

fn mean(values: &[f64]) -> f64 {
    values.iter().sum::<f64>() / values.len() as f64
}

/// The recorded directions of one calendar month.
fn directions_in(series: &Series, month: u32) -> Vec<f64> {
    series
        .records
        .iter()
        .filter(|r| r.month == month)
        .filter_map(|r| r.direction)
        .collect()
}

fn month_name(month: u32) -> &'static str {
    [
        "January",
        "February",
        "March",
        "April",
        "May",
        "June",
        "July",
        "August",
        "September",
        "October",
        "November",
        "December",
    ][(month - 1) as usize]
}

/// The reference a recipe needs, or the message that it has none.
fn needed<'a>(reference: Option<&'a Series>, what: &str) -> Result<&'a Series> {
    reference.ok_or_else(|| {
        Error::Invalid(format!(
            "{what} needs a wind record near the target to take its distribution from"
        ))
    })
}

/// Refuses a reference month with too few values to stand for a distribution.
fn enough(values: &[f64], month: u32, least: usize, what: &str) -> Result<()> {
    // (At least one: an empty month can't be a distribution, whatever the recipe says.)
    let least = least.max(1);
    if values.len() < least {
        return Err(Error::Invalid(format!(
            "the reference record has {} {what} for {}, and the transfer needs at least {least}",
            values.len(),
            month_name(month)
        )));
    }
    Ok(())
}

/// Carries `source` to `target` by `recipe`. `reference` is a wind record near the target
/// (its own place and years are recorded), which every method but a raw copy with kept
/// directions needs. `between` is the elevation of the ground along the straight line from
/// the source to the target, ends included, where the caller has it: a ridge on the way
/// brings the stronger warning.
///
/// The source's own distribution is taken from the source record itself, so the record
/// should be the period it is used for; a reference from another period than the source's is
/// the usual case (a modern record for a 1930s wind) and is stated in the notices.
pub fn transfer(
    source: &Series,
    target: &Place,
    reference: Option<&Series>,
    recipe: &Recipe,
    between: Option<&[f64]>,
) -> Result<Transferred> {
    if source.records.is_empty() {
        return Err(Error::Invalid("the source wind record is empty".into()));
    }
    let mut series = Series {
        place: target.clone(),
        height: source.height,
        records: source.records.clone(),
    };
    let mut factors = None;
    let (mut mapped, mut held_at_top) = (0, 0);

    // The speeds.
    match recipe.speed {
        Speed::Raw => {}
        Speed::Rescale { by_month } => {
            let reference = needed(reference, "rescaling")?;
            let mut by = [1.0; 12];
            if by_month {
                for month in 1..=12u32 {
                    let from = source.speeds_in(month);
                    if from.is_empty() {
                        continue;
                    }
                    let to = reference.speeds_in(month);
                    enough(&to, month, recipe.min_reference, "speeds")?;
                    let from_mean = mean(&from);
                    if from_mean > 0.0 {
                        by[(month - 1) as usize] = mean(&to) / from_mean;
                    }
                }
            } else {
                let from: Vec<f64> = source.records.iter().filter_map(|r| r.speed).collect();
                let to: Vec<f64> = reference.records.iter().filter_map(|r| r.speed).collect();
                if to.len() < recipe.min_reference {
                    return Err(Error::Invalid(format!(
                        "the reference record has {} speeds, and the transfer needs at least {}",
                        to.len(),
                        recipe.min_reference
                    )));
                }
                if !from.is_empty() && mean(&from) > 0.0 {
                    by = [mean(&to) / mean(&from); 12];
                }
            }
            for record in &mut series.records {
                if let Some(speed) = record.speed {
                    record.speed = Some(speed * by[(record.month - 1) as usize]);
                    mapped += 1;
                }
            }
            factors = Some(by);
        }
        Speed::QuantileMap => {
            let reference = needed(reference, "quantile mapping")?;
            for month in 1..=12u32 {
                let from = sorted(source.speeds_in(month));
                if from.is_empty() {
                    continue;
                }
                let to = sorted(reference.speeds_in(month));
                enough(&to, month, recipe.min_reference, "speeds")?;
                let top = (to.len() as f64 - 0.5) / to.len() as f64;
                for record in series.records.iter_mut().filter(|r| r.month == month) {
                    if let Some(speed) = record.speed {
                        let p = rank(&from, speed);
                        record.speed = Some(quantile(&to, p));
                        mapped += 1;
                        if p > top {
                            held_at_top += 1;
                        }
                    }
                }
            }
        }
    }

    // The directions.
    let mut rotated_degrees = 0.0;
    match recipe.direction {
        Direction::Kept => {}
        Direction::Rotated { degrees } => {
            if !degrees.is_finite() {
                return Err(Error::Invalid(format!(
                    "the turn of the directions must be a number of degrees, not {degrees}"
                )));
            }
            rotated_degrees = degrees;
            for record in &mut series.records {
                if let Some(direction) = record.direction {
                    record.direction = Some((direction + degrees).rem_euclid(360.0));
                }
            }
        }
        Direction::RoseMapped => {
            let reference = needed(reference, "mapping the directions")?;
            for month in 1..=12u32 {
                let from = sorted(directions_in(source, month));
                if from.is_empty() {
                    continue;
                }
                let to = sorted(directions_in(reference, month));
                enough(&to, month, recipe.min_reference, "directions")?;
                for record in series.records.iter_mut().filter(|r| r.month == month) {
                    if let Some(direction) = record.direction {
                        record.direction = Some(quantile(&to, rank(&from, direction)));
                    }
                }
            }
        }
    }

    let used_reference = match (recipe.speed, recipe.direction) {
        (Speed::Raw, Direction::Kept | Direction::Rotated { .. }) => None,
        _ => reference,
    };
    let ridge_m = between.and_then(|ground| {
        let (first, last) = (*ground.first()?, *ground.last()?);
        let top = ground.iter().copied().fold(f64::NEG_INFINITY, f64::max);
        let ends = first.max(last);
        (top.is_finite() && ends.is_finite()).then_some(top - ends)
    });
    let table = Table {
        method: match recipe.speed {
            Speed::Raw => "raw",
            Speed::Rescale { .. } => "rescale",
            Speed::QuantileMap => "quantile-map",
        },
        by_month: !matches!(
            recipe.speed,
            Speed::Raw | Speed::Rescale { by_month: false }
        ),
        direction: match recipe.direction {
            Direction::Kept => "kept",
            Direction::Rotated { .. } => "rotated",
            Direction::RoseMapped => "rose-mapped",
        },
        rotated_degrees,
        source: source.place.clone(),
        target: target.clone(),
        distance_km: source.place.distance_km(target),
        source_years: source.years(),
        reference: used_reference.map(|r| r.place.clone()),
        reference_years: used_reference.and_then(Series::years),
        factors,
        mapped,
        held_at_top,
        ridge_m,
    };
    let notices = notices(&table, recipe.far_km);
    Ok(Transferred {
        series,
        table,
        notices,
    })
}

/// `1930 to 1939`, or `1935`.
fn years_text(years: (i32, i32)) -> String {
    if years.0 == years.1 {
        years.0.to_string()
    } else {
        format!("{} to {}", years.0, years.1)
    }
}

/// `about 190 km (120 miles)`, rounded to two figures.
fn distance_text(km: f64) -> String {
    let round = |value: f64| {
        if value < 10.0 {
            value.round()
        } else {
            let scale = 10f64.powf(value.log10().floor() - 1.0);
            (value / scale).round() * scale
        }
    };
    format!("about {} km ({} miles)", round(km), round(km / 1.609_344))
}

/// A transfer's warnings in plain words: what was done to the speeds, what was done to the
/// directions, the distance and periods, and the stronger warning for a transfer over more
/// than `far_km` or across high ground. The same sentences go on the data card and into the
/// export's attribution.
pub fn notices(table: &Table, far_km: f64) -> Vec<String> {
    let source = &table.source.name;
    let target = &table.target.name;
    let distance = distance_text(table.distance_km);
    let mut notices = Vec::new();
    notices.push(match table.method {
        "raw" => format!(
            "This wind was recorded at {source}, {distance} from {target}. It shows what the \
             wind did there, not what it did here."
        ),
        "rescale" => format!(
            "{source}'s winds, made as strong on average as the wind record at {target}. The \
             storms come on the same days as at {source}."
        ),
        _ => format!(
            "{source}'s winds, reshaped to match the wind record at {target}: the same ranking \
             of days, with {target}'s usual strength and gusts. Very strong days beyond \
             {target}'s record are not extrapolated."
        ),
    });
    if table.held_at_top > 0 {
        notices.push(format!(
            "{} of the {} winds were stronger than any in the record they were matched to, and \
             were held at its strongest.",
            table.held_at_top, table.mapped
        ));
    }
    match table.direction {
        "rotated" => notices.push(format!(
            "Wind directions turned by {} degrees. This is a what-if, not a record.",
            table.rotated_degrees
        )),
        "rose-mapped" => notices.push(format!(
            "Wind directions reshaped to match {target}'s. This is a what-if, not a record."
        )),
        _ => {}
    }
    let mut line = format!("Not a record of this place: {source} is {distance} from {target}");
    if let Some(years) = table.source_years {
        line.push_str(&format!("; its winds are those of {}", years_text(years)));
    }
    if let (Some(place), Some(years)) = (&table.reference, table.reference_years) {
        line.push_str(&format!(
            ", matched to the record of {} at {}",
            years_text(years),
            place.name
        ));
    }
    line.push('.');
    notices.push(line);
    if table.distance_km > far_km {
        notices.push(format!(
            "The two places are more than {far_km} km apart. Over such a distance the weather \
             itself differs: a storm at one is often not a storm at the other."
        ));
    }
    if let Some(ridge) = table.ridge_m.filter(|&ridge| ridge > RIDGE_M) {
        notices.push(format!(
            "Ground {} m higher than both places lies between them. Mountains turn and block \
             the wind, so the two places' winds may have little to do with each other.",
            ridge.round()
        ));
    }
    notices
}

/// A string as TOML writes it.
pub(crate) fn toml_string(text: &str) -> String {
    let mut out = String::from('"');
    for c in text.chars() {
        match c {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            '\n' => out.push_str("\\n"),
            '\t' => out.push_str("\\t"),
            c if (c as u32) < 0x20 || c as u32 == 0x7f => {
                out.push_str(&format!("\\u{:04X}", c as u32));
            }
            c => out.push(c),
        }
    }
    out.push('"');
    out
}

/// A number as TOML writes a float.
pub(crate) fn toml_float(value: f64) -> String {
    let text = format!("{value}");
    if text.contains(['.', 'e', 'E']) || !value.is_finite() {
        text
    } else {
        format!("{text}.0")
    }
}

impl Table {
    /// The `[transfer]` table of the series file's `dictionary.toml`: what was done, so that a
    /// run can be reproduced and a reader can see it.
    pub fn to_toml(&self) -> String {
        let mut text = String::from("[transfer]\n");
        let mut line = |key: &str, value: String| text.push_str(&format!("{key} = {value}\n"));
        line("method", toml_string(self.method));
        line("by_month", self.by_month.to_string());
        line("direction", toml_string(self.direction));
        if self.direction == "rotated" {
            line("rotated_degrees", toml_float(self.rotated_degrees));
        }
        line("source", toml_string(&self.source.name));
        line("source_latitude", toml_float(self.source.latitude));
        line("source_longitude", toml_float(self.source.longitude));
        if let Some((first, last)) = self.source_years {
            line("source_years", format!("[{first}, {last}]"));
        }
        line("target", toml_string(&self.target.name));
        line("target_latitude", toml_float(self.target.latitude));
        line("target_longitude", toml_float(self.target.longitude));
        line(
            "distance_km",
            toml_float((self.distance_km * 10.0).round() / 10.0),
        );
        if let Some(reference) = &self.reference {
            line("reference", toml_string(&reference.name));
            line("reference_latitude", toml_float(reference.latitude));
            line("reference_longitude", toml_float(reference.longitude));
        }
        if let Some((first, last)) = self.reference_years {
            line("reference_years", format!("[{first}, {last}]"));
        }
        if let Some(factors) = &self.factors {
            let list: Vec<String> = factors.iter().map(|f| toml_float(*f)).collect();
            line("factors", format!("[{}]", list.join(", ")));
        }
        line("mapped", self.mapped.to_string());
        line("held_at_top", self.held_at_top.to_string());
        if let Some(ridge) = self.ridge_m {
            line("ridge_m", toml_float(ridge));
        }
        line("not_a_record_of_this_place", "true".to_string());
        text
    }
}

/// A record with the same time and marks and another speed: for callers building a series.
pub fn with_speed(record: &Record, speed: f64) -> Record {
    Record {
        speed: Some(speed),
        ..record.clone()
    }
}

#[cfg(test)]
mod tests;

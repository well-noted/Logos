//! Derived data (docs/derived-data.md): a table file's rows grouped by period and by columns,
//! with the sum, mean, minimum, maximum, count or period total of other columns. The result is
//! small enough for a NetLogo model to read at setup in place of the source.

use std::collections::{BTreeMap, HashMap};

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

use crate::{ErrorKind, Kind, Limits, ReadError};

/// What rows are grouped by in time.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "lowercase")]
pub enum Period {
    /// One group for the whole file (or one per combination of the `by` columns).
    #[default]
    All,
    Year,
    Month,
}

impl Period {
    pub fn as_str(self) -> &'static str {
        match self {
            Period::All => "all",
            Period::Year => "year",
            Period::Month => "month",
        }
    }

    pub fn parse(s: &str) -> Option<Period> {
        Some(match s {
            "all" => Period::All,
            "year" => Period::Year,
            "month" => Period::Month,
            _ => return None,
        })
    }
}

/// What a derived column takes of the values recorded in a group.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "lowercase")]
pub enum Stat {
    Sum,
    Mean,
    Min,
    Max,
    Count,
    /// The sum scaled to the whole period: sum times the days in the month or year, divided by
    /// the values recorded. For daily data with missing days.
    Total,
}

impl Stat {
    pub fn as_str(self) -> &'static str {
        match self {
            Stat::Sum => "sum",
            Stat::Mean => "mean",
            Stat::Min => "min",
            Stat::Max => "max",
            Stat::Count => "count",
            Stat::Total => "total",
        }
    }

    pub fn parse(s: &str) -> Option<Stat> {
        Some(match s {
            "sum" => Stat::Sum,
            "mean" => Stat::Mean,
            "min" => Stat::Min,
            "max" => Stat::Max,
            "count" => Stat::Count,
            "total" => Stat::Total,
            _ => return None,
        })
    }
}

/// One column of the derived table.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields, rename_all = "snake_case")]
pub struct Measure {
    /// The column's name in the derived file.
    pub name: String,
    /// The source column.
    pub of: String,
    pub stat: Stat,
    /// The value is left empty when the group has fewer recorded values than this.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub min_count: Option<u32>,
}

/// How to derive a table from a source.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields, rename_all = "snake_case")]
pub struct Spec {
    /// The column of dates, `YYYY-MM-DD` (anything after the day is ignored). Needed for a
    /// period other than `all`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub date: Option<String>,
    #[serde(default)]
    pub period: Period,
    /// Columns rows are also grouped by.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub by: Vec<String>,
    pub columns: Vec<Measure>,
}

impl Spec {
    /// What is wrong with the spec on its own, before any file is read.
    pub fn problem(&self) -> Option<String> {
        if self.columns.is_empty() {
            return Some("a recipe needs at least one column".into());
        }
        if self.period != Period::All && self.date.is_none() {
            return Some(format!(
                "period \"{}\" needs a date column (date = \"...\")",
                self.period.as_str()
            ));
        }
        let mut names: Vec<&str> = match self.period {
            Period::All => vec![],
            Period::Year => vec!["year"],
            Period::Month => vec!["year", "month"],
        };
        names.extend(self.by.iter().map(String::as_str));
        for m in &self.columns {
            if m.name.trim().is_empty() {
                return Some("a column needs a name".into());
            }
            if m.stat == Stat::Total && self.period == Period::All {
                return Some(format!(
                    "column {}: a total is scaled to the period, so it needs period \"month\" or \"year\"",
                    m.name
                ));
            }
            if names.contains(&m.name.as_str()) {
                return Some(format!("two columns are named {}", m.name));
            }
            names.push(&m.name);
        }
        None
    }

    /// The recipe in words: "by month and STATION_ID, PRCP = total of PRCP_MM (empty under 25
    /// values)".
    pub fn describe(&self) -> String {
        let mut by: Vec<&str> = Vec::new();
        if self.period != Period::All {
            by.push(self.period.as_str());
        }
        by.extend(self.by.iter().map(String::as_str));
        let cols: Vec<String> = self.columns.iter().map(Measure::describe).collect();
        if by.is_empty() {
            cols.join("; ")
        } else {
            format!("by {}, {}", and_list(&by), cols.join("; "))
        }
    }
}

impl Measure {
    /// "PRCP = total of PRCP_MM (empty under 25 values)".
    pub fn describe(&self) -> String {
        let mut s = format!("{} = {} of {}", self.name, self.stat.as_str(), self.of);
        if let Some(n) = self.min_count {
            s.push_str(&format!(" (empty under {n} values)"));
        }
        s
    }
}

fn and_list(xs: &[&str]) -> String {
    match xs {
        [] => String::new(),
        [a] => (*a).to_owned(),
        [init @ .., last] => format!("{} and {last}", init.join(", ")),
    }
}

/// A derived table.
#[derive(Debug, Clone, PartialEq)]
pub struct Derived {
    pub columns: Vec<String>,
    /// Each row's fields, `None` where empty.
    pub rows: Vec<Vec<Option<Field>>>,
    /// Rows read from the source.
    pub source_rows: usize,
    /// Rows left out because their date didn't parse.
    pub skipped_rows: usize,
    /// Fields of measured columns that weren't empty and weren't numbers.
    pub not_numbers: usize,
}

/// A field of a derived table.
#[derive(Debug, Clone, PartialEq)]
pub enum Field {
    Number(f64),
    Text(String),
}

impl Derived {
    /// The table as CSV: a quoted header, numbers in the shortest form that reads back as the
    /// same double, text quoted, empty fields empty.
    pub fn to_csv(&self) -> String {
        let mut out = String::new();
        let header: Vec<String> = self.columns.iter().map(|c| quote(c)).collect();
        out.push_str(&header.join(","));
        out.push('\n');
        for r in &self.rows {
            let fields: Vec<String> = r
                .iter()
                .map(|f| match f {
                    None => String::new(),
                    Some(Field::Number(x)) => number_text(*x),
                    Some(Field::Text(t)) => quote(t),
                })
                .collect();
            out.push_str(&fields.join(","));
            out.push('\n');
        }
        out
    }
}

fn quote(s: &str) -> String {
    format!("\"{}\"", s.replace('"', "\"\""))
}

/// The shortest decimal that reads back as `x` (Rust's `Display` for `f64`, which never uses
/// an exponent), without a minus sign on zero.
pub fn number_text(x: f64) -> String {
    if x == 0.0 { "0".into() } else { format!("{x}") }
}

/// Year and month (1 to 12) of a date written `YYYY-MM-DD` or `YYYY-MM`.
pub fn year_month(s: &str) -> Option<(i64, u32)> {
    let s = s.trim();
    let mut parts = s.splitn(3, '-');
    let y = parts.next()?;
    let m = parts.next()?;
    if y.len() < 4 || !y.bytes().all(|b| b.is_ascii_digit()) {
        return None;
    }
    let m = m
        .get(..2)
        .filter(|m| m.bytes().all(|b| b.is_ascii_digit()))?;
    let month: u32 = m.parse().ok()?;
    ((1..=12).contains(&month)).then_some((y.parse().ok()?, month))
}

fn leap(y: i64) -> bool {
    y % 4 == 0 && (y % 100 != 0 || y % 400 == 0)
}

/// Days in a month (1 to 12) of a year, or in the year for month 0.
pub fn days_in(year: i64, month: u32) -> u32 {
    match month {
        0 => {
            if leap(year) {
                366
            } else {
                365
            }
        }
        2 if leap(year) => 29,
        2 => 28,
        4 | 6 | 9 | 11 => 30,
        _ => 31,
    }
}

#[derive(Debug, Clone, Copy)]
struct Acc {
    sum: f64,
    count: u32,
    min: f64,
    max: f64,
}

impl Default for Acc {
    fn default() -> Acc {
        Acc {
            sum: 0.0,
            count: 0,
            min: f64::INFINITY,
            max: f64::NEG_INFINITY,
        }
    }
}

/// Derives a table from a table file's bytes (CSV or TSV in any encoding the readers decode,
/// Parquet, Feather or Arrow).
pub fn derive(name: &str, bytes: &[u8], spec: &Spec) -> Result<Derived, ReadError> {
    if let Some(p) = spec.problem() {
        return Err(ReadError::new(ErrorKind::Unsupported, p));
    }
    if crate::kind_of(name)? != Kind::Table {
        return Err(ReadError::new(
            ErrorKind::Unsupported,
            format!("{name}: derived data is made from CSV, TSV, Parquet, Feather or Arrow files"),
        ));
    }
    let table = crate::table::load(name, bytes, 0, usize::MAX, &Limits::default())?;
    let header: Vec<String> = table
        .columns
        .iter()
        .map(|c| c.trim_start_matches('\u{feff}').trim().to_owned())
        .collect();
    let col = |c: &str| {
        header.iter().position(|h| h == c).ok_or_else(|| {
            ReadError::new(
                ErrorKind::Unsupported,
                format!(
                    "{name} has no column {c} (its columns: {})",
                    header.join(", ")
                ),
            )
        })
    };
    let date = spec.date.as_deref().map(col).transpose()?;
    let by: Vec<usize> = spec.by.iter().map(|c| col(c)).collect::<Result<_, _>>()?;
    let of: Vec<usize> = spec
        .columns
        .iter()
        .map(|m| col(&m.of))
        .collect::<Result<_, _>>()?;
    // Each distinct column (a column may be measured more than once) is accumulated once.
    let mut distinct: Vec<usize> = of.clone();
    distinct.sort_unstable();
    distinct.dedup();
    let slot: Vec<usize> = of
        .iter()
        .map(|c| distinct.binary_search(c).unwrap())
        .collect();

    let mut keys: HashMap<Vec<String>, usize> = HashMap::new();
    let mut key_list: Vec<Vec<String>> = Vec::new();
    let mut groups: BTreeMap<(i64, u32, usize), Vec<Acc>> = BTreeMap::new();
    let mut skipped_rows = 0;
    let mut not_numbers = 0;
    let field =
        |row: &[Option<String>], i: usize| -> Option<String> { row.get(i).cloned().flatten() };
    for row in &table.rows {
        let (year, month) = match (date, spec.period) {
            (_, Period::All) => (0, 0),
            (Some(d), period) => match field(row, d).as_deref().and_then(year_month) {
                Some((y, m)) => (y, if period == Period::Month { m } else { 0 }),
                None => {
                    skipped_rows += 1;
                    continue;
                }
            },
            (None, _) => unreachable!("checked by problem()"),
        };
        let key: Vec<String> = by
            .iter()
            .map(|&i| field(row, i).unwrap_or_default())
            .collect();
        let k = match keys.get(&key) {
            Some(&k) => k,
            None => {
                key_list.push(key.clone());
                keys.insert(key, key_list.len() - 1);
                key_list.len() - 1
            }
        };
        let accs = groups
            .entry((year, month, k))
            .or_insert_with(|| vec![Acc::default(); distinct.len()]);
        for (acc, &c) in accs.iter_mut().zip(&distinct) {
            let Some(text) = row.get(c).and_then(|f| f.as_deref()) else {
                continue;
            };
            let text = text.trim();
            if text.is_empty() {
                continue;
            }
            match text.parse::<f64>() {
                Ok(x) if x.is_finite() => {
                    acc.sum += x;
                    acc.count += 1;
                    acc.min = acc.min.min(x);
                    acc.max = acc.max.max(x);
                }
                _ => not_numbers += 1,
            }
        }
    }

    let mut columns: Vec<String> = match spec.period {
        Period::All => vec![],
        Period::Year => vec!["year".into()],
        Period::Month => vec!["year".into(), "month".into()],
    };
    columns.extend(spec.by.iter().cloned());
    columns.extend(spec.columns.iter().map(|m| m.name.clone()));
    let rows = groups
        .into_iter()
        .map(|((year, month, k), accs)| {
            let mut r: Vec<Option<Field>> = Vec::with_capacity(columns.len());
            match spec.period {
                Period::All => {}
                Period::Year => r.push(Some(Field::Number(year as f64))),
                Period::Month => {
                    r.push(Some(Field::Number(year as f64)));
                    r.push(Some(Field::Number(month as f64)));
                }
            }
            r.extend(key_list[k].iter().map(|v| Some(Field::Text(v.clone()))));
            for (m, &s) in spec.columns.iter().zip(&slot) {
                let a = accs[s];
                let n = a.count as f64;
                let value = if a.count < m.min_count.unwrap_or(0) {
                    None
                } else {
                    match m.stat {
                        Stat::Count => Some(n),
                        Stat::Sum => Some(a.sum),
                        _ if a.count == 0 => None,
                        Stat::Mean => Some(a.sum / n),
                        Stat::Min => Some(a.min),
                        Stat::Max => Some(a.max),
                        // As the models written by hand take it: sum times days, then divided.
                        Stat::Total => Some(a.sum * days_in(year, month) as f64 / n),
                    }
                };
                r.push(value.map(Field::Number));
            }
            r
        })
        .collect();
    Ok(Derived {
        columns,
        rows,
        source_rows: table.rows.len(),
        skipped_rows,
        not_numbers,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn spec(period: Period, by: &[&str], cols: &[(&str, &str, Stat, Option<u32>)]) -> Spec {
        Spec {
            date: Some("DATE".into()),
            period,
            by: by.iter().map(|s| s.to_string()).collect(),
            columns: cols
                .iter()
                .map(|&(name, of, stat, min_count)| Measure {
                    name: name.into(),
                    of: of.into(),
                    stat,
                    min_count,
                })
                .collect(),
        }
    }

    const DAILY: &str = "\u{feff}\"DATE\",\"STATION\",\"P\",\"T\"\n\
        \"1930-01-01\",\"B\",\"1.5\",\"10\"\n\
        \"1930-01-02\",\"A\",\"\",\"12\"\n\
        \"1930-01-02\",\"B\",\"2\",\"x\"\n\
        \"1930-02-01\",\"A\",\"0.1\",\"\"\n\
        \"1930-02-02\",\"A\",\"0.2\",\"-3\"\n\
        \"bad\",\"A\",\"9\",\"9\"\n";

    #[test]
    fn groups_by_month_and_station_in_first_seen_order() {
        let s = spec(
            Period::Month,
            &["STATION"],
            &[
                ("p", "P", Stat::Sum, None),
                ("n", "P", Stat::Count, None),
                ("t", "T", Stat::Mean, None),
                ("tot", "P", Stat::Total, Some(2)),
            ],
        );
        let d = derive("w.csv", DAILY.as_bytes(), &s).unwrap();
        assert_eq!(
            d.columns,
            ["year", "month", "STATION", "p", "n", "t", "tot"]
        );
        assert_eq!(d.skipped_rows, 1);
        assert_eq!(d.not_numbers, 1);
        assert_eq!(d.source_rows, 6);
        // January: B first (it appears first in the file), then A.
        let csv = d.to_csv();
        let lines: Vec<&str> = csv.lines().collect();
        assert_eq!(
            lines[0],
            "\"year\",\"month\",\"STATION\",\"p\",\"n\",\"t\",\"tot\""
        );
        assert_eq!(lines[1], "1930,1,\"B\",3.5,2,10,54.25");
        assert_eq!(lines[2], "1930,1,\"A\",0,0,12,");
        // 0.1 + 0.2 is not 0.3 in doubles; the text reads back as the same double.
        let feb = (0.1 + 0.2) * 28.0 / 2.0;
        assert_eq!(
            lines[3],
            format!("1930,2,\"A\",0.30000000000000004,2,-3,{}", number_text(feb))
        );
        assert_eq!(lines.len(), 4);
    }

    #[test]
    fn year_and_all_periods() {
        let s = spec(Period::Year, &[], &[("p", "P", Stat::Max, None)]);
        let d = derive("w.csv", DAILY.as_bytes(), &s).unwrap();
        assert_eq!(d.to_csv(), "\"year\",\"p\"\n1930,2\n");
        let mut s = spec(Period::All, &["STATION"], &[("t", "T", Stat::Min, None)]);
        s.date = None;
        let d = derive("w.csv", DAILY.as_bytes(), &s).unwrap();
        // The bad date's row counts here: there is no period to place it in.
        assert_eq!(d.to_csv(), "\"STATION\",\"t\"\n\"B\",10\n\"A\",-3\n");
        assert_eq!(d.skipped_rows, 0);
    }

    #[test]
    fn refuses_what_it_cannot_do() {
        let s = spec(Period::Month, &[], &[("p", "RAIN", Stat::Sum, None)]);
        let e = derive("w.csv", DAILY.as_bytes(), &s).unwrap_err();
        assert!(e.message.contains("no column RAIN"), "{}", e.message);
        let s = spec(Period::All, &[], &[("p", "P", Stat::Total, None)]);
        assert!(s.problem().unwrap().contains("total"));
        let mut s = spec(Period::Month, &[], &[("p", "P", Stat::Sum, None)]);
        s.date = None;
        assert!(s.problem().unwrap().contains("date column"));
        let s = spec(Period::Month, &[], &[("year", "P", Stat::Sum, None)]);
        assert!(s.problem().unwrap().contains("two columns"));
        assert!(
            derive(
                "w.pdf",
                b"",
                &spec(Period::All, &[], &[("p", "P", Stat::Sum, None)])
            )
            .is_err()
        );
    }

    #[test]
    fn dates_and_days() {
        assert_eq!(year_month("1930-02-28"), Some((1930, 2)));
        assert_eq!(year_month("1930-12"), Some((1930, 12)));
        assert_eq!(year_month("2013-01-01T00:00:00"), Some((2013, 1)));
        assert_eq!(year_month("1930-13-01"), None);
        assert_eq!(year_month("30-01-01"), None);
        assert_eq!(days_in(1900, 2), 28);
        assert_eq!(days_in(2000, 2), 29);
        assert_eq!(days_in(1932, 0), 366);
        assert_eq!(number_text(-0.0), "0");
        assert_eq!(number_text(30.0), "30");
    }
}

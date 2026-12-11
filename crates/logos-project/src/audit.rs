//! Audit of an input data file: stretches held at one value, step functions, columns that copy
//! each other, gaps and outliers, so a researcher sees them before the results that depend on
//! them. For example, the Artificial Anasazi model's `adjustedPDSI.txt` holds constants from
//! year 994 to 1264, over both population peaks.
//!
//! The file comes in as rows of values (a table's lines, or a stream of values grouped by its
//! dictionary's column count, or one column when it has none). Positions are 1-based rows; when
//! the first column counts up by a steady step (a year, a day), flags also give its values.

use serde::Serialize;

/// One thing the audit found.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct AuditFlag {
    /// `constant`, `steps`, `copy`, `gap` or `outlier`.
    pub kind: String,
    pub column: String,
    /// First and last row (1-based) the flag covers.
    pub from: usize,
    pub to: usize,
    /// The time column's values at `from` and `to`, when the file has one.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub period: Option<(String, String)>,
    /// What was found, in a sentence.
    pub detail: String,
}

/// The audit of one file: its flags, and how its rows were read.
#[derive(Debug, Clone, Default, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Audit {
    pub rows: usize,
    pub columns: Vec<String>,
    /// The column read as time, when the first column counts up by a steady step.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub time_column: Option<String>,
    pub flags: Vec<AuditFlag>,
    /// Constant stretches found beyond those listed (the longest are listed).
    pub more_constant: usize,
}

/// Stretches listed per column at most; the rest are counted.
const MAX_STRETCHES: usize = 8;
/// Gaps (runs of missing values) listed per column at most; the rest are summed in one flag.
const MAX_GAPS: usize = 5;
/// Outliers listed per column at most.
const MAX_OUTLIERS: usize = 5;

fn number(s: &str) -> Option<f64> {
    s.trim()
        .trim_matches('"')
        .parse::<f64>()
        .ok()
        .filter(|x| x.is_finite())
}

/// A column that names or numbers rows (a year, a station, an id): repeated or stepped values
/// there are the design of the file, not something held.
fn key_column(name: &str) -> bool {
    name.to_ascii_lowercase()
        .split(|c: char| !c.is_ascii_alphanumeric())
        .any(|w| {
            [
                "year", "month", "day", "date", "time", "tick", "step", "id", "fips", "code",
                "station", "index",
            ]
            .contains(&w)
        })
}

/// Values that stand for "missing" in many data files.
fn missing(s: &str) -> bool {
    let t = s.trim().trim_matches('"');
    t.is_empty()
        || ["na", "nan", "null", "none", "-", "?"].contains(&t.to_ascii_lowercase().as_str())
        || number(t).is_some_and(|x| [-999.0, -9999.0, -99999.0].contains(&x))
}

/// A number as a person would write it: at most six decimals, no trailing zeros.
fn round(x: f64) -> String {
    format!("{}", (x * 1e6).round() / 1e6)
}

/// Audits `rows`, whose columns are named by `names` (generated names when it is short). A
/// first row that isn't numbers is read as the header.
pub fn audit(rows: &[Vec<String>], names: &[String]) -> Audit {
    let mut rows = rows.to_vec();
    let width = rows.iter().map(Vec::len).max().unwrap_or(0);
    let mut columns: Vec<String> = (0..width)
        .map(|i| {
            names.get(i).cloned().unwrap_or_else(|| {
                if width == 1 {
                    "values".into()
                } else {
                    format!("column {}", i + 1)
                }
            })
        })
        .collect();
    let header = rows.len() > 1
        && rows
            .first()
            .is_some_and(|first| first.iter().all(|v| number(v).is_none() && !missing(v)));
    if header {
        // The file's own header names its columns, whatever order the dictionary lists them in.
        let head = rows.remove(0);
        for (i, h) in head.iter().enumerate().take(columns.len()) {
            columns[i] = h.trim().trim_matches('"').to_string();
        }
    }
    let n = rows.len();
    let cell = |r: usize, c: usize| rows[r].get(c).map(String::as_str).unwrap_or("");
    let numbers: Vec<Vec<Option<f64>>> = (0..width)
        .map(|c| (0..n).map(|r| number(cell(r, c))).collect())
        .collect();
    let numeric: Vec<bool> = (0..width)
        .map(|c| {
            let present = (0..n).filter(|&r| !missing(cell(r, c))).count();
            present > 0 && numbers[c].iter().filter(|v| v.is_some()).count() * 10 >= present * 9
        })
        .collect();

    // A time column: the first column, numbers rising by one steady step, named like time
    // when the file names its columns (a county code can rise steadily too).
    let timeish = !header || {
        let name = columns
            .first()
            .map(|c| c.to_ascii_lowercase())
            .unwrap_or_default();
        [
            "year", "date", "time", "tick", "step", "day", "month", "period",
        ]
        .iter()
        .any(|w| name.contains(w))
    };
    let time = (width > 1 && timeish && numeric[0] && n >= 3)
        .then(|| {
            let v: Vec<f64> = numbers[0].iter().flatten().copied().collect();
            let steps: Vec<f64> = v.windows(2).map(|w| w[1] - w[0]).collect();
            let mut sorted = steps.clone();
            sorted.sort_by(f64::total_cmp);
            let step = *sorted.get(sorted.len() / 2)?;
            (step > 0.0
                && steps.iter().filter(|&&d| (d - step).abs() < 1e-9).count() * 10
                    >= steps.len() * 8)
                .then_some(step)
        })
        .flatten();
    let period = |from: usize, to: usize| {
        time.map(|_| {
            (
                cell(from, 0).trim().trim_matches('"').to_string(),
                cell(to, 0).trim().trim_matches('"').to_string(),
            )
        })
    };
    let mut flags = Vec::new();
    let mut more_constant = 0;

    for c in 0..width {
        let name = &columns[c];
        // Gaps: missing values, and jumps in the time column.
        let holes: Vec<usize> = (0..n).filter(|&r| missing(cell(r, c))).collect();
        let gaps = runs_of(&holes);
        for run in gaps.iter().take(MAX_GAPS) {
            let shown = cell(run.0, c).trim().trim_matches('"');
            flags.push(AuditFlag {
                kind: "gap".into(),
                column: name.clone(),
                from: run.0 + 1,
                to: run.1 + 1,
                period: period(run.0, run.1),
                detail: format!(
                    "{} missing value{} ({})",
                    run.1 - run.0 + 1,
                    if run.1 > run.0 { "s" } else { "" },
                    if shown.is_empty() { "empty" } else { shown }
                ),
            });
        }
        if gaps.len() > MAX_GAPS {
            let (a, b) = (gaps[MAX_GAPS].0, gaps.last().unwrap().1);
            flags.push(AuditFlag {
                kind: "gap".into(),
                column: name.clone(),
                from: a + 1,
                to: b + 1,
                period: period(a, b),
                detail: format!(
                    "{} more gaps; {} missing values in all",
                    gaps.len() - MAX_GAPS,
                    holes.len()
                ),
            });
        }
        if c == 0
            && let Some(step) = time
        {
            let jumps: Vec<(usize, f64, f64)> = (1..n)
                .filter_map(|r| {
                    let (a, b) = (numbers[0][r - 1]?, numbers[0][r]?);
                    ((b - a - step).abs() > 1e-9).then_some((r, a, b))
                })
                .collect();
            for &(r, a, b) in jumps.iter().take(MAX_GAPS) {
                flags.push(AuditFlag {
                    kind: "gap".into(),
                    column: name.clone(),
                    from: r,
                    to: r + 1,
                    period: period(r - 1, r),
                    detail: format!("{name} jumps from {a} to {b}; elsewhere it rises by {step}"),
                });
            }
            if jumps.len() > MAX_GAPS {
                flags.push(AuditFlag {
                    kind: "gap".into(),
                    column: name.clone(),
                    from: jumps[MAX_GAPS].0,
                    to: jumps.last().unwrap().0 + 1,
                    period: period(jumps[MAX_GAPS].0 - 1, jumps.last().unwrap().0),
                    detail: format!("{} more jumps in {name}", jumps.len() - MAX_GAPS),
                });
            }
        }
        if !numeric[c] || (c == 0 && time.is_some()) || n < 20 || key_column(name) {
            continue;
        }
        let v = &numbers[c];
        let present: Vec<f64> = v.iter().flatten().copied().collect();

        // Stretches held at one value: at least 10 rows.
        let min_len = 10;
        let mut stretches: Vec<(usize, usize, f64)> = Vec::new();
        let mut start = 0;
        for r in 1..=n {
            if r == n || v[r].is_none() || v[r] != v[start] {
                if let Some(x) = v[start]
                    && r - start >= min_len
                {
                    stretches.push((start, r - 1, x));
                }
                start = r;
            }
        }
        // A step function: few levels, changing seldom.
        let mut levels: Vec<f64> = present.clone();
        levels.sort_by(f64::total_cmp);
        levels.dedup();
        let changes = present.windows(2).filter(|w| w[0] != w[1]).count();
        if levels.len() <= 12 && present.len() >= 50 && changes * 10 <= present.len() {
            let shown: Vec<String> = levels.iter().take(8).map(|l| format!("{l}")).collect();
            flags.push(AuditFlag {
                kind: "steps".into(),
                column: name.clone(),
                from: 1,
                to: n,
                period: period(0, n - 1),
                detail: format!(
                    "a step function: {} distinct values ({}{}), changing {changes} times in {} values",
                    levels.len(),
                    shown.join(", "),
                    if levels.len() > 8 { ", ..." } else { "" },
                    present.len()
                ),
            });
        }
        // Stretches that follow one another (held at 4, then at 2, then at 4) are one region
        // held at constants.
        let mut regions: Vec<Vec<(usize, usize, f64)>> = Vec::new();
        for s in stretches {
            match regions.last_mut() {
                Some(r) if r.last().unwrap().1 + 1 == s.0 => r.push(s),
                _ => regions.push(vec![s]),
            }
        }
        let span = |r: &Vec<(usize, usize, f64)>| r.last().unwrap().1 - r[0].0;
        regions.sort_by(|a, b| span(b).cmp(&span(a)).then(a[0].0.cmp(&b[0].0)));
        more_constant += regions.len().saturating_sub(MAX_STRETCHES);
        let mut listed: Vec<_> = regions.into_iter().take(MAX_STRETCHES).collect();
        listed.sort_by_key(|r| r[0].0);
        for r in listed {
            let (a, b) = (r[0].0, r.last().unwrap().1);
            let detail = if r.len() == 1 {
                format!("held at {} for {} rows", round(r[0].2), b - a + 1)
            } else {
                let mut values: Vec<String> = r.iter().take(6).map(|s| round(s.2)).collect();
                let mut lengths: Vec<String> = r
                    .iter()
                    .take(6)
                    .map(|s| (s.1 - s.0 + 1).to_string())
                    .collect();
                if r.len() > 6 {
                    values.push("...".into());
                    lengths.push("...".into());
                }
                format!(
                    "held at constants ({}) for {} rows, in {} stretches of {}",
                    values.join(", "),
                    b - a + 1,
                    r.len(),
                    lengths.join(", ")
                )
            };
            flags.push(AuditFlag {
                kind: "constant".into(),
                column: name.clone(),
                from: a + 1,
                to: b + 1,
                period: period(a, b),
                detail,
            });
        }

        // Outliers: more than 6 robust standard deviations from the median of the values
        // around them (11 rows), so a series that trends isn't flagged at its ends.
        if present.len() >= 20 {
            let local = |r: usize| {
                let mut w: Vec<f64> = v[r.saturating_sub(5)..(r + 6).min(n)]
                    .iter()
                    .flatten()
                    .copied()
                    .collect();
                w.sort_by(f64::total_cmp);
                w[w.len() / 2]
            };
            let resid: Vec<Option<(f64, f64)>> = (0..n)
                .map(|r| v[r].map(|x| (x - local(r), local(r))))
                .collect();
            let mut dev: Vec<f64> = resid.iter().flatten().map(|d| d.0.abs()).collect();
            dev.sort_by(f64::total_cmp);
            let mad = 1.4826 * dev[dev.len() / 2];
            if mad > 0.0 {
                let far: Vec<usize> = (0..n)
                    .filter(|&r| resid[r].is_some_and(|d| d.0.abs() > 6.0 * mad))
                    .collect();
                for &r in far.iter().take(MAX_OUTLIERS) {
                    let (d, median) = resid[r].unwrap();
                    flags.push(AuditFlag {
                        kind: "outlier".into(),
                        column: name.clone(),
                        from: r + 1,
                        to: r + 1,
                        period: period(r, r),
                        detail: format!(
                            "{} is {:.1} robust standard deviations from the values around it (median {}){}",
                            round(v[r].unwrap()),
                            d.abs() / mad,
                            round(median),
                            if far.len() > MAX_OUTLIERS && r == far[MAX_OUTLIERS - 1] {
                                format!(" ({} more such values)", far.len() - MAX_OUTLIERS)
                            } else {
                                String::new()
                            }
                        ),
                    });
                }
            }
        }
    }

    // Columns that copy each other: equal, or one a fixed multiple plus a constant of the other.
    let candidates: Vec<usize> = (0..width)
        .filter(|&c| numeric[c] && !(c == 0 && time.is_some()))
        .collect();
    for (i, &a) in candidates.iter().enumerate() {
        for &b in &candidates[i + 1..] {
            if let Some(how) = copies(&numbers[a], &numbers[b]) {
                flags.push(AuditFlag {
                    kind: "copy".into(),
                    column: columns[b].clone(),
                    from: 1,
                    to: n,
                    period: period(0, n.saturating_sub(1)),
                    detail: format!("{} {how} {}", columns[b], columns[a]),
                });
            }
        }
    }
    Audit {
        rows: n,
        columns: columns.clone(),
        time_column: time.map(|_| columns[0].clone()),
        flags,
        more_constant,
    }
}

/// Runs of consecutive indices, as (first, last).
fn runs_of(idx: &[usize]) -> Vec<(usize, usize)> {
    let mut out: Vec<(usize, usize)> = Vec::new();
    for &i in idx {
        match out.last_mut() {
            Some(last) if last.1 + 1 == i => last.1 = i,
            _ => out.push((i, i)),
        }
    }
    out
}

/// How `b` copies `a`, if it does: "equals", or "is k times" (plus a constant).
fn copies(a: &[Option<f64>], b: &[Option<f64>]) -> Option<String> {
    let pairs: Vec<(f64, f64)> = a
        .iter()
        .zip(b)
        .filter_map(|(x, y)| Some(((*x)?, (*y)?)))
        .collect();
    if pairs.len() < 10 {
        return None;
    }
    let distinct = |f: fn(&(f64, f64)) -> f64| {
        let mut v: Vec<f64> = pairs.iter().map(f).collect();
        v.sort_by(f64::total_cmp);
        v.dedup();
        v.len()
    };
    // A column of one value copies every other constant column; that isn't news.
    if distinct(|p| p.0) < 3 || distinct(|p| p.1) < 3 {
        return None;
    }
    if pairs.iter().all(|(x, y)| x == y) {
        return Some("equals".into());
    }
    let (x0, y0) = pairs[0];
    let (x1, y1) = *pairs.iter().find(|(x, _)| *x != x0)?;
    let k = (y1 - y0) / (x1 - x0);
    let c = y0 - k * x0;
    let tol = |y: f64| 1e-9 * (1.0 + y.abs());
    (k != 0.0 && pairs.iter().all(|(x, y)| (k * x + c - y).abs() <= tol(*y))).then(|| {
        if c.abs() <= tol(c) {
            format!("is {} times", round(k))
        } else {
            format!("is {} times plus {} of", round(k), round(c))
        }
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn table(text: &str) -> Vec<Vec<String>> {
        text.lines()
            .map(|l| l.split(',').map(str::to_string).collect())
            .collect()
    }

    /// The Anasazi case: one stream of values held at constants for long stretches, which
    /// follow one another into regions.
    #[test]
    fn a_stream_held_at_constants_is_listed_as_regions() {
        let text = include_str!("../../../corpus/own/aa4-combined/data/adjustedPDSI.txt");
        let rows: Vec<Vec<String>> = text
            .split_whitespace()
            .map(|v| vec![v.to_string()])
            .collect();
        let a = audit(&rows, &[]);
        assert_eq!(a.rows, 5200);
        assert_eq!(a.columns, ["values"]);
        // Year 994 is value 795 of the model's general series (item year - 200): the region
        // the audit found, years 994 to 1264, held at 4, 2 and 4.
        let held: Vec<&AuditFlag> = a.flags.iter().filter(|f| f.kind == "constant").collect();
        assert!(
            held.iter().any(|f| f.from == 795
                && f.to == 1065
                && f.detail
                    == "held at constants (4, 2, 4) for 271 rows, in 3 stretches of 134, 42, 95"),
            "{held:?}"
        );
        assert!(held.len() <= MAX_STRETCHES && a.more_constant > 0);
    }

    /// A table with a year column: a gap, a jump in the years, a copied column, an outlier and
    /// a held stretch, each with its years.
    #[test]
    fn a_table_with_a_time_column_gives_periods() {
        let mut text = String::from("year,rain,rain_mm,temp\n");
        for i in 0..60 {
            let year = if i < 40 { 1900 + i } else { 1905 + i };
            let rain = (i * 7 % 13) as f64;
            let temp = if (20..35).contains(&i) {
                "10".to_string()
            } else if i == 50 {
                "500".to_string()
            } else if i == 5 {
                "NA".to_string()
            } else {
                format!("{}", 10 + i % 5)
            };
            text.push_str(&format!("{year},{rain},{},{temp}\n", rain * 25.4));
        }
        let a = audit(&table(&text), &[]);
        assert_eq!(a.time_column.as_deref(), Some("year"));
        assert_eq!(a.rows, 60);
        let find = |kind: &str| {
            a.flags
                .iter()
                .filter(|f| f.kind == kind)
                .collect::<Vec<_>>()
        };
        let gaps = find("gap");
        assert!(
            gaps.iter().any(|f| f.column == "temp"
                && f.from == 6
                && f.period == Some(("1905".into(), "1905".into()))),
            "{gaps:?}"
        );
        assert!(
            gaps.iter()
                .any(|f| f.column == "year" && f.detail.contains("jumps from 1939 to 1945")),
            "{gaps:?}"
        );
        let copy = find("copy");
        assert_eq!(copy.len(), 1, "{copy:?}");
        assert_eq!(copy[0].detail, "rain_mm is 25.4 times rain");
        let held = find("constant");
        assert!(
            held.iter().any(|f| f.column == "temp"
                && f.from == 21
                && f.to == 36
                && f.period == Some(("1920".into(), "1935".into()))),
            "{held:?}"
        );
        assert!(
            find("outlier")
                .iter()
                .any(|f| f.column == "temp" && f.from == 51),
            "{:?}",
            a.flags
        );
    }

    /// Ordinary data has nothing to say.
    #[test]
    fn varied_data_has_no_flags() {
        let rows: Vec<Vec<String>> = (0..100)
            .map(|i| {
                vec![
                    format!("{}", (i * 37 % 101) as f64 / 3.0),
                    format!("{}", (i * 53 % 97) as f64),
                ]
            })
            .collect();
        let a = audit(&rows, &["a".into(), "b".into()]);
        assert!(a.flags.is_empty(), "{:?}", a.flags);
    }
}

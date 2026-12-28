//! The year-value reader: one place that turns a series layer's rows (`date,value`) into the
//! value of a year. The rain `rain-monthly.csv` that Logos fetches and a year-value table the
//! author adds (`dataadd`) are both read here, through `landscape:series-total` and
//! `landscape:series-years`, so the two paths cannot differ.
//!
//! A row's date is a year (`1990`), a month (`1990-01`) or a day (`1990-01-15`). A year with
//! monthly or daily rows is the sum of them, and every month must be there with a value; a year
//! with one row is that row. A value that is empty or `-9999` is not recorded: asking for a year
//! that holds one is an error that names the month, never a zero. Reading adds no random draws.

use std::collections::BTreeMap;

use super::open::Cell;

/// What the series files write for a value not recorded (`chirps::MISSING`).
pub const MISSING: f64 = -9999.0;

/// The year and the month of a row's date (the month is `None` for a plain year).
fn date_of(cell: &Cell) -> Option<(i32, Option<u32>)> {
    match cell {
        Cell::Number(n) => {
            (n.fract() == 0.0 && (1.0..=9999.0).contains(n)).then_some((*n as i32, None))
        }
        Cell::Text(t) => {
            let t = t.trim();
            let mut parts = t.splitn(3, '-');
            let year: i32 = parts.next()?.parse().ok()?;
            match parts.next() {
                None => Some((year, None)),
                Some(m) => {
                    let month: u32 = m.parse().ok().filter(|m| (1..=12).contains(m))?;
                    if let Some(d) = parts.next()
                        && d.get(..2).and_then(|d| d.parse::<u32>().ok()).is_none()
                    {
                        return None;
                    }
                    Some((year, Some(month)))
                }
            }
        }
    }
}

fn value_of(cell: &Cell) -> Option<f64> {
    match cell {
        Cell::Number(n) if *n != MISSING && n.is_finite() => Some(*n),
        _ => None,
    }
}

/// A year, with its month when the date has one, and the value when the row has one.
type Dated = ((i32, Option<u32>), Option<f64>);

/// The dated rows of a series: column 0 is the date, the column named `value` (else column 1)
/// the value.
fn dated(header: &[String], rows: &[Vec<Cell>]) -> Result<Vec<Dated>, String> {
    let col = header
        .iter()
        .position(|h| h.trim().eq_ignore_ascii_case("value"))
        .unwrap_or(1);
    if header.len() < 2 || col == 0 {
        return Err("a year-value series needs a date column and a value column".into());
    }
    let mut out = Vec::new();
    for (i, row) in rows.iter().enumerate() {
        let date = row.first().and_then(date_of).ok_or_else(|| {
            format!(
                "row {} of the series has a date that is not a year, a month or a day",
                i + 1
            )
        })?;
        out.push((date, row.get(col).and_then(value_of)));
    }
    Ok(out)
}

/// The first and the last year the series has rows for.
pub fn years(header: &[String], rows: &[Vec<Cell>]) -> Result<(i32, i32), String> {
    let d = dated(header, rows)?;
    let first = d.iter().map(|r| r.0.0).min();
    let last = d.iter().map(|r| r.0.0).max();
    first
        .zip(last)
        .ok_or_else(|| "the series has no rows".to_string())
}

/// The value of `year`: its one row, or the sum of its months (or days) in date order.
pub fn year_total(header: &[String], rows: &[Vec<Cell>], year: i32) -> Result<f64, String> {
    let d = dated(header, rows)?;
    let (first, last) = years(header, rows)?;
    let mine: Vec<_> = d.iter().filter(|r| r.0.0 == year).collect();
    if mine.is_empty() {
        return Err(format!(
            "the series has no rows for {year}; it covers {first} to {last}"
        ));
    }
    if mine.iter().all(|r| r.0.1.is_none()) {
        if mine.len() > 1 {
            return Err(format!("the series has {} rows for {year}", mine.len()));
        }
        return mine[0]
            .1
            .ok_or_else(|| format!("the series has no value recorded for {year}"));
    }
    if mine.iter().any(|r| r.0.1.is_none()) {
        return Err(format!(
            "the series mixes whole-year and monthly rows in {year}"
        ));
    }
    let mut months: BTreeMap<u32, Vec<f64>> = BTreeMap::new();
    for ((_, m), v) in mine.iter().map(|r| (r.0, r.1)) {
        let m = m.expect("checked above");
        let slot = months.entry(m).or_default();
        match v {
            Some(v) => slot.push(v),
            None => return Err(format!("{year}-{m:02} has no value recorded in the series")),
        }
    }
    let mut total = 0.0;
    for m in 1..=12u32 {
        match months.get(&m) {
            None => return Err(format!("{year}-{m:02} is not in the series")),
            Some(v) => total += v.iter().sum::<f64>(),
        }
    }
    Ok(total)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn num(n: f64) -> Cell {
        Cell::Number(n)
    }
    fn txt(t: &str) -> Cell {
        Cell::Text(t.into())
    }
    fn header() -> Vec<String> {
        vec!["date".into(), "value".into()]
    }

    #[test]
    fn a_year_of_months_is_their_sum_and_a_missing_month_is_an_error_not_a_zero() {
        let mut rows: Vec<Vec<Cell>> = (1..=12)
            .map(|m| vec![txt(&format!("1990-{m:02}")), num(m as f64)])
            .collect();
        rows.extend((1..=12).map(|m| {
            vec![
                txt(&format!("1991-{m:02}")),
                if m == 5 { num(MISSING) } else { num(1.0) },
            ]
        }));
        rows.push(vec![txt("1992-01"), num(3.0)]);
        assert_eq!(years(&header(), &rows), Ok((1990, 1992)));
        assert_eq!(year_total(&header(), &rows, 1990), Ok(78.0));
        assert_eq!(
            year_total(&header(), &rows, 1991).unwrap_err(),
            "1991-05 has no value recorded in the series"
        );
        assert_eq!(
            year_total(&header(), &rows, 1992).unwrap_err(),
            "1992-02 is not in the series"
        );
        assert!(
            year_total(&header(), &rows, 1989)
                .unwrap_err()
                .contains("covers 1990 to 1992")
        );
    }

    #[test]
    fn a_table_of_years_is_read_as_it_is() {
        let rows = vec![
            vec![num(1990.0), num(254.0)],
            vec![num(1991.0), txt("")],
            vec![num(1992.0), num(508.5)],
        ];
        assert_eq!(year_total(&header(), &rows, 1992), Ok(508.5));
        assert!(
            year_total(&header(), &rows, 1991)
                .unwrap_err()
                .contains("no value recorded for 1991")
        );
    }
}

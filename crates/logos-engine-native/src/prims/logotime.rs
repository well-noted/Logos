//! The `time` extension's LogoTimes: a date and time to the millisecond, a date, or a day of
//! the year. What they do is the extension's documentation in NetLogo's
//! manual; how text is read, how they are shown and their arithmetic are from research into
//! the extension's source and NetLogo 7.0.4's answers, recorded in
//! `crates/logos-native-bridge/tests/logotime.rs`. Times are local, with no zone and no
//! daylight saving, as in the extension. Patterns are those of Java's `DateTimeFormatter`
//! that the extension passes them to, in English.

use std::cmp::Ordering;
use std::sync::Arc;

use chrono::{Datelike, Months, NaiveDate, NaiveDateTime, NaiveTime, TimeDelta, Timelike};

/// What a LogoTime holds.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TimeKind {
    DateTime,
    Date,
    /// A month and a day, kept in the year 2000 (a leap year).
    Day,
}

impl TimeKind {
    /// The name the extension's messages give it.
    pub fn name(self) -> &'static str {
        match self {
            TimeKind::DateTime => "DateTime",
            TimeKind::Date => "Date",
            TimeKind::Day => "DayDate",
        }
    }
}

/// A period type.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Unit {
    Year,
    Month,
    Week,
    Day,
    DayOfYear,
    DayOfWeek,
    Hour,
    Minute,
    Second,
    Milli,
}

impl Unit {
    /// A period type from its name; case, spaces around it and a final "s" don't matter.
    pub fn parse(text: &str) -> Result<Unit, String> {
        let t = text.trim().to_lowercase();
        let t = t.strip_suffix('s').unwrap_or(&t);
        Ok(match t {
            "milli" => Unit::Milli,
            "second" => Unit::Second,
            "minute" => Unit::Minute,
            "hour" => Unit::Hour,
            "week" => Unit::Week,
            "month" => Unit::Month,
            "year" => Unit::Year,
            "day" | "dayofmonth" | "dom" => Unit::Day,
            "dayofyear" | "doy" | "julianday" | "jday" => Unit::DayOfYear,
            "dayofweek" | "dow" | "weekday" | "wday" => Unit::DayOfWeek,
            _ => return Err(format!("Unexpected type: {t}")),
        })
    }

    /// Its length in milliseconds, for the units that have a fixed one.
    pub fn millis(self) -> Option<f64> {
        match self {
            Unit::Week => Some(604_800_000.0),
            Unit::Day | Unit::DayOfYear => Some(86_400_000.0),
            Unit::Hour => Some(3_600_000.0),
            Unit::Minute => Some(60_000.0),
            Unit::Second => Some(1_000.0),
            Unit::Milli => Some(1.0),
            Unit::Year | Unit::Month | Unit::DayOfWeek => None,
        }
    }

    /// The name the extension's messages give it.
    pub fn name(self) -> &'static str {
        match self {
            Unit::Year => "Year",
            Unit::Month => "Month",
            Unit::Week => "Week",
            Unit::Day => "Day",
            Unit::DayOfYear => "DayOfYear",
            Unit::DayOfWeek => "DayOfWeek",
            Unit::Hour => "Hour",
            Unit::Minute => "Minute",
            Unit::Second => "Second",
            Unit::Milli => "Milli",
        }
    }
}

/// A LogoTime.
#[derive(Debug, Clone)]
pub struct LogoTime {
    pub kind: TimeKind,
    /// The time: a date's at midnight, a day's in the year 2000. For an anchored time, its
    /// time at tick 0.
    pub at: NaiveDateTime,
    /// The pattern it was read with, which it is shown in (`time:create-with-format`).
    pub pattern: Option<Arc<str>>,
    /// The time one tick stands for, when it follows the tick counter
    /// (`time:anchor-to-ticks`).
    pub anchor: Option<(f64, Unit)>,
}

/// Java's `Math.round` of a double: NaN is 0.
fn java_round(x: f64) -> i64 {
    if x.is_nan() {
        0
    } else {
        (x + 0.5).floor() as i64
    }
}

fn midnight(date: NaiveDate) -> NaiveDateTime {
    date.and_time(NaiveTime::MIN)
}

/// A month and day in the year 2000, or `None` for one no year has.
fn in_2000(month: u32, day: u32) -> Option<NaiveDate> {
    NaiveDate::from_ymd_opt(2000, month, day)
}

/// `n` months later (earlier when negative), on the last day of the month when the day is
/// past it, as Java's `plusMonths` does.
fn add_months(at: NaiveDateTime, n: i64) -> Option<NaiveDateTime> {
    let months = Months::new(u32::try_from(n.unsigned_abs()).ok()?);
    if n >= 0 {
        at.checked_add_months(months)
    } else {
        at.checked_sub_months(months)
    }
}

/// The whole years and the months beyond them from `start` to `end`, as Java's
/// `Period.between` counts them: whole months, less one when the end's day comes before the
/// start's (more one going back), the years and months having the sign of the whole.
fn period_between(start: NaiveDate, end: NaiveDate) -> (i64, i64) {
    let month = |d: NaiveDate| i64::from(d.year()) * 12 + i64::from(d.month0());
    let mut total = month(end) - month(start);
    let days = i64::from(end.day()) - i64::from(start.day());
    if total > 0 && days < 0 {
        total -= 1;
    } else if total < 0 && days > 0 {
        total += 1;
    }
    (total / 12, total % 12)
}

impl LogoTime {
    fn new(kind: TimeKind, at: NaiveDateTime) -> LogoTime {
        LogoTime {
            kind,
            at,
            pattern: None,
            anchor: None,
        }
    }

    /// Its value with the tick counter at `ticks` (-1 before `reset-ticks`, as the extension
    /// counts them): an anchored time is its time at tick 0 plus that many ticks.
    pub fn at_ticks(&self, ticks: f64) -> LogoTime {
        match self.anchor {
            Some((amount, unit)) => {
                let start = LogoTime {
                    anchor: None,
                    ..self.clone()
                };
                start
                    .plus(ticks * amount, unit)
                    .map(|t| LogoTime {
                        pattern: self.pattern.clone(),
                        ..t
                    })
                    .unwrap_or(start)
            }
            None => self.clone(),
        }
    }

    /// The text it is shown as: its pattern's, or `2000-01-02 03:04:05.678`, `2000-01-02`
    /// or `01-02`.
    pub fn text(&self) -> String {
        if let Some(p) = &self.pattern
            && let Ok(s) = format(self.at, p)
        {
            return s;
        }
        match self.kind {
            TimeKind::DateTime => self.at.format("%Y-%m-%d %H:%M:%S%.3f").to_string(),
            TimeKind::Date => self.at.format("%Y-%m-%d").to_string(),
            TimeKind::Day => self.at.format("%m-%d").to_string(),
        }
    }

    /// `time:plus`: months and years as whole numbers (rounded), the other units as whole
    /// milliseconds (cut toward 0); a date or day keeps the day the sum falls on.
    pub fn plus(&self, amount: f64, unit: Unit) -> Result<LogoTime, String> {
        let at = match unit {
            Unit::Year | Unit::Month => {
                let n = java_round(amount);
                let months = if unit == Unit::Year {
                    n.saturating_mul(12)
                } else {
                    n
                };
                add_months(self.at, months).ok_or("the time is out of range")?
            }
            Unit::DayOfWeek => {
                return Err("DayOfWeek type is not supported by the time:plus primitive".into());
            }
            u => {
                let ms = (amount * u.millis().unwrap_or(1.0)) as i64;
                self.at
                    .checked_add_signed(TimeDelta::milliseconds(ms))
                    .ok_or("the time is out of range")?
            }
        };
        let at = match self.kind {
            TimeKind::DateTime => at,
            TimeKind::Date => midnight(at.date()),
            TimeKind::Day => midnight(in_2000(at.month(), at.day()).unwrap_or(at.date())),
        };
        Ok(LogoTime::new(self.kind, at))
    }

    /// The order of two times of one kind, with the message of `time:is-before?` and its kin.
    pub fn compare(&self, other: &LogoTime) -> Result<Ordering, String> {
        if self.kind != other.kind {
            return Err(format!(
                "time comparisons only work if the LogoTime's are the same variety, but you called with a {} and a {}",
                self.kind.name(),
                other.kind.name()
            ));
        }
        Ok(self.at.cmp(&other.at))
    }

    /// `time:difference-between`: from this time to `end`, in `unit`s: whole years, or the
    /// months beyond whole years, as calendars count them (from the dates alone); the other
    /// units from the milliseconds between.
    pub fn difference(&self, end: &LogoTime, unit: Unit) -> Result<f64, String> {
        if self.kind != end.kind {
            return Err(format!(
                "time comparisons only work if the LogoTimes are the same variety, but you called with a {} and a {}",
                self.kind.name(),
                end.kind.name()
            ));
        }
        match unit {
            Unit::Year if self.kind == TimeKind::Day => Err(
                "Year type is not supported by the time:difference-between primitive with LogoTimes of type DAY"
                    .into(),
            ),
            Unit::Year | Unit::Month => {
                let (years, months) = period_between(self.at.date(), end.at.date());
                Ok(if unit == Unit::Year { years } else { months } as f64)
            }
            Unit::DayOfWeek => Err(
                "DayOfWeek coding type is not supported by the time:difference-between primitive"
                    .into(),
            ),
            u => Ok((end.at - self.at).num_milliseconds() as f64 / u.millis().unwrap_or(1.0)),
        }
    }

    /// `time:get`: a field of the time; a date's and a day's time of day is 0, a day's year
    /// 2000. Weeks start on Sunday, the first being the one January 1 is in; days of the week
    /// go from Monday, 1, to Sunday, 7.
    pub fn get(&self, unit: Unit) -> f64 {
        let at = self.at;
        let date = at.date();
        f64::from(match unit {
            Unit::Year => date.year() as u32,
            Unit::Month => date.month(),
            Unit::Day => date.day(),
            Unit::DayOfYear => date.ordinal(),
            Unit::DayOfWeek => date.weekday().number_from_monday(),
            Unit::Week => {
                let jan1 = date.with_ordinal(1).unwrap_or(date);
                (date.ordinal0() + jan1.weekday().num_days_from_sunday()) / 7 + 1
            }
            Unit::Hour => at.hour(),
            Unit::Minute => at.minute(),
            Unit::Second => at.second(),
            Unit::Milli => at.nanosecond() / 1_000_000,
        })
    }
}

/// `time:create`: a time from text in one of the extension's forms: a date
/// of year, month and day, or a month and day, separated by "-" (or "/" when there is no "-"),
/// each part one digit or more; a time after a space or "T", of hours, then minutes, seconds
/// and a fraction of a second if given, the fraction cut to milliseconds. "now" or nothing is
/// the computer's time now. The text is read as NetLogo's extension reads it: every space
/// becomes a "T" first (so its errors show the text so), the date and the time are what come
/// before and after the "T", and its errors are of the kind of what it could not read.
pub fn parse(text: &str) -> Result<LogoTime, String> {
    if text.is_empty() || text == "now" {
        let now = crate::platform::local_now().naive_local();
        let ms = now.and_utc().timestamp_subsec_millis() * 1_000_000;
        let at = now.with_nanosecond(ms).unwrap_or(now);
        return Ok(LogoTime::new(TimeKind::DateTime, at));
    }
    let s = text.replace(' ', "T");
    let fragment = || format!("Invalid string fragment: {s}");
    let illegal_date = || "Illegal Date String(DateTime Error)".to_string();
    // Java's `split`: the empty strings at the end are dropped.
    let mut pieces: Vec<&str> = s.split('T').collect();
    while pieces.last() == Some(&"") {
        pieces.pop();
    }
    let (date, time) = match pieces.as_slice() {
        [d] => (d.trim(), None),
        [d, t] => (d.trim(), Some(t.trim())),
        _ => return Err(fragment()),
    };
    let delimiter = if s.contains('-') { '-' } else { '/' };
    let mut parts: Vec<&str> = date.split(delimiter).collect();
    if date.contains(':') || (parts.len() == 1 && delimiter == '/') {
        return Err(fragment());
    }
    while parts.last() == Some(&"") {
        parts.pop();
    }
    let bad_time = || "Invalid Time String: [Ljava.lang.String;@0".to_string();
    // The time: hours, minutes, seconds and a fraction (hours and minutes of two characters at
    // most, the seconds too).
    let mut clock: Option<(&str, &str, &str, &str)> = None;
    if let Some(time) = time {
        if time.ends_with(':') {
            return Err(bad_time());
        }
        let fields: Vec<&str> = time.split(':').collect();
        if fields.len() > 3 {
            return Err(bad_time());
        }
        let (seconds, fraction) = match fields.get(2) {
            Some(sec) => sec.split_once('.').unwrap_or((sec, "")),
            None => ("0", ""),
        };
        let hours = fields[0];
        let minutes = fields.get(1).copied().unwrap_or("0");
        if hours.chars().count() > 2 || minutes.chars().count() > 2 {
            return Err(bad_time());
        }
        if seconds.chars().count() > 2 {
            return Err("Illegal Second String".to_string());
        }
        clock = Some((hours, minutes, seconds, fraction));
    }
    let pad = |p: &str| match p.chars().count() {
        0 => "00".to_owned(),
        1 => format!("0{p}"),
        _ => p.to_owned(),
    };
    let number = |p: &str| {
        let p = p.trim();
        if !p.is_empty() && p.bytes().all(|b| b.is_ascii_digit()) {
            p.parse::<u32>().unwrap_or(u32::MAX)
        } else {
            u32::MAX
        }
    };
    let failed = |normal: &str| format!("Extension could not parse input: {normal} and None");
    match parts.len() {
        2 => {
            let normal = format!("{}-{}", pad(parts[0]), pad(parts[1]));
            if clock.is_some() {
                let (h, m, sec, f) = clock.unwrap_or_default();
                let millis = millis_text(f);
                return Err(failed(&format!(
                    "{normal}T{}:{}:{}.{millis}",
                    pad(h),
                    pad(m),
                    pad(sec)
                )));
            }
            // A part of more than two characters is no month or day, in the DateTime's words.
            if parts.iter().any(|p| p.trim().chars().count() > 2) {
                return Err(illegal_date());
            }
            let date =
                in_2000(number(parts[0]), number(parts[1])).ok_or_else(|| failed(&normal))?;
            Ok(LogoTime::new(TimeKind::Day, midnight(date)))
        }
        3 => {
            let normal_date = format!("{}-{}-{}", pad(parts[0]), pad(parts[1]), pad(parts[2]));
            let year = if parts[0].trim().len() == 4 {
                Some(number(parts[0]))
            } else {
                None
            };
            let date = year
                .and_then(|y| i32::try_from(y).ok())
                .and_then(|y| NaiveDate::from_ymd_opt(y, number(parts[1]), number(parts[2])));
            let Some((h, m, sec, f)) = clock else {
                let date = date.ok_or_else(|| failed(&normal_date))?;
                return Ok(LogoTime::new(TimeKind::Date, midnight(date)));
            };
            let millis = millis_text(f);
            let normal = format!("{normal_date}T{}:{}:{}.{millis}", pad(h), pad(m), pad(sec));
            let time = NaiveTime::from_hms_milli_opt(
                if h.is_empty() { 0 } else { number(h) },
                if m.is_empty() { 0 } else { number(m) },
                if sec.is_empty() { 0 } else { number(sec) },
                number(&millis),
            );
            match (date, time) {
                (Some(d), Some(t)) => Ok(LogoTime::new(TimeKind::DateTime, d.and_time(t))),
                _ => Err(failed(&normal)),
            }
        }
        _ => Err(illegal_date()),
    }
}

/// The fraction of a second as three digits: cut after three, filled with zeros.
fn millis_text(fraction: &str) -> String {
    let mut millis: String = fraction.chars().take(3).collect();
    while millis.chars().count() < 3 {
        millis.push('0');
    }
    millis
}

/// A piece of a pattern: a letter repeated, or text.
#[derive(Debug, PartialEq)]
enum Piece {
    Field(char, usize),
    Text(String),
    /// `[`, which opens an optional section.
    Open,
    /// `]`, which closes one.
    Close,
}

/// A `DateTimeFormatter` pattern's pieces: letters in runs, text in single quotes (two for
/// a quote), anything else as it is.
fn pieces(pattern: &str) -> Result<Vec<Piece>, String> {
    let chars: Vec<char> = pattern.chars().collect();
    let mut out = Vec::new();
    let mut i = 0;
    while i < chars.len() {
        let c = chars[i];
        if c.is_ascii_alphabetic() {
            let mut n = 1;
            while i + n < chars.len() && chars[i + n] == c {
                n += 1;
            }
            out.push(Piece::Field(c, n));
            i += n;
        } else if c == '\'' {
            let mut text = String::new();
            i += 1;
            loop {
                match chars.get(i) {
                    None => {
                        return Err(format!(
                            "Pattern ends with an incomplete string literal: {pattern}"
                        ));
                    }
                    Some('\'') if chars.get(i + 1) == Some(&'\'') => {
                        text.push('\'');
                        i += 2;
                    }
                    Some('\'') => {
                        i += 1;
                        break;
                    }
                    Some(&ch) => {
                        text.push(ch);
                        i += 1;
                    }
                }
            }
            if text.is_empty() {
                text.push('\'');
            }
            out.push(Piece::Text(text));
        } else if c == '[' {
            out.push(Piece::Open);
            i += 1;
        } else if c == ']' {
            out.push(Piece::Close);
            i += 1;
        } else {
            out.push(Piece::Text(c.to_string()));
            i += 1;
        }
    }
    Ok(out)
}

const MONTHS: [&str; 12] = [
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
];

const DAYS: [&str; 7] = [
    "Monday",
    "Tuesday",
    "Wednesday",
    "Thursday",
    "Friday",
    "Saturday",
    "Sunday",
];

/// A number at least `width` digits wide.
fn padded(n: i64, width: usize) -> String {
    format!("{n:0width$}")
}

/// A name in full (4 letters), short (3 or fewer) or by its first letter (5).
fn name_of(name: &str, n: usize) -> String {
    match n {
        4 => name.to_owned(),
        5 => name[..1].to_owned(),
        _ => name[..3].to_owned(),
    }
}

/// The day of the week with Sunday first, 1 to 7 (`e`, `c` and week fields in the en-US
/// locale NetLogo's `time` extension formats in).
fn sunday_first(date: NaiveDate) -> i64 {
    i64::from(date.weekday().num_days_from_sunday()) + 1
}

/// The week-based year and week of the year for en-US: weeks start on Sunday and week 1 is the
/// one January 1 is in, so a week belongs to the year its Saturday is in (`Y` and `w`).
fn week_based(date: NaiveDate) -> (i64, i64) {
    let saturday = date + TimeDelta::days(7 - sunday_first(date));
    (
        i64::from(saturday.year()),
        i64::from(saturday.ordinal0() / 7 + 1),
    )
}

/// The week of the month for en-US: weeks start on Sunday and week 1 is the one the 1st is in
/// (`W`).
fn week_of_month(date: NaiveDate) -> i64 {
    let first = date.with_day(1).unwrap_or(date);
    (i64::from(date.day0()) + i64::from(first.weekday().num_days_from_sunday())) / 7 + 1
}

/// The day within its aligned week of the month, 1 to 7 (`F`).
fn aligned_day_of_week_in_month(date: NaiveDate) -> i64 {
    i64::from(date.day0() % 7) + 1
}

fn quarter(date: NaiveDate) -> usize {
    (date.month0() / 3) as usize
}

const ORDINAL_QUARTERS: [&str; 4] = ["1st quarter", "2nd quarter", "3rd quarter", "4th quarter"];

/// The days from 1858-11-17 (`g`, the modified Julian day).
fn modified_julian_day(date: NaiveDate) -> i64 {
    i64::from(date.num_days_from_ce()) - 678_576
}

/// What Java's `LocalDateTime.toString` shows, which its messages quote.
fn java_local_date_time(at: NaiveDateTime) -> String {
    let mut text = format!("{}T{:02}:{:02}", at.date(), at.hour(), at.minute());
    let nanos = at.nanosecond() % 1_000_000_000;
    if at.second() > 0 || nanos > 0 {
        text.push_str(&format!(":{:02}", at.second()));
    }
    if nanos > 0 {
        if nanos.is_multiple_of(1_000_000) {
            text.push_str(&format!(".{:03}", nanos / 1_000_000));
        } else if nanos.is_multiple_of(1_000) {
            text.push_str(&format!(".{:06}", nanos / 1_000));
        } else {
            text.push_str(&format!(".{nanos:09}"));
        }
    }
    text
}

/// Java's pattern checks, in the words of its `IllegalArgumentException`s: a letter that is
/// not one, or one repeated more often than it can be.
fn check_letter(c: char, n: usize) -> Result<(), String> {
    const LETTERS: &str = "GuyDMLdQqYwWEecFaBhKkHmsSAnNVzOXxZgvp";
    if !LETTERS.contains(c) {
        return Err(format!("Unknown pattern letter: {c}"));
    }
    let most = match c {
        'd' | 'H' | 'h' | 'K' | 'k' | 'm' | 's' | 'w' => 2,
        'D' => 3,
        'M' | 'L' | 'E' | 'e' | 'c' | 'Q' | 'q' | 'G' => 5,
        'a' | 'W' | 'F' => 1,
        _ => usize::MAX,
    };
    if n > most {
        return Err(format!("Too many pattern letters: {c}"));
    }
    match c {
        'c' if n == 2 => Err("Invalid pattern \"cc\"".into()),
        'S' if n > 9 => Err(format!(
            "Minimum width must be from 0 to 9 inclusive but was {n}"
        )),
        'V' if n != 2 => Err("Pattern letter count must be 2: V".into()),
        _ => Ok(()),
    }
}

/// The pattern `time:show` uses when it is given none (an empty one, or one of white space).
const DEFAULT_PATTERN: &str = "yyyy-MM-dd HH:mm:ss.SSS";

/// `time:show`: the time in a pattern. `[` and `]` bracket an optional section, which is left
/// out when something in it cannot be shown; `p` pads what follows it with spaces.
pub fn format(at: NaiveDateTime, pattern: &str) -> Result<String, String> {
    let pattern = if pattern.trim().is_empty() {
        DEFAULT_PATTERN
    } else {
        pattern
    };
    let mut out = String::new();
    let pieces = pieces(pattern)?;
    // Java reads the whole pattern before it formats anything.
    for piece in &pieces {
        if let Piece::Field(c, n) = piece {
            check_letter(*c, *n)?;
        }
    }
    // Where each open optional section began in the output; and, when something in one could
    // not be shown, the depth of the section being skipped.
    let mut open: Vec<usize> = Vec::new();
    let mut dead: Option<usize> = None;
    let mut pad: Option<usize> = None;
    let mut pieces = pieces.into_iter().peekable();
    while let Some(piece) = pieces.next() {
        match piece {
            Piece::Open => open.push(out.len()),
            Piece::Close => {
                if open.pop().is_none() {
                    return Err("Pattern invalid as it contains ] without previous [".into());
                }
                if dead.is_some_and(|d| open.len() < d) {
                    dead = None;
                }
            }
            _ if dead.is_some() => {}
            Piece::Field('p', n) => {
                if pieces.peek().is_none() {
                    return Err(format!(
                        "Pad letter 'p' must be followed by valid pad pattern: {}",
                        pattern
                    ));
                }
                pad = Some(n);
            }
            piece => {
                let shown = match piece {
                    Piece::Text(t) => Ok(t),
                    Piece::Field(c, n) => field(at, c, n),
                    _ => unreachable!("a section's bracket is handled above"),
                };
                let shown = shown.and_then(|t| match pad.take() {
                    Some(width) => {
                        let len = t.chars().count();
                        if len > width {
                            Err(format!(
                                "Cannot print as output of {len} characters exceeds pad width of {width}"
                            ))
                        } else {
                            Ok(format!("{}{t}", " ".repeat(width - len)))
                        }
                    }
                    None => Ok(t),
                });
                match shown {
                    Ok(t) => out.push_str(&t),
                    Err(e) => match open.last() {
                        Some(&start) => {
                            out.truncate(start);
                            dead = Some(open.len());
                        }
                        None => return Err(e),
                    },
                }
            }
        }
    }
    Ok(out)
}

/// A letter of a pattern, repeated `n` times, for the time `at`.
fn field(at: NaiveDateTime, c: char, n: usize) -> Result<String, String> {
    let date = at.date();
    let number = |v: i64| padded(v, n);
    Ok(match c {
        'y' | 'u' | 'Y' => {
            let y = if c == 'Y' {
                week_based(date).0
            } else {
                i64::from(at.year())
            };
            if n == 2 {
                padded(y.rem_euclid(100), 2)
            } else if n >= 4 && y > 0 && y.to_string().len() > n {
                // A year wider than the pattern is written with its sign.
                format!("+{y}")
            } else {
                number(y)
            }
        }
        'w' => number(week_based(date).1),
        'W' => number(week_of_month(date)),
        'F' => number(aligned_day_of_week_in_month(date)),
        'e' | 'c' if n <= 2 => number(sunday_first(date)),
        'e' | 'c' => name_of(DAYS[date.weekday().num_days_from_monday() as usize], n),
        'G' => match n {
            4 => "Anno Domini".to_owned(),
            5 => "A".to_owned(),
            _ => "AD".to_owned(),
        },
        'Q' | 'q' => match n {
            1 | 2 => number(quarter(date) as i64 + 1),
            3 => format!("Q{}", quarter(date) + 1),
            4 => ORDINAL_QUARTERS[quarter(date)].to_owned(),
            _ => (quarter(date) + 1).to_string(),
        },
        'A' => number(
            i64::from(at.num_seconds_from_midnight()) * 1000
                + i64::from(at.nanosecond() % 1_000_000_000 / 1_000_000),
        ),
        'n' => number(i64::from(at.nanosecond() % 1_000_000_000)),
        'N' => number(
            i64::from(at.num_seconds_from_midnight()) * 1_000_000_000
                + i64::from(at.nanosecond() % 1_000_000_000),
        ),
        'g' => number(modified_julian_day(date)),
        'B' => {
            let minute = at.hour() * 60 + at.minute();
            match (minute, n) {
                (0, 5) => "mi".to_owned(),
                (0, _) => "midnight".to_owned(),
                (720, 5) => "n".to_owned(),
                (720, _) => "noon".to_owned(),
                (360..720, _) => "in the morning".to_owned(),
                (721..1080, _) => "in the afternoon".to_owned(),
                (1080..1260, _) => "in the evening".to_owned(),
                _ => "at night".to_owned(),
            }
        }
        'z' | 'V' => {
            return Err(format!(
                "Unable to extract ZoneId from temporal {}",
                java_local_date_time(at)
            ));
        }
        'Z' | 'X' | 'x' | 'O' => return Err("Unsupported field: OffsetSeconds".into()),
        'M' | 'L' => match n {
            1 | 2 => number(i64::from(at.month())),
            _ => name_of(MONTHS[at.month0() as usize], n),
        },
        'd' => number(i64::from(at.day())),
        'D' => number(i64::from(at.ordinal())),
        'E' => name_of(DAYS[at.weekday().num_days_from_monday() as usize], n),
        'a' => (if at.hour() < 12 { "AM" } else { "PM" }).to_owned(),
        'H' => number(i64::from(at.hour())),
        'k' => number(if at.hour() == 0 {
            24
        } else {
            i64::from(at.hour())
        }),
        'K' => number(i64::from(at.hour() % 12)),
        'h' => number(match at.hour() % 12 {
            0 => 12,
            h => i64::from(h),
        }),
        'm' => number(i64::from(at.minute())),
        's' => number(i64::from(at.second())),
        'S' => {
            let nanos = format!("{:09}", at.nanosecond() % 1_000_000_000);
            let mut s: String = nanos.chars().take(n).collect();
            while s.len() < n {
                s.push('0');
            }
            s
        }
        other => return Err(format!("Unknown pattern letter: {other}")),
    })
}

/// The pattern with its `Y`s (outside quotes) made `y`s: the extension reads a text with `Y`
/// as a year, and shows the time it made in that pattern, so a `YYYY` shows the year, not the
/// week-based year (NetLogo 7.0.4: 2015-12-31 read with "YYYY-MM-dd" shows 2015-12-31).
fn years_as_y(pattern: &str) -> String {
    let mut quoted = false;
    pattern
        .chars()
        .map(|c| {
            if c == '\'' {
                quoted = !quoted;
            }
            if c == 'Y' && !quoted { 'y' } else { c }
        })
        .collect()
}

/// What `parse_with` has read so far (it is cloned to try an optional section).
#[derive(Clone)]
struct Read {
    i: usize,
    year: Option<i64>,
    month: Option<i64>,
    day: Option<i64>,
    /// The day of the year, from `D`.
    ordinal: Option<i64>,
    /// A year read by `u`, which only has to make a date that exists.
    uyear: Option<i64>,
    hour: i64,
    minute: i64,
    second: i64,
    milli: i64,
    twelve: bool,
    pm: Option<bool>,
    kind: TimeKind,
    /// The fields of a date that the date's other fields give too (the week, the day of the
    /// week and the like): read and then checked against the date, as Java's parser does.
    checks: Vec<(char, usize, String)>,
    day_names: Vec<(usize, String)>,
}

/// The width of the fixed-width number fields that follow at once (no text between), which
/// Java's adjacent value parsing keeps for them when it reads a number of any width.
fn reserved_width(pieces: &[Piece]) -> usize {
    let mut width = 0;
    for piece in pieces {
        match piece {
            Piece::Field(c, n)
                if matches!(c, 'M' | 'd' | 'H' | 'h' | 'K' | 'k' | 'm' | 's') && *n == 2 =>
            {
                width += 2
            }
            Piece::Field('D', 3) => width += 3,
            _ => break,
        }
    }
    width
}

/// Reads the pieces of a pattern from the text, one after the other; an optional section is
/// read if it can be and left out if not.
fn read_pieces(pieces: &[Piece], chars: &[char], st: &mut Read) -> Result<(), ()> {
    let mut k = 0;
    while k < pieces.len() {
        match &pieces[k] {
            Piece::Open => {
                let mut depth = 1;
                let mut end = k + 1;
                while end < pieces.len() {
                    match pieces[end] {
                        Piece::Open => depth += 1,
                        Piece::Close => {
                            depth -= 1;
                            if depth == 0 {
                                break;
                            }
                        }
                        _ => {}
                    }
                    end += 1;
                }
                let saved = st.clone();
                if read_pieces(&pieces[k + 1..end.min(pieces.len())], chars, st).is_err() {
                    *st = saved;
                }
                k = end + 1;
                continue;
            }
            Piece::Close => {}
            Piece::Text(t) => {
                for ch in t.chars() {
                    if chars.get(st.i) != Some(&ch) {
                        return Err(());
                    }
                    st.i += 1;
                }
            }
            Piece::Field(c, n) => read_field(*c, *n, &pieces[k + 1..], chars, st)?,
        }
        k += 1;
    }
    Ok(())
}

fn read_field(c: char, n: usize, after: &[Piece], chars: &[char], st: &mut Read) -> Result<(), ()> {
    let read_number = |i: &mut usize, width: usize, at_least: bool, most: usize| -> Option<i64> {
        let start = *i;
        while *i < chars.len()
            && chars[*i].is_ascii_digit()
            && (at_least || *i - start < width)
            && *i - start < most
        {
            *i += 1;
        }
        let len = *i - start;
        if len == 0 || (!at_least && len != width) || (at_least && len < width) {
            return None;
        }
        chars[start..*i].iter().collect::<String>().parse().ok()
    };
    // Names are matched as they are written (Java's parser is case sensitive).
    let read_name = |i: &mut usize, names: &[&str], n: usize| -> Option<i64> {
        for (k, name) in names.iter().enumerate() {
            let candidate = name_of(name, n);
            let len = candidate.chars().count();
            let here: String = chars.iter().skip(*i).take(len).collect();
            if here == candidate {
                *i += len;
                return Some(k as i64);
            }
        }
        None
    };
    let numeric = |i: &mut usize| match n {
        1 => read_number(i, 1, true, usize::MAX),
        _ => read_number(i, n, false, usize::MAX),
    };
    match c {
        'y' | 'u' | 'Y' => {
            let v = if n == 2 {
                read_number(&mut st.i, 2, false, usize::MAX).map(|v| 2000 + v)
            } else {
                // The digits left for the fields that follow at once are not the year's.
                let run = chars[st.i.min(chars.len())..]
                    .iter()
                    .take_while(|c| c.is_ascii_digit())
                    .count();
                let most = run.saturating_sub(reserved_width(after));
                read_number(&mut st.i, n.max(1), true, most.max(1))
            };
            let v = v.ok_or(())?;
            if c == 'u' {
                // The extension takes the year from the era's year only: a `u` is read and
                // not kept, so a time read with one is a day.
                st.uyear = Some(v);
                return Ok(());
            }
            st.kind = st.kind.max_with(TimeKind::Date);
            // The extension reads a `Y` as a `y`: two year letters have to agree.
            if st.year.is_some_and(|y| y != v) {
                return Err(());
            }
            st.year = Some(v);
        }
        'M' | 'L' => {
            let v = match n {
                1 | 2 => numeric(&mut st.i),
                _ => read_name(&mut st.i, &MONTHS, n).map(|k| k + 1),
            };
            st.month = Some(v.ok_or(())?);
        }
        'd' => st.day = Some(numeric(&mut st.i).ok_or(())?),
        'D' => {
            st.ordinal = Some(
                if n == 3 {
                    read_number(&mut st.i, 3, false, usize::MAX)
                } else {
                    numeric(&mut st.i)
                }
                .ok_or(())?,
            )
        }
        'E' => {
            let start = st.i;
            read_name(&mut st.i, &DAYS, n).ok_or(())?;
            // The day's name has to be the date's day's (not for a day with no year).
            st.day_names.push((n, chars[start..st.i].iter().collect()));
        }
        'w' | 'W' | 'F' => {
            let start = st.i;
            numeric(&mut st.i).ok_or(())?;
            st.checks.push((c, n, chars[start..st.i].iter().collect()));
        }
        'e' | 'c' | 'Q' | 'q' if n <= 2 => {
            let start = st.i;
            numeric(&mut st.i).ok_or(())?;
            st.checks.push((c, n, chars[start..st.i].iter().collect()));
        }
        'e' | 'c' if n >= 3 => {
            let start = st.i;
            read_name(&mut st.i, &DAYS, n).ok_or(())?;
            st.checks.push((c, n, chars[start..st.i].iter().collect()));
        }
        'G' => {
            let want = match n {
                4 => "Anno Domini",
                5 => "A",
                _ => "AD",
            };
            let here: String = chars.iter().skip(st.i).take(want.len()).collect();
            if here != want {
                return Err(());
            }
            st.i += want.len();
        }
        'a' => {
            let v = read_name(&mut st.i, &["AM", "PM"], 4).ok_or(())?;
            st.pm = Some(v == 1);
        }
        'H' | 'k' | 'K' | 'h' => {
            st.kind = TimeKind::DateTime;
            let v = numeric(&mut st.i).ok_or(())?;
            st.twelve = matches!(c, 'h' | 'K');
            st.hour = match c {
                'k' if v == 24 => 0,
                'h' if v == 12 => 0,
                _ => v,
            };
        }
        'm' => {
            st.kind = TimeKind::DateTime;
            st.minute = numeric(&mut st.i).ok_or(())?;
        }
        's' => {
            st.kind = TimeKind::DateTime;
            st.second = numeric(&mut st.i).ok_or(())?;
        }
        'S' => {
            st.kind = TimeKind::DateTime;
            // The fraction takes the digits there are, whatever the letters' number.
            let start = st.i;
            read_number(&mut st.i, 1, true, 9).ok_or(())?;
            let digits: String = chars[start..st.i]
                .iter()
                .chain(std::iter::repeat(&'0'))
                .take(3)
                .collect();
            st.milli = digits.parse().unwrap_or(0);
        }
        'Z' if n == 5 => {
            // `Z`, or an offset as `+01:00`: read and not kept.
            if chars.get(st.i) == Some(&'Z') {
                st.i += 1;
            } else {
                if !matches!(chars.get(st.i), Some('+' | '-')) {
                    return Err(());
                }
                st.i += 1;
                read_number(&mut st.i, 2, false, usize::MAX).ok_or(())?;
                if chars.get(st.i) != Some(&':') {
                    return Err(());
                }
                st.i += 1;
                read_number(&mut st.i, 2, false, usize::MAX).ok_or(())?;
            }
        }
        'Z' if n <= 3 => {
            // An offset as `+0100`: read and not kept (the times have no zone).
            if !matches!(chars.get(st.i), Some('+' | '-')) {
                return Err(());
            }
            st.i += 1;
            read_number(&mut st.i, 4, false, usize::MAX).ok_or(())?;
        }
        _ => return Err(()),
    }
    Ok(())
}

/// `time:create-with-format`: a time read in a pattern; what it holds follows the pattern's
/// letters (an hour, a minute or a second: a date and time; a year: a date; else a day), as
/// the extension's source has it. A letter once reads one or more digits, more often
/// that many.
pub fn parse_with(text: &str, pattern: &str) -> Result<LogoTime, String> {
    // The extension makes every capital T in the text a space first (so ISO times read), which
    // is what its error says it read, and why a pattern's `'T'` or a "Tue" never matches.
    let text = text.replace('T', " ");
    let text = text.as_str();
    let failed = || format!("Extension could not parse input: {text} and Some({pattern})");
    let pieces = pieces(pattern).map_err(|_| failed())?;
    for piece in &pieces {
        if let Piece::Field(c, n) = piece {
            check_letter(*c, *n).map_err(|_| failed())?;
        }
    }
    let chars: Vec<char> = text.chars().collect();
    let mut st = Read {
        i: 0,
        year: None,
        month: None,
        day: None,
        ordinal: None,
        uyear: None,
        hour: 0,
        minute: 0,
        second: 0,
        milli: 0,
        twelve: false,
        pm: None,
        kind: TimeKind::Day,
        checks: Vec::new(),
        day_names: Vec::new(),
    };
    read_pieces(&pieces, &chars, &mut st).map_err(|_| failed())?;
    let Read {
        i,
        year,
        month,
        day,
        ordinal,
        uyear,
        mut hour,
        minute,
        second,
        milli,
        twelve,
        pm,
        kind,
        checks,
        day_names,
    } = st;
    if i != chars.len() {
        return Err(failed());
    }
    if !checks.is_empty() && kind == TimeKind::Day {
        return Err(failed());
    }
    if twelve && pm == Some(true) {
        hour += 12;
    }
    let small = |v: i64| u32::try_from(v).ok();
    // A year read by `u` has to make the date exist; the time is then in the year 2000.
    if let (Some(u), Some(m), Some(d)) = (uyear, month, day)
        && NaiveDate::from_ymd_opt(
            i32::try_from(u).map_err(|_| failed())?,
            small(m).ok_or_else(failed)?,
            small(d).ok_or_else(failed)?,
        )
        .is_none()
    {
        return Err(failed());
    }
    let year = year.or(uyear.map(|u| if kind == TimeKind::DateTime { u } else { 2000 }));
    let date = match kind {
        TimeKind::Day => in_2000(
            small(month.ok_or_else(failed)?).ok_or_else(failed)?,
            small(day.ok_or_else(failed)?).ok_or_else(failed)?,
        ),
        _ => match (ordinal, month, day) {
            (Some(o), None, None) => {
                let jan1 = NaiveDate::from_ymd_opt(
                    i32::try_from(year.ok_or_else(failed)?).map_err(|_| failed())?,
                    1,
                    1,
                );
                jan1.and_then(|d| d.with_ordinal(small(o)?))
            }
            _ => NaiveDate::from_ymd_opt(
                i32::try_from(year.ok_or_else(failed)?).map_err(|_| failed())?,
                small(month.ok_or_else(failed)?).ok_or_else(failed)?,
                small(day.ok_or_else(failed)?).ok_or_else(failed)?,
            ),
        },
    }
    .ok_or_else(failed)?;
    if let Some(o) = ordinal
        && (month.is_some() || day.is_some())
        && i64::from(date.ordinal()) != o
    {
        return Err(failed());
    }
    let time = NaiveTime::from_hms_milli_opt(
        small(hour).ok_or_else(failed)?,
        small(minute).ok_or_else(failed)?,
        small(second).ok_or_else(failed)?,
        small(milli).ok_or_else(failed)?,
    )
    .ok_or_else(failed)?;
    let at = if kind == TimeKind::DateTime {
        date.and_time(time)
    } else {
        midnight(date)
    };
    if kind != TimeKind::Day {
        for (n, read) in &day_names {
            let given = format(at, &"E".repeat(*n)).map_err(|_| failed())?;
            if *read != given {
                return Err(failed());
            }
        }
    }
    for (c, n, read) in &checks {
        let given = format(at, &c.to_string().repeat(*n)).map_err(|_| failed())?;
        let agrees = match (read.parse::<i64>(), given.parse::<i64>()) {
            (Ok(a), Ok(b)) => a == b,
            _ => *read == given,
        };
        if !agrees {
            return Err(failed());
        }
    }
    Ok(LogoTime {
        pattern: Some(Arc::from(years_as_y(pattern))),
        ..LogoTime::new(kind, at)
    })
}

impl TimeKind {
    /// The kind that holds more of the two, for a pattern's letters.
    fn max_with(self, other: TimeKind) -> TimeKind {
        match (self, other) {
            (TimeKind::DateTime, _) | (_, TimeKind::DateTime) => TimeKind::DateTime,
            (TimeKind::Date, _) | (_, TimeKind::Date) => TimeKind::Date,
            _ => TimeKind::Day,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn periods_count_as_javas_do() {
        let d = |y, m, d| NaiveDate::from_ymd_opt(y, m, d).unwrap();
        assert_eq!(period_between(d(2000, 1, 2), d(2000, 2, 15)), (0, 1));
        assert_eq!(period_between(d(2000, 1, 2), d(2000, 2, 1)), (0, 0));
        assert_eq!(period_between(d(2000, 1, 2), d(1999, 12, 1)), (0, -1));
        assert_eq!(period_between(d(2000, 1, 2), d(2001, 2, 3)), (1, 1));
        assert_eq!(period_between(d(2000, 1, 2), d(2001, 1, 1)), (0, 11));
    }

    #[test]
    fn patterns_split_into_letters_and_text() {
        assert_eq!(
            pieces("'at' HH 'o''clock'").unwrap(),
            [
                Piece::Text("at".into()),
                Piece::Text(" ".into()),
                Piece::Field('H', 2),
                Piece::Text(" ".into()),
                Piece::Text("o'clock".into()),
            ]
        );
    }

    /// What NetLogo 7.0.4 shows for week-based fields at year boundaries (en-US: weeks start
    /// on Sunday, week 1 holds January 1), probed 2026-12-02.
    #[test]
    fn week_letters_are_javas_en_us_ones() {
        let at = |date: &str| {
            NaiveDate::parse_from_str(date, "%Y-%m-%d")
                .unwrap()
                .and_hms_opt(0, 0, 0)
                .unwrap()
        };
        for (date, want) in [
            ("2015-12-31", "2016|01|1|5|5|3|4|2015"),
            ("2016-01-01", "2016|01|1|6|1|1|1|2016"),
            ("2014-12-29", "2015|01|1|2|5|1|4|2014"),
            ("2000-01-01", "2000|01|1|7|1|1|1|2000"),
            ("2012-12-30", "2013|01|1|1|6|2|4|2012"),
            ("2017-01-01", "2017|01|1|1|1|1|1|2017"),
            ("2016-12-31", "2016|53|53|7|5|3|4|2016"),
            ("2000-12-31", "2001|01|1|1|6|3|4|2000"),
            ("2021-01-03", "2021|02|2|1|2|3|1|2021"),
            ("2025-12-28", "2026|01|1|1|5|7|4|2025"),
        ] {
            let got = format(at(date), "YYYY|ww|w|e|W|F|Q|uuuu").unwrap();
            assert_eq!(got, want, "{date}");
        }
        for bad in ["www", "WW", "cc", "ddd", "SSSSSSSSSS", "l"] {
            assert!(format(at("2015-12-31"), bad).is_err(), "{bad}");
        }
        assert_eq!(
            format(at("2015-12-31"), "www").unwrap_err(),
            "Too many pattern letters: w"
        );
        assert_eq!(
            format(at("2015-12-31"), "cc").unwrap_err(),
            "Invalid pattern \"cc\""
        );
    }

    #[test]
    fn week_letters_parse_only_where_the_date_agrees() {
        let ok = |text: &str, pattern: &str| parse_with(text, pattern).map(|t| t.text());
        assert!(ok("2015-12-31 1", "yyyy-MM-dd w").is_ok());
        assert!(ok("2016-01-01", "YYYY-MM-dd").is_ok());
        assert!(ok("2015-12-31 53", "yyyy-MM-dd ww").is_err());
        assert!(ok("2015-12-31 2016", "yyyy-MM-dd YYYY").is_err());
        assert!(ok("2016-01", "YYYY-ww").is_err());
        assert!(
            ok("2015-12-31 Thu", "yyyy-MM-dd EEE").is_err(),
            "T is a space"
        );
        assert!(ok("2016-01-01 Fri", "yyyy-MM-dd EEE").is_ok());
        assert!(ok("2015-12-31 Wed", "yyyy-MM-dd EEE").is_err());
    }

    /// NetLogo 7.0.4 has no `weekofyear`, `weekyear` or `weekofmonth` for `time:get`: its
    /// bridge gives no value for them (a plain Java exception), and Logos an error.
    #[test]
    fn time_get_has_no_week_of_year_unit() {
        for name in [
            "weekofyear",
            "weekyear",
            "weekofmonth",
            "wofy",
            "week-of-year",
        ] {
            assert_eq!(
                Unit::parse(name).unwrap_err(),
                format!("Unexpected type: {name}")
            );
        }
        assert_eq!(Unit::parse("weeks"), Ok(Unit::Week));
        assert_eq!(Unit::parse("weekday"), Ok(Unit::DayOfWeek));
    }

    #[test]
    fn a_y_in_a_created_time_shows_as_a_year() {
        let t = parse_with("2015-12-31", "YYYY-MM-dd").unwrap();
        assert_eq!(t.text(), "2015-12-31");
        assert_eq!(
            format(t.at, "YYYY-MM-dd").unwrap(),
            "2016-12-31",
            "time:show with Y is the week-based year"
        );
        assert!(parse_with("2015-12-31 2015", "YYYY-MM-dd yyyy").is_ok());
    }
}

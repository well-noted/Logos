//! A wind record as a table of observations, and what the wind erosion module takes from it:
//! each month's mean speed, the shape of its distribution of speeds, and its rose.
//!
//! **The file** is a CSV with the columns `time`, `speed_ms`, `direction_deg`, `gust_ms` and
//! `quality`, at the source's own resolution (hourly, daily or monthly). `time` is
//! `YYYY-MM-DD`, with anything after the day kept as written (`2014-03-18T14:00`). `speed_ms`
//! is the wind speed in m/s at the height the series states, `direction_deg` is where the wind
//! comes from (0 is north, clockwise), `gust_ms` the gust where the source has one. An empty
//! field is a value not recorded.

use logos_landscape::wind::{Rose, gamma};

use crate::{Error, Result};

/// The header of a wind series file.
pub const HEADER: &str = "time,speed_ms,direction_deg,gust_ms,quality";

/// Where a series was recorded, or where it is to be used.
#[derive(Clone, Debug, PartialEq)]
pub struct Place {
    pub name: String,
    /// Degrees north and east.
    pub latitude: f64,
    pub longitude: f64,
}

impl Place {
    pub fn new(name: &str, latitude: f64, longitude: f64) -> Place {
        Place {
            name: name.to_string(),
            latitude,
            longitude,
        }
    }

    /// The distance to `other` along the earth's surface, km: the great-circle distance on a
    /// sphere of radius 6,371 km (the haversine formula).
    pub fn distance_km(&self, other: &Place) -> f64 {
        let (lat1, lat2) = (self.latitude.to_radians(), other.latitude.to_radians());
        let dlat = lat2 - lat1;
        let dlon = (other.longitude - self.longitude).to_radians();
        use logos_landscape::strict::{asin, cos, sin};
        let (s1, s2) = (sin(dlat / 2.0), sin(dlon / 2.0));
        let a = s1 * s1 + cos(lat1) * cos(lat2) * s2 * s2;
        6371.0 * 2.0 * asin(a.sqrt().min(1.0))
    }
}

/// One observation.
#[derive(Clone, Debug, PartialEq)]
pub struct Record {
    /// The time as the file writes it.
    pub time: String,
    pub year: i32,
    /// 1 to 12.
    pub month: u32,
    /// m/s.
    pub speed: Option<f64>,
    /// Degrees, where the wind comes from, 0 to 360.
    pub direction: Option<f64>,
    /// m/s.
    pub gust: Option<f64>,
    /// The source's quality mark, as written.
    pub quality: String,
}

impl Record {
    /// An observation at `time` (`YYYY-MM-DD`, with anything after it).
    pub fn new(time: &str, speed: Option<f64>, direction: Option<f64>) -> Result<Record> {
        let (year, month) = year_month(time)?;
        Ok(Record {
            time: time.to_string(),
            year,
            month,
            speed,
            direction,
            gust: None,
            quality: String::new(),
        })
    }
}

/// The year and month of a time written `YYYY-MM-DD...`.
fn year_month(time: &str) -> Result<(i32, u32)> {
    let bad = || Error::Invalid(format!("a time must start YYYY-MM-DD, not \"{time}\""));
    let mut parts = time.splitn(3, '-');
    let year: i32 = parts
        .next()
        .and_then(|y| y.trim().parse().ok())
        .ok_or_else(bad)?;
    let month: u32 = parts
        .next()
        .and_then(|m| m.trim().parse().ok())
        .ok_or_else(bad)?;
    if !(1..=12).contains(&month) || parts.next().is_none() {
        return Err(bad());
    }
    Ok((year, month))
}

/// A wind record.
#[derive(Clone, Debug, PartialEq)]
pub struct Series {
    pub place: Place,
    /// The height above the ground of the speeds, m (10 for most stations and reanalyses).
    pub height: f64,
    pub records: Vec<Record>,
}

/// A month of a series, summed over its years: what the wind erosion module takes.
#[derive(Clone, Debug, PartialEq)]
pub struct Month {
    /// 1 to 12.
    pub month: u32,
    /// How many speeds were recorded.
    pub speeds: usize,
    /// Their mean, m/s.
    pub mean_speed: f64,
    /// The shape `k` of the Weibull distribution with their coefficient of variation
    /// ([`weibull_shape`]); `None` with fewer than two speeds or a mean of 0.
    pub weibull_k: Option<f64>,
    /// How many directions went into the rose.
    pub directions: usize,
    /// The share of those winds from each heading 0, 45, ..., 315; `None` with no direction.
    pub rose: Option<[f64; 8]>,
}

impl Series {
    pub fn new(place: Place, height: f64) -> Series {
        Series {
            place,
            height,
            records: Vec::new(),
        }
    }

    /// Reads a series file (the module's description). `what` names the file in messages.
    pub fn from_csv(text: &str, place: Place, height: f64, what: &str) -> Result<Series> {
        let format = |message: String| Error::Format {
            path: what.to_string(),
            message,
        };
        let mut lines = text.lines();
        let header = lines
            .next()
            .unwrap_or("")
            .trim()
            .trim_start_matches('\u{feff}');
        if header != HEADER {
            return Err(format(format!(
                "the first line must be \"{HEADER}\", not \"{header}\""
            )));
        }
        let mut series = Series::new(place, height);
        for (n, line) in lines.enumerate() {
            if line.trim().is_empty() {
                continue;
            }
            let fields: Vec<&str> = line.split(',').collect();
            if fields.len() != 5 {
                return Err(format(format!(
                    "line {} has {} fields, not 5",
                    n + 2,
                    fields.len()
                )));
            }
            let number = |field: &str, name: &str| -> Result<Option<f64>> {
                let field = field.trim();
                if field.is_empty() {
                    return Ok(None);
                }
                match field.parse::<f64>() {
                    Ok(value) if value.is_finite() && value >= 0.0 => Ok(Some(value)),
                    _ => Err(format(format!(
                        "line {}: {name} must be a number, 0 or more, not \"{field}\"",
                        n + 2
                    ))),
                }
            };
            let time = fields[0].trim();
            let (year, month) =
                year_month(time).map_err(|e| format(format!("line {}: {e}", n + 2)))?;
            series.records.push(Record {
                time: time.to_string(),
                year,
                month,
                speed: number(fields[1], "speed_ms")?,
                direction: number(fields[2], "direction_deg")?.map(|d| d % 360.0),
                gust: number(fields[3], "gust_ms")?,
                quality: fields[4].trim().to_string(),
            });
        }
        Ok(series)
    }

    /// The series as a file. Numbers are written as short as reads back the same.
    pub fn to_csv(&self) -> String {
        let field = |value: Option<f64>| value.map(|v| v.to_string()).unwrap_or_default();
        let mut text = String::from(HEADER);
        text.push('\n');
        for record in &self.records {
            text.push_str(&format!(
                "{},{},{},{},{}\n",
                record.time,
                field(record.speed),
                field(record.direction),
                field(record.gust),
                record.quality.replace(',', ";")
            ));
        }
        text
    }

    /// The first and last year with a record.
    pub fn years(&self) -> Option<(i32, i32)> {
        let first = self.records.iter().map(|r| r.year).min()?;
        let last = self.records.iter().map(|r| r.year).max()?;
        Some((first, last))
    }

    /// The recorded speeds of one calendar month (1 to 12), in file order.
    pub fn speeds_in(&self, month: u32) -> Vec<f64> {
        self.records
            .iter()
            .filter(|r| r.month == month)
            .filter_map(|r| r.speed)
            .collect()
    }

    /// Each calendar month of the series, January first; `None` for a month with no speed.
    /// The rose is of the winds at or above `rose_from` m/s (0 for every wind that blew: a
    /// calm has no direction), so that a model can take the rose of the winds strong enough to
    /// move soil.
    pub fn months(&self, rose_from: f64) -> Vec<Option<Month>> {
        (1..=12u32)
            .map(|month| {
                let speeds = self.speeds_in(month);
                if speeds.is_empty() {
                    return None;
                }
                let mean = speeds.iter().sum::<f64>() / speeds.len() as f64;
                let directions: Vec<f64> = self
                    .records
                    .iter()
                    .filter(|r| r.month == month)
                    .filter(|r| r.speed.is_some_and(|s| s > 0.0 && s >= rose_from))
                    .filter_map(|r| r.direction)
                    .collect();
                Some(Month {
                    month,
                    speeds: speeds.len(),
                    mean_speed: mean,
                    weibull_k: weibull_shape(&speeds),
                    directions: directions.len(),
                    rose: Rose::from_directions(&directions).ok().map(|rose| rose.0),
                })
            })
            .collect()
    }
}

/// The squared coefficient of variation of a Weibull distribution of shape `k`:
/// `Γ(1 + 2/k) / Γ(1 + 1/k)² - 1`.
fn weibull_cv2(k: f64) -> f64 {
    let mean = gamma(1.0 + 1.0 / k);
    gamma(1.0 + 2.0 / k) / (mean * mean) - 1.0
}

/// The shape `k` of the Weibull distribution fitted to `speeds` by the method of moments: the
/// shape whose coefficient of variation (standard deviation over mean) is the sample's, found
/// by bisection and kept within 0.5 to 20. The standard deviation is the population's (divided
/// by the count). `None` with fewer than two speeds, or a mean of 0.
///
/// Calms count as speeds of 0, so a record with many calms comes out gustier (a lower `k`)
/// than its blowing hours alone would.
pub fn weibull_shape(speeds: &[f64]) -> Option<f64> {
    if speeds.len() < 2 {
        return None;
    }
    let n = speeds.len() as f64;
    let mean = speeds.iter().sum::<f64>() / n;
    if mean <= 0.0 {
        return None;
    }
    let variance = speeds.iter().map(|s| (s - mean) * (s - mean)).sum::<f64>() / n;
    let cv2 = variance / (mean * mean);
    let (mut low, mut high) = (0.5, 20.0);
    // The coefficient of variation falls as k rises.
    if cv2 >= weibull_cv2(low) {
        return Some(low);
    }
    if cv2 <= weibull_cv2(high) {
        return Some(high);
    }
    for _ in 0..60 {
        let middle = 0.5 * (low + high);
        if weibull_cv2(middle) > cv2 {
            low = middle;
        } else {
            high = middle;
        }
    }
    Some(0.5 * (low + high))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn dodge() -> Place {
        Place::new("Dodge City", 37.77, -99.97)
    }

    #[test]
    fn a_series_reads_back_as_written() {
        let text = "time,speed_ms,direction_deg,gust_ms,quality\n\
                    1935-04-14,9.5,350,21.5,ok\n\
                    1935-04-15T06:00,,,,\n\
                    1936-01-02,3.25,725,,est\n";
        let series = Series::from_csv(text, dodge(), 10.0, "wind.csv").unwrap();
        assert_eq!(series.records.len(), 3);
        assert_eq!(series.records[0].speed, Some(9.5));
        assert_eq!(series.records[0].gust, Some(21.5));
        assert_eq!(series.records[1].speed, None);
        assert_eq!((series.records[1].year, series.records[1].month), (1935, 4));
        // A direction past 360 is brought round.
        assert_eq!(series.records[2].direction, Some(5.0));
        assert_eq!(series.years(), Some((1935, 1936)));
        let again = Series::from_csv(&series.to_csv(), dodge(), 10.0, "wind.csv").unwrap();
        assert_eq!(again, series);
    }

    #[test]
    fn a_bad_file_is_refused_with_its_line() {
        let read = |text: &str| {
            Series::from_csv(text, dodge(), 10.0, "wind.csv")
                .unwrap_err()
                .to_string()
        };
        assert!(read("when,speed\n").contains("first line"));
        let header = "time,speed_ms,direction_deg,gust_ms,quality\n";
        assert!(read(&format!("{header}1935-04-14,fast,,,\n")).contains("line 2"));
        assert!(read(&format!("{header}1935-04-14,-2,,,\n")).contains("speed_ms"));
        assert!(read(&format!("{header}1935-13-14,2,,,\n")).contains("YYYY-MM-DD"));
        assert!(read(&format!("{header}1935-04-14,2,,\n")).contains("4 fields"));
        assert!(Record::new("April 1935", None, None).is_err());
    }

    #[test]
    fn the_weibull_shape_is_the_one_with_the_samples_spread() {
        // The quantiles of a Weibull distribution of a known shape, 2,000 of them.
        for k in [1.3, 2.0, 2.2, 3.5] {
            let n = 2000;
            let speeds: Vec<f64> = (0..n)
                .map(|i| {
                    let p = (i as f64 + 0.5) / n as f64;
                    8.0 * (-(1.0 - p).ln()).powf(1.0 / k)
                })
                .collect();
            let fitted = weibull_shape(&speeds).unwrap();
            assert!((fitted / k - 1.0).abs() < 0.01, "{k} came back as {fitted}");
        }
        // A Rayleigh wind (k = 2) has a coefficient of variation of sqrt(4/π - 1).
        assert!((weibull_cv2(2.0) - (4.0 / std::f64::consts::PI - 1.0)).abs() < 1e-12);
        assert_eq!(weibull_shape(&[5.0]), None);
        assert_eq!(weibull_shape(&[0.0, 0.0]), None);
        // A steady wind is as peaked as the fit allows; a wild one as flat.
        assert_eq!(weibull_shape(&[5.0, 5.0, 5.0]), Some(20.0));
        assert_eq!(
            weibull_shape(&[0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 90.0]),
            Some(0.5)
        );
    }

    #[test]
    fn months_give_the_mean_the_shape_and_the_rose() {
        let mut series = Series::new(dodge(), 10.0);
        for (time, speed, direction) in [
            ("2014-03-01", 6.0, Some(0.0)),
            ("2014-03-02", 10.0, Some(90.0)),
            ("2015-03-03", 2.0, Some(180.0)),
            ("2015-03-04", 0.0, Some(270.0)),
            ("2015-04-01", 4.0, None),
        ] {
            series
                .records
                .push(Record::new(time, Some(speed), direction).unwrap());
        }
        series
            .records
            .push(Record::new("2015-03-05", None, Some(45.0)).unwrap());
        let months = series.months(0.0);
        assert_eq!(months.len(), 12);
        assert!(months[0].is_none() && months[4].is_none());
        let march = months[2].as_ref().unwrap();
        assert_eq!((march.month, march.speeds), (3, 4));
        assert_eq!(march.mean_speed, 4.5);
        // The calm and the record with no speed have no place in the rose.
        assert_eq!(march.directions, 3);
        let rose = march.rose.unwrap();
        assert!((rose[0] - 1.0 / 3.0).abs() < 1e-12 && (rose[2] - 1.0 / 3.0).abs() < 1e-12);
        assert!((rose[4] - 1.0 / 3.0).abs() < 1e-12 && rose[6] == 0.0);
        // The rose of the winds of 5 m/s and more.
        let strong = series.months(5.0);
        let rose = strong[2].as_ref().unwrap().rose.unwrap();
        assert_eq!(rose, [0.5, 0.0, 0.5, 0.0, 0.0, 0.0, 0.0, 0.0]);
        // April has a speed and no direction.
        let april = months[3].as_ref().unwrap();
        assert_eq!((april.speeds, april.directions, april.rose), (1, 0, None));
        assert_eq!(april.weibull_k, None);
    }

    #[test]
    fn distances_are_great_circles() {
        let elkhart = Place::new("Elkhart", 37.0, -101.9);
        // Dodge City to Elkhart is about 190 km.
        let d = dodge().distance_km(&elkhart);
        assert!((d - 191.0).abs() < 3.0, "{d}");
        assert_eq!(dodge().distance_km(&dodge()), 0.0);
        // A degree of latitude is 111.2 km.
        let north = Place::new("north", 38.0, -101.9);
        assert!((elkhart.distance_km(&north) - 111.19).abs() < 0.05);
    }
}

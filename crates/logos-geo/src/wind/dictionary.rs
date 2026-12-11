//! The `dictionary.toml` beside a wind series file: where it came from and what its columns
//! are, in the form the models' other data files use (`description`, `source`, `url`,
//! `retrieved`, `format`, `[[column]]`), with the license, each fetched file's SHA-256
//! (`[[fetched]]`), and, for a wind carried from another place, the `[transfer]` table.
//! A model's Info tab and its attribution draw from this file.

use crate::wind::fetch::FetchedWind;
use crate::wind::sources::WindSourceInfo;
use crate::wind::transfer::{Table, toml_float, toml_string};

/// What a series file's dictionary says.
#[derive(Clone, Debug)]
pub struct SeriesDictionary<'a> {
    /// What the file holds, in a sentence or two.
    pub description: String,
    pub source: &'a WindSourceInfo,
    /// The day the source was fetched, `YYYY-MM-DD`.
    pub retrieved: String,
    /// The height of the speeds above the ground, m.
    pub height: f64,
    /// What the direction column is at this source (the day's strongest wind's, the hour's).
    pub direction: &'a str,
    /// The source files the series was read from.
    pub fetched: &'a [FetchedWind],
    /// The transfer, when the series was carried from another place.
    pub transfer: Option<&'a Table>,
}

/// The day of a time in seconds since 1970-01-01 UTC, as `YYYY-MM-DD` (the proleptic Gregorian
/// calendar, by the usual count of days from the civil date).
pub fn date_from_unix(seconds: u64) -> String {
    let days = (seconds / 86_400) as i64 + 719_468;
    let era = days.div_euclid(146_097);
    let day_of_era = days.rem_euclid(146_097);
    let year_of_era =
        (day_of_era - day_of_era / 1_460 + day_of_era / 36_524 - day_of_era / 146_096) / 365;
    let day_of_year = day_of_era - (365 * year_of_era + year_of_era / 4 - year_of_era / 100);
    let shifted_month = (5 * day_of_year + 2) / 153;
    let day = day_of_year - (153 * shifted_month + 2) / 5 + 1;
    let month = if shifted_month < 10 {
        shifted_month + 3
    } else {
        shifted_month - 9
    };
    let year = year_of_era + era * 400 + i64::from(month <= 2);
    format!("{year:04}-{month:02}-{day:02}")
}

impl SeriesDictionary<'_> {
    /// The dictionary as TOML text.
    pub fn to_toml(&self) -> String {
        let mut text = String::new();
        let mut line = |key: &str, value: String| text.push_str(&format!("{key} = {value}\n"));
        line("description", toml_string(&self.description));
        line("source", toml_string(self.source.notice));
        if let Some(first) = self.fetched.first() {
            line("url", toml_string(&first.item.url));
        }
        line("retrieved", toml_string(&self.retrieved));
        line("format", toml_string("csv"));
        line("license", toml_string(self.source.license));
        line("license_url", toml_string(self.source.license_url));
        let columns: [(&str, &str, &str, String); 5] = [
            (
                "time",
                "string",
                "",
                "The time of the observation, YYYY-MM-DD, with the hour after it where the \
                 source is hourly."
                    .to_string(),
            ),
            (
                "speed_ms",
                "number",
                "m/s",
                format!(
                    "Wind speed {} m above the ground; empty where not recorded.",
                    toml_float(self.height).trim_end_matches(".0")
                ),
            ),
            (
                "direction_deg",
                "number",
                "degrees",
                format!(
                    "Where the wind comes from, 0 north, clockwise: {}; empty where not recorded.",
                    self.direction
                ),
            ),
            (
                "gust_ms",
                "number",
                "m/s",
                "The gust, where the source has one; the quality column says which measure."
                    .to_string(),
            ),
            (
                "quality",
                "string",
                "",
                "The source's mark on the observation, as written.".to_string(),
            ),
        ];
        for (name, kind, unit, description) in columns {
            text.push_str("\n[[column]]\n");
            text.push_str(&format!("name = {}\n", toml_string(name)));
            text.push_str(&format!("type = {}\n", toml_string(kind)));
            if !unit.is_empty() {
                text.push_str(&format!("unit = {}\n", toml_string(unit)));
            }
            text.push_str(&format!("description = {}\n", toml_string(&description)));
        }
        for file in self.fetched {
            text.push_str("\n[[fetched]]\n");
            text.push_str(&format!("file = {}\n", toml_string(&file.item.file_name)));
            text.push_str(&format!("url = {}\n", toml_string(&file.item.url)));
            text.push_str(&format!("bytes = {}\n", file.bytes));
            text.push_str(&format!("sha256 = {}\n", toml_string(&file.sha256)));
        }
        if let Some(table) = self.transfer {
            text.push('\n');
            text.push_str(&table.to_toml());
        }
        text
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::place::fetch::Size;
    use crate::wind::fetch::WindItem;
    use crate::wind::series::{Place, Record, Series};
    use crate::wind::sources::{GHCN_DAILY, WindSource};
    use crate::wind::transfer::{Recipe, Speed, transfer};

    #[test]
    fn days_since_1970_are_dates() {
        assert_eq!(date_from_unix(0), "1970-01-01");
        assert_eq!(date_from_unix(86_399), "1970-01-01");
        assert_eq!(date_from_unix(86_400), "1970-01-02");
        // 29 February 2024, and the days around the turn of 2026 to 2027.
        assert_eq!(date_from_unix(1_709_164_800), "2024-02-29");
        assert_eq!(date_from_unix(1_798_761_599), "2026-12-31");
        assert_eq!(date_from_unix(1_798_761_600), "2027-01-01");
        assert_eq!(date_from_unix(951_782_400), "2000-02-29");
    }

    #[test]
    fn the_dictionary_says_where_a_series_came_from() {
        let dodge = Place::new("Dodge City", 37.77, -99.97);
        let fetched = [FetchedWind {
            item: WindItem {
                source: WindSource::GhcnDaily,
                station: "USW00013985".into(),
                place: dodge.clone(),
                years: (2013, 2022),
                url: "https://example.test/daily?stations=USW00013985".into(),
                file_name: "wind_ghcn-daily_dodge-city_2013_2022.source.csv".into(),
                size: Size::Unknown,
            },
            data: Vec::new(),
            bytes: 123_456,
            sha256: "ab".repeat(32),
        }];
        let mut source = Series::new(dodge, 10.0);
        source
            .records
            .push(Record::new("2013-01-01", Some(3.2), Some(350.0)).unwrap());
        let raw = Recipe {
            speed: Speed::Raw,
            ..Recipe::default()
        };
        let moved = transfer(
            &source,
            &Place::new("Elkhart", 37.0, -101.9),
            None,
            &raw,
            None,
        )
        .unwrap();
        let dictionary = SeriesDictionary {
            description: "Daily wind at Dodge City, 2013 to 2022, used at \"Elkhart\".".into(),
            source: &GHCN_DAILY,
            retrieved: "2026-11-11".into(),
            height: 10.0,
            direction: "the direction of the day's fastest 2-minute wind",
            fetched: &fetched,
            transfer: Some(&moved.table),
        };
        let text = dictionary.to_toml();
        for line in [
            "description = \"Daily wind at Dodge City, 2013 to 2022, used at \\\"Elkhart\\\".\"",
            "url = \"https://example.test/daily?stations=USW00013985\"",
            "retrieved = \"2026-11-11\"",
            "format = \"csv\"",
            "license = \"Public domain (a work of the U.S. government); NOAA asks to be cited\"",
            "name = \"speed_ms\"",
            "unit = \"m/s\"",
            "description = \"Wind speed 10 m above the ground; empty where not recorded.\"",
            "[[fetched]]",
            "file = \"wind_ghcn-daily_dodge-city_2013_2022.source.csv\"",
            "bytes = 123456",
            "[transfer]",
            "method = \"raw\"",
        ] {
            assert!(
                text.lines().any(|l| l == line),
                "no line `{line}` in\n{text}"
            );
        }
        assert!(text.contains(&format!("sha256 = \"{}\"", "ab".repeat(32))));
        assert!(text.starts_with("description = "));
        assert_eq!(text.matches("[[column]]").count(), 5);
        // The top-level keys come before the first table, as TOML needs.
        let first_table = text.find("\n[[column]]").unwrap();
        assert!(text.find("license_url = ").unwrap() < first_table);
        // Without a transfer there is no table for one.
        let plain = SeriesDictionary {
            transfer: None,
            ..dictionary
        };
        assert!(!plain.to_toml().contains("[transfer]"));
    }
}

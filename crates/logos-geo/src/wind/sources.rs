//! Where wind records come from: each source's
//! name, license, what a press sends and whether it needs a key; the address of a request; the
//! reading of what comes back; and which source to prefer for a place and a period.
//!
//! Sources that need no account come first. One that needs a key is listed, so
//! that the user sees it greyed with a line about the key, and is never planned without one.
//! Nothing here touches the network.

use crate::wind::series::{Place, Record, Series};
use crate::{Error, Result};

/// A source of wind records.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum WindSource {
    /// NOAA's Global Historical Climatology Network - Daily: a station's daily wind.
    GhcnDaily,
    /// NOAA's Global Historical Climatology Network - hourly: a station's hourly wind.
    Ghcnh,
    /// The NOAA-CIRES-DOE 20th Century Reanalysis, version 3: gridded, 1836 to 2015.
    Reanalysis20c,
    /// NASA POWER (MERRA-2): gridded, 1981 on.
    NasaPower,
    /// ECMWF's ERA5 through the Copernicus Climate Data Store: gridded, 1940 on. Needs a key.
    Era5,
}

/// What the user is told before anything is fetched, and what goes into the dictionary and
/// the attribution.
#[derive(Clone, Copy, Debug)]
pub struct WindSourceInfo {
    pub id: WindSource,
    /// The name on the press.
    pub name: &'static str,
    /// What kind of record it is, in a few words.
    pub kind: &'static str,
    /// The first and last year it can cover (the last is `None` for "to the present").
    pub span: (i32, Option<i32>),
    pub license: &'static str,
    pub license_url: &'static str,
    /// The citation or notice the source asks for.
    pub notice: &'static str,
    pub host: &'static str,
    /// What the user's press sends.
    pub sends: &'static str,
    /// Whether it needs the user's own account or key ("bring your own key").
    pub needs_key: bool,
    /// One line about the key, for the greyed press.
    pub key_note: &'static str,
    /// Whether this crate can fetch and read it yet.
    pub built: bool,
}

pub const GHCN_DAILY: WindSourceInfo = WindSourceInfo {
    id: WindSource::GhcnDaily,
    name: "NOAA GHCN-Daily",
    kind: "a weather station's daily wind",
    span: (1763, None),
    license: "Public domain (a work of the U.S. government); NOAA asks to be cited",
    license_url: "https://www.ncei.noaa.gov/products/land-based-station/global-historical-climatology-network-daily",
    notice: "Menne, M.J., I. Durre, B. Korzeniewski, S. McNeill, K. Thomas, X. Yin, S. Anthony, \
R. Ray, R.S. Vose, B.E. Gleason, and T.G. Houston (2012). Global Historical Climatology Network \
- Daily (GHCN-Daily), Version 3. NOAA National Climatic Data Center. doi:10.7289/V5D21VHZ. \
Retrieved through NOAA NCEI's Access Data Service (dataset daily-summaries, metric units).",
    host: "www.ncei.noaa.gov (NOAA's Access Data Service, no account)",
    sends: "the station's identifier and the first and last day, from your computer's address",
    needs_key: false,
    key_note: "",
    built: true,
};

pub const GHCNH: WindSourceInfo = WindSourceInfo {
    id: WindSource::Ghcnh,
    name: "NOAA GHCN hourly",
    kind: "a weather station's hourly wind",
    span: (1790, None),
    license: "Public domain (a work of the U.S. government); NOAA asks to be cited",
    license_url: "https://www.ncei.noaa.gov/products/global-historical-climatology-network-hourly",
    notice: "Menne, M.J., S. Noone, N.W. Casey, R.H. Dunn, S. McNeill, D. Kantor, P.W. Thorne, \
K. Orcutt, S. Cunningham, and N. Risavi (2023). Global Historical Climatology Network-Hourly \
(GHCNh). NOAA National Centers for Environmental Information.",
    host: "www.ncei.noaa.gov (NOAA's file server, no account)",
    sends: "the station's identifier and the years, from your computer's address",
    needs_key: false,
    key_note: "",
    built: true,
};

pub const REANALYSIS_20C: WindSourceInfo = WindSourceInfo {
    id: WindSource::Reanalysis20c,
    name: "NOAA-CIRES-DOE 20th Century Reanalysis V3",
    kind: "a reanalysis grid cell's wind, from surface pressure alone: smooth, not gusts",
    span: (1836, Some(2015)),
    license: "Public data of NOAA's Physical Sciences Laboratory, with the citation requested",
    license_url: "https://psl.noaa.gov/data/gridded/data.20thC_ReanV3.html",
    notice: "Slivinski, L.C., and others (2019). Towards a more reliable historical \
reanalysis: Improvements for version 3 of the Twentieth Century Reanalysis system. Quarterly \
Journal of the Royal Meteorological Society, 145, 2876-2908. doi:10.1002/qj.3598. Data provided \
by the NOAA PSL, Boulder, Colorado, USA, from their website at https://psl.noaa.gov.",
    host: "psl.noaa.gov (NOAA's Physical Sciences Laboratory, no account)",
    sends: "the grid cell and the years, from your computer's address",
    needs_key: false,
    key_note: "",
    built: false,
};

pub const NASA_POWER: WindSourceInfo = WindSourceInfo {
    id: WindSource::NasaPower,
    name: "NASA POWER (MERRA-2)",
    kind: "a reanalysis grid cell's daily wind",
    span: (1981, None),
    license: "NASA open data, with the acknowledgement requested",
    license_url: "https://power.larc.nasa.gov/docs/referencing/",
    notice: "These data were obtained from the NASA Langley Research Center (LaRC) POWER \
Project funded through the NASA Earth Science/Applied Science Program.",
    host: "power.larc.nasa.gov (no account)",
    sends: "the place's latitude and longitude and the years, from your computer's address",
    needs_key: false,
    key_note: "",
    built: false,
};

pub const ERA5: WindSourceInfo = WindSourceInfo {
    id: WindSource::Era5,
    name: "ECMWF ERA5",
    kind: "a reanalysis grid cell's hourly wind",
    span: (1940, None),
    license: "Copernicus license: free of charge, with the attribution required",
    license_url: "https://cds.climate.copernicus.eu/",
    notice: "Contains modified Copernicus Climate Change Service information. Hersbach, H., \
and others (2020). The ERA5 global reanalysis. Quarterly Journal of the Royal Meteorological \
Society, 146, 1999-2049. doi:10.1002/qj.3803.",
    host: "cds.climate.copernicus.eu (the Copernicus Climate Data Store)",
    sends: "the area, the years and your key, from your computer's address",
    needs_key: true,
    key_note: "Needs your own free Copernicus Climate Data Store account and its key",
    built: false,
};

/// Every source, those needing no key first.
pub const ALL: [&WindSourceInfo; 5] = [&GHCN_DAILY, &GHCNH, &REANALYSIS_20C, &NASA_POWER, &ERA5];

pub fn info(id: WindSource) -> &'static WindSourceInfo {
    match id {
        WindSource::GhcnDaily => &GHCN_DAILY,
        WindSource::Ghcnh => &GHCNH,
        WindSource::Reanalysis20c => &REANALYSIS_20C,
        WindSource::NasaPower => &NASA_POWER,
        WindSource::Era5 => &ERA5,
    }
}

/// The folder of a source's files in a cache, and the first part of a written file's name.
pub fn slug(id: WindSource) -> &'static str {
    match id {
        WindSource::GhcnDaily => "ghcn-daily",
        WindSource::Ghcnh => "ghcnh",
        WindSource::Reanalysis20c => "20cr-v3",
        WindSource::NasaPower => "nasa-power",
        WindSource::Era5 => "era5",
    }
}

// ---- GHCN-Daily through NOAA's Access Data Service ---------------------------------------------

/// The wind elements of GHCN-Daily that a request asks for: the average wind (`AWND`), the
/// fastest 2-minute wind and its direction (`WSF2`, `WDF2`) and the fastest 5-second wind and
/// its direction (`WSF5`, `WDF5`). A station has those its instruments recorded; most
/// cooperative stations have none.
pub const GHCN_WIND_TYPES: [&str; 5] = ["AWND", "WSF2", "WDF2", "WSF5", "WDF5"];

/// The address of a station's daily wind from NOAA's Access Data Service, in metric units,
/// from 1 January of `first` to 31 December of `last`: the form the Dust Bowl model's own
/// weather files were fetched by.
pub fn ghcn_daily_url(station: &str, first: i32, last: i32) -> String {
    format!(
        "https://www.ncei.noaa.gov/access/services/data/v1?dataset=daily-summaries\
         &stations={station}&startDate={first}-01-01&endDate={last}-12-31&dataTypes={}\
         &format=csv&units=metric&includeStationName=true",
        GHCN_WIND_TYPES.join(",")
    )
}

/// One line of a CSV file as its fields: commas separate, double quotes enclose, a doubled
/// quote inside quotes is a quote.
pub fn csv_fields(line: &str) -> Vec<String> {
    let mut fields = Vec::new();
    let mut field = String::new();
    let mut quoted = false;
    let mut chars = line.chars().peekable();
    while let Some(c) = chars.next() {
        match c {
            '"' if quoted && chars.peek() == Some(&'"') => {
                field.push('"');
                chars.next();
            }
            '"' => quoted = !quoted,
            ',' if !quoted => fields.push(std::mem::take(&mut field)),
            c => field.push(c),
        }
    }
    fields.push(field);
    fields
}

/// Reads what [`ghcn_daily_url`] gives (a CSV with the columns `STATION`, `NAME`, `DATE` and
/// those of the wind elements the station has) as a series at `place`, 10 m above the ground.
///
/// The speed is the day's average wind, `AWND`. The direction is that of the day's fastest
/// 2-minute wind, `WDF2` (the direction the strongest wind came from, which is what matters to
/// erosion, and not the day's mean direction, which GHCN-Daily doesn't carry). The gust is the
/// fastest 5-second wind, `WSF5`, or failing that the fastest 2-minute wind, `WSF2`; which of
/// the two is in the quality column. Rows of another station than `station` are left out.
pub fn read_ghcn_daily(text: &str, station: &str, place: Place, what: &str) -> Result<Series> {
    let format = |message: String| Error::Format {
        path: what.to_string(),
        message,
    };
    let mut lines = text.lines().filter(|line| !line.trim().is_empty());
    let header = csv_fields(
        lines
            .next()
            .ok_or_else(|| format("the file is empty".into()))?
            .trim_start_matches('\u{feff}'),
    );
    let column = |name: &str| header.iter().position(|h| h.trim() == name);
    let (Some(station_at), Some(date_at)) = (column("STATION"), column("DATE")) else {
        return Err(format(
            "the first line must name the columns STATION and DATE".into(),
        ));
    };
    let wind: Vec<Option<usize>> = GHCN_WIND_TYPES.iter().map(|name| column(name)).collect();
    let mut series = Series::new(place, 10.0);
    for (n, line) in lines.enumerate() {
        let fields = csv_fields(line);
        let text_at = |at: usize| fields.get(at).map(|f| f.trim()).unwrap_or("");
        if text_at(station_at) != station {
            continue;
        }
        let number = |at: Option<usize>| -> Result<Option<f64>> {
            let Some(at) = at else { return Ok(None) };
            let field = text_at(at);
            if field.is_empty() {
                return Ok(None);
            }
            match field.parse::<f64>() {
                Ok(value) if value.is_finite() && value >= 0.0 => Ok(Some(value)),
                _ => Err(format(format!(
                    "line {}: \"{field}\" is not a wind value",
                    n + 2
                ))),
            }
        };
        let (awnd, wsf2, wdf2, wsf5) = (
            number(wind[0])?,
            number(wind[1])?,
            number(wind[2])?,
            number(wind[3])?,
        );
        let mut record = Record::new(text_at(date_at), awnd, wdf2.map(|d| d % 360.0))
            .map_err(|e| format(format!("line {}: {e}", n + 2)))?;
        (record.gust, record.quality) = match (wsf5, wsf2) {
            (Some(gust), _) => (Some(gust), "gust WSF5".to_string()),
            (None, Some(gust)) => (Some(gust), "gust WSF2".to_string()),
            (None, None) => (None, String::new()),
        };
        series.records.push(record);
    }
    Ok(series)
}

// ---- GHCN hourly, by station and year -----------------------------------------------------------

/// The address of a station's hourly record for one year: a file of values separated by `|`.
/// A year the station has no record for is not found.
pub fn ghcnh_year_url(station: &str, year: i32) -> String {
    format!(
        "https://www.ncei.noaa.gov/oa/global-historical-climatology-network/hourly/access/by-year\
         /{year}/psv/GHCNh_{station}_{year}.psv"
    )
}

/// Reads a GHCN hourly file (values separated by `|`, the first line the column names) as a
/// series at `place`, 10 m above the ground: `DATE` (`YYYY-MM-DDTHH:MM:SS`), `wind_speed` and
/// `wind_gust` in m/s, and `wind_direction` in degrees, where 360 is north and 0 marks a calm,
/// which has no direction. The quality column is the speed's quality code as written. A row
/// with neither a speed nor a direction is left out.
pub fn read_ghcnh(text: &str, place: Place, what: &str) -> Result<Series> {
    let format = |message: String| Error::Format {
        path: what.to_string(),
        message,
    };
    let mut lines = text.lines().filter(|line| !line.trim().is_empty());
    let header: Vec<&str> = lines
        .next()
        .ok_or_else(|| format("the file is empty".into()))?
        .trim_start_matches('\u{feff}')
        .split('|')
        .map(str::trim)
        .collect();
    let column = |name: &str| header.iter().position(|h| *h == name);
    let (Some(date_at), Some(speed_at)) = (column("DATE"), column("wind_speed")) else {
        return Err(format(
            "the first line must name the columns DATE and wind_speed".into(),
        ));
    };
    let (direction_at, gust_at, quality_at) = (
        column("wind_direction"),
        column("wind_gust"),
        column("wind_speed_Quality_Code"),
    );
    let mut series = Series::new(place, 10.0);
    for (n, line) in lines.enumerate() {
        let fields: Vec<&str> = line.split('|').collect();
        let text_at = |at: Option<usize>| at.and_then(|at| fields.get(at)).map_or("", |f| f.trim());
        let number = |at: Option<usize>| -> Result<Option<f64>> {
            let field = text_at(at);
            if field.is_empty() {
                return Ok(None);
            }
            match field.parse::<f64>() {
                Ok(value) if value.is_finite() && value >= 0.0 => Ok(Some(value)),
                _ => Err(format(format!(
                    "line {}: \"{field}\" is not a wind value",
                    n + 2
                ))),
            }
        };
        let speed = number(Some(speed_at))?;
        // 0 marks a calm; 360 is north.
        let direction = number(direction_at)?
            .filter(|d| *d != 0.0)
            .map(|d| d % 360.0);
        if speed.is_none() && direction.is_none() {
            continue;
        }
        let time = text_at(Some(date_at));
        let time = time.strip_suffix(":00").unwrap_or(time);
        let mut record = Record::new(time, speed, direction)
            .map_err(|e| format(format!("line {}: {e}", n + 2)))?;
        record.gust = number(gust_at)?;
        record.quality = text_at(quality_at).to_string();
        series.records.push(record);
    }
    Ok(series)
}

// ---- Which source to prefer --------------------------------------------------------------------

/// A station that could serve a place: what a station search says about it.
#[derive(Clone, Debug, PartialEq)]
pub struct Station {
    pub source: WindSource,
    /// The source's identifier of the station.
    pub id: String,
    pub place: Place,
    /// The first and last year in which it recorded wind.
    pub wind_years: (i32, i32),
}

/// The choice of a source for "the real wind here, in this period", and why.
#[derive(Clone, Debug, PartialEq)]
pub struct Choice {
    pub source: WindSource,
    /// The station, for a station source.
    pub station: Option<Station>,
    /// The years to fetch: the period asked for, or for a climatology the station's own.
    pub years: (i32, i32),
    /// Whether the wind is a stand-in from another period, to be labeled as such.
    pub climatology: bool,
    /// One sentence for the user.
    pub why: String,
}

/// How far a station can be and still stand for a place, km, unless told.
pub const NEAR_KM: f64 = 50.0;

/// Chooses the source for the wind at `place` over `years` (in this order): a station
/// within `near_km` that recorded wind through the period, daily before hourly; else a
/// reanalysis that spans the period (the 20th Century Reanalysis before 1940; ERA5 from 1940
/// when the user has a key, NASA POWER from 1981 otherwise); else the nearest station's own
/// years as a climatology, labeled as one; else the reanalysis however early. `None` when
/// there is neither a station nor a reanalysis for the years.
pub fn prefer(
    place: &Place,
    years: (i32, i32),
    stations: &[Station],
    near_km: f64,
    has_era5_key: bool,
) -> Option<Choice> {
    let mut near: Vec<(&Station, f64)> = stations
        .iter()
        .map(|station| (station, station.place.distance_km(place)))
        .filter(|(_, distance)| *distance <= near_km)
        .collect();
    // Daily before hourly, then the nearest, then by identifier, so that the choice is fixed.
    near.sort_by(|a, b| {
        (a.0.source, a.1, &a.0.id)
            .partial_cmp(&(b.0.source, b.1, &b.0.id))
            .unwrap_or(std::cmp::Ordering::Equal)
    });
    let covers =
        |station: &Station| station.wind_years.0 <= years.0 && station.wind_years.1 >= years.1;
    if let Some((station, distance)) = near.iter().find(|(station, _)| covers(station)) {
        return Some(Choice {
            source: station.source,
            station: Some((*station).clone()),
            years,
            climatology: false,
            why: format!(
                "{} recorded wind at {}, {:.0} km away, through {} to {}.",
                info(station.source).name,
                station.place.name,
                distance,
                years.0,
                years.1
            ),
        });
    }
    let spans = |source: &WindSourceInfo| {
        source.span.0 <= years.0 && source.span.1.is_none_or(|last| last >= years.1)
    };
    let reanalysis = if years.0 < 1940 {
        spans(&REANALYSIS_20C).then_some(&REANALYSIS_20C)
    } else if has_era5_key {
        Some(&ERA5)
    } else if spans(&NASA_POWER) {
        Some(&NASA_POWER)
    } else {
        spans(&REANALYSIS_20C).then_some(&REANALYSIS_20C)
    };
    if let Some(source) = reanalysis {
        return Some(Choice {
            source: source.id,
            station: None,
            years,
            climatology: false,
            why: format!(
                "No station within {near_km:.0} km recorded wind through {} to {}; {} spans \
                 those years. It is {}.",
                years.0, years.1, source.name, source.kind
            ),
        });
    }
    near.first().map(|(station, distance)| Choice {
        source: station.source,
        station: Some((*station).clone()),
        years: station.wind_years,
        climatology: true,
        why: format!(
            "No wind was recorded here in {} to {}. This is the wind of {} to {} at {}, {:.0} \
             km away: a typical wind, not that period's.",
            years.0,
            years.1,
            station.wind_years.0,
            station.wind_years.1,
            station.place.name,
            distance
        ),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn dodge() -> Place {
        Place::new("Dodge City", 37.77, -99.97)
    }

    #[test]
    fn the_daily_address_is_the_models() {
        assert_eq!(
            ghcn_daily_url("USW00013985", 2013, 2022),
            "https://www.ncei.noaa.gov/access/services/data/v1?dataset=daily-summaries\
             &stations=USW00013985&startDate=2013-01-01&endDate=2022-12-31\
             &dataTypes=AWND,WSF2,WDF2,WSF5,WDF5&format=csv&units=metric&includeStationName=true"
        );
    }

    #[test]
    fn a_daily_file_reads_as_a_series() {
        let text = "\"STATION\",\"NAME\",\"DATE\",\"AWND\",\"WDF2\",\"WDF5\",\"WSF2\",\"WSF5\"\n\
                    \"USW00013985\",\"DODGE CITY REGIONAL AIRPORT, KS US\",\"2013-01-01\",\"3.2\",\"360\",\"350\",\"8.9\",\"11.2\"\n\
                    \"USW00013985\",\"DODGE CITY REGIONAL AIRPORT, KS US\",\"2013-01-02\",\"5.5\",\"200\",\"\",\"12.1\",\"\"\n\
                    \"USC00143855\",\"HUGOTON, KS US\",\"2013-01-02\",\"\",\"\",\"\",\"\",\"\"\n\
                    \"USW00013985\",\"DODGE CITY REGIONAL AIRPORT, KS US\",\"2013-01-03\",\"\",\"\",\"\",\"\",\"\"\n";
        let series = read_ghcn_daily(text, "USW00013985", dodge(), "daily.csv").unwrap();
        assert_eq!(series.records.len(), 3);
        let first = &series.records[0];
        assert_eq!(
            (first.speed, first.direction, first.gust),
            (Some(3.2), Some(0.0), Some(11.2))
        );
        assert_eq!(first.quality, "gust WSF5");
        let second = &series.records[1];
        assert_eq!(
            (second.speed, second.direction, second.gust),
            (Some(5.5), Some(200.0), Some(12.1))
        );
        assert_eq!(second.quality, "gust WSF2");
        assert_eq!(series.records[2].speed, None);
        // A station with no wind elements gives a series of days with no speed.
        let bare =
            "\"STATION\",\"NAME\",\"DATE\"\n\"USC00143855\",\"HUGOTON, KS US\",\"1935-04-14\"\n";
        let series = read_ghcn_daily(bare, "USC00143855", dodge(), "daily.csv").unwrap();
        assert_eq!((series.records.len(), series.records[0].speed), (1, None));
        // What is refused.
        let read = |text: &str| {
            read_ghcn_daily(text, "USW00013985", dodge(), "daily.csv")
                .unwrap_err()
                .to_string()
        };
        assert!(read("").contains("empty"));
        assert!(read("\"NAME\",\"AWND\"\n").contains("STATION and DATE"));
        assert!(read("STATION,DATE,AWND\nUSW00013985,2013-01-01,gale\n").contains("line 2"));
        assert_eq!(
            csv_fields("a,\"b, c\",\"d \"\"e\"\"\","),
            ["a", "b, c", "d \"e\"", ""]
        );
    }

    #[test]
    fn an_hourly_file_reads_as_a_series() {
        assert_eq!(
            ghcnh_year_url("USW00013985", 1935),
            "https://www.ncei.noaa.gov/oa/global-historical-climatology-network/hourly/access/by-year\
             /1935/psv/GHCNh_USW00013985_1935.psv"
        );
        let text = "STATION|Station_name|DATE|temperature|wind_direction|wind_direction_Quality_Code|wind_speed|wind_speed_Quality_Code|wind_gust\n\
                    USW00013985|DODGE CITY|1935-04-14T14:00:00|21.1|360|1|9.8|1|\n\
                    USW00013985|DODGE CITY|1935-04-14T15:00:00|20.0|020|1|17.5|1|26.8\n\
                    USW00013985|DODGE CITY|1935-04-14T16:00:00|12.2|000|1|0.0|1|\n\
                    USW00013985|DODGE CITY|1935-04-14T17:00:00|11.0||||\n\
                    USW00013985|DODGE CITY|1935-04-14T18:00:00|10.0|||4.1|w|\n";
        let series = read_ghcnh(text, dodge(), "hourly.psv").unwrap();
        assert_eq!(series.records.len(), 4);
        let first = &series.records[0];
        // 360 is north; the time loses its seconds.
        assert_eq!(first.time, "1935-04-14T14:00");
        assert_eq!((first.speed, first.direction), (Some(9.8), Some(0.0)));
        assert_eq!((first.year, first.month), (1935, 4));
        assert_eq!(series.records[1].gust, Some(26.8));
        // A calm has a speed of 0 and no direction; a row with no wind at all is left out.
        assert_eq!(
            (series.records[2].speed, series.records[2].direction),
            (Some(0.0), None)
        );
        assert_eq!(
            (series.records[3].speed, series.records[3].direction),
            (Some(4.1), None)
        );
        assert_eq!(series.records[3].quality, "w");
        let read = |text: &str| {
            read_ghcnh(text, dodge(), "hourly.psv")
                .unwrap_err()
                .to_string()
        };
        assert!(read("").contains("empty"));
        assert!(read("STATION|DATE\n").contains("DATE and wind_speed"));
        assert!(read("DATE|wind_speed\n1935-04-14T14:00:00|strong\n").contains("line 2"));
    }

    #[test]
    fn the_source_is_chosen_by_station_then_reanalysis_then_climatology() {
        let elkhart = Place::new("Elkhart", 37.0, -101.9);
        let hugoton = Station {
            source: WindSource::GhcnDaily,
            id: "USC00143855".into(),
            place: Place::new("Hugoton", 37.17, -101.35),
            wind_years: (1995, 2020),
        };
        let airport = Station {
            source: WindSource::Ghcnh,
            id: "USW00093997".into(),
            place: Place::new("Elkhart airport", 37.0, -101.88),
            wind_years: (1998, 2024),
        };
        let stations = [airport.clone(), hugoton.clone()];
        // A station that recorded wind through the period: daily before hourly.
        let choice = prefer(&elkhart, (2000, 2010), &stations, 60.0, false).unwrap();
        assert_eq!(choice.source, WindSource::GhcnDaily);
        assert_eq!(choice.station, Some(hugoton));
        assert!(!choice.climatology && choice.why.contains("Hugoton"));
        // Only the hourly station covers these years.
        let choice = prefer(&elkhart, (2021, 2023), &stations, 60.0, false).unwrap();
        assert_eq!(choice.source, WindSource::Ghcnh);
        // The 1930s: no station recorded wind, so the reanalysis that spans them.
        let choice = prefer(&elkhart, (1930, 1939), &stations, 60.0, false).unwrap();
        assert_eq!(choice.source, WindSource::Reanalysis20c);
        assert!(choice.why.contains("smooth, not gusts"), "{}", choice.why);
        // From 1940 a key brings ERA5; without one, NASA POWER from 1981.
        let far: [Station; 0] = [];
        assert_eq!(
            prefer(&elkhart, (1985, 1990), &far, 50.0, true)
                .unwrap()
                .source,
            WindSource::Era5
        );
        assert_eq!(
            prefer(&elkhart, (1985, 1990), &far, 50.0, false)
                .unwrap()
                .source,
            WindSource::NasaPower
        );
        assert_eq!(
            prefer(&elkhart, (1950, 1960), &far, 50.0, false)
                .unwrap()
                .source,
            WindSource::Reanalysis20c
        );
        // A station that stopped before the period ends: the reanalysis that reaches it.
        let choice = prefer(&elkhart, (2016, 2026), &stations[1..], 60.0, false).unwrap();
        assert!(choice.source == WindSource::NasaPower);
        let choice = prefer(&elkhart, (1700, 1710), &stations, 60.0, false).unwrap();
        assert!(choice.climatology);
        assert_eq!(choice.years, (1995, 2020));
        assert!(choice.why.contains("a typical wind"));
        assert_eq!(prefer(&elkhart, (1700, 1710), &far, 50.0, false), None);
    }

    #[test]
    fn every_source_says_what_it_is() {
        let mut slugs = Vec::new();
        for source in ALL {
            assert!(!source.name.is_empty() && !source.license.is_empty());
            assert!(source.license_url.starts_with("https://"));
            assert_eq!(source.needs_key, !source.key_note.is_empty());
            assert_eq!(info(source.id).name, source.name);
            slugs.push(slug(source.id));
        }
        slugs.dedup();
        assert_eq!(slugs.len(), 5);
        // Those that need no key come first.
        let first_keyed = ALL.iter().position(|s| s.needs_key).unwrap();
        assert!(ALL[first_keyed..].iter().all(|s| s.needs_key));
    }
}

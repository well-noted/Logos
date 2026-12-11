//! The host command `rain_sources_for_place`: every rain source Logos knows about, judged for
//! a place and the years the model needs (`logos_geo::place::rainsources`). Arithmetic only; no
//! network. The page shows the list in the data panel and in the new-place Build, with honest
//! states: usable for the whole span, for part of it, outside the place, outside the era; and
//! ready, needs your account, or coming soon.

use logos_geo::Envelope;
use logos_geo::place::rainsources::{self, Report};
use logos_geo::wind::dictionary::date_from_unix;
use serde::{Deserialize, Serialize};

/// The place (degrees, WGS 84) and the years. With no `from` and `to`, the span follows the
/// model's era (`eras`, any number of `[first, last]` pairs: the span of the set), or 2016 to
/// 2020 for a model with no era.
#[derive(Debug, Clone, Default, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct Request {
    pub west: f64,
    pub east: f64,
    pub south: f64,
    pub north: f64,
    pub from: Option<i32>,
    pub to: Option<i32>,
    pub eras: Vec<(i32, i32)>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Dto {
    /// The span the model's era gives by default (the page preselects it).
    pub default_from: i32,
    pub default_to: i32,
    #[serde(flatten)]
    pub report: Report,
}

/// The year the newest data are for: this year.
fn this_year() -> i32 {
    let today = date_from_unix(
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map_or(0, |d| d.as_secs()),
    );
    today
        .get(0..4)
        .and_then(|y| y.parse().ok())
        .unwrap_or(rainsources::MODERN_DEFAULT.1)
}

pub fn sources_for(req: &Request) -> Result<Dto, String> {
    sources_for_at(req, this_year())
}

pub fn sources_for_at(req: &Request, latest_year: i32) -> Result<Dto, String> {
    let ok = [req.west, req.east, req.south, req.north]
        .iter()
        .all(|v| v.is_finite());
    if !ok
        || req.west > req.east
        || req.south > req.north
        || req.south < -90.0
        || req.north > 90.0
        || req.west < -180.0
        || req.east > 180.0
    {
        return Err(
            "The place's area is not on the map: west to east within 180 degrees and south to north within 90."
                .to_string(),
        );
    }
    let (df, dt) = rainsources::default_span(&req.eras);
    let years = (req.from.unwrap_or(df), req.to.unwrap_or(dt));
    if years.0 > years.1 {
        return Err("The first year is after the last.".to_string());
    }
    let area = Envelope::new(req.west, req.east, req.south, req.north);
    Ok(Dto {
        default_from: df,
        default_to: dt,
        report: rainsources::for_place(area, years, latest_year),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn req(json: &str) -> Request {
        serde_json::from_str(json).unwrap()
    }

    #[test]
    fn a_modern_model_gets_2016_to_2020_and_a_ready_default() {
        let r = req(r#"{"west":2.25,"east":2.45,"south":48.8,"north":49.0}"#);
        let d = sources_for_at(&r, 2026).unwrap();
        assert_eq!((d.default_from, d.default_to), (2016, 2020));
        assert_eq!((d.report.from, d.report.to), (2016, 2020));
        assert_eq!(d.report.default_source, Some("chirps3"));
        let v = serde_json::to_value(&d).unwrap();
        assert_eq!(v["defaultFrom"], 2016);
        assert!(v["sources"].as_array().unwrap().len() >= 10);
    }

    #[test]
    fn an_era_sets_the_span_and_the_full_range_stays_selectable() {
        let r = req(r#"{"west":-102,"east":-101.5,"south":37,"north":37.4,"eras":[[1930,1940]]}"#);
        let d = sources_for_at(&r, 2026).unwrap();
        assert_eq!((d.report.from, d.report.to), (1930, 1940));
        assert_eq!(d.report.default_source, Some("gpcc"));
        // The user widens it to the full range: CHIRPS covers part of it.
        let wide =
            req(r#"{"west":-102,"east":-101.5,"south":37,"north":37.4,"from":1891,"to":2025}"#);
        let w = sources_for_at(&wide, 2026).unwrap();
        let chirps = w
            .report
            .sources
            .iter()
            .find(|a| a.info.id == "chirps3")
            .unwrap();
        assert_eq!(
            chirps.fit,
            rainsources::Fit::Part {
                from: 1981,
                to: 2025
            }
        );
        // ...and GPCC all of it.
        let gpcc = w
            .report
            .sources
            .iter()
            .find(|a| a.info.id == "gpcc")
            .unwrap();
        assert_eq!(gpcc.fit, rainsources::Fit::Whole);
    }

    #[test]
    fn a_span_no_built_source_covers_says_so_plainly() {
        let r = req(
            r#"{"west":-112.2,"east":-111.9,"south":33.3,"north":33.6,"eras":[[-1500,-1400]]}"#,
        );
        let d = sources_for_at(&r, 2026).unwrap();
        assert_eq!(d.report.default_source, None);
        let m = d.report.message.unwrap();
        assert!(m.contains("1500 BCE to 1400 BCE"), "{m}");
        assert!(m.contains("coming soon"), "{m}");
    }

    #[test]
    fn a_bad_area_is_refused() {
        let r = req(r#"{"west":10,"east":5,"south":0,"north":1}"#);
        assert!(sources_for_at(&r, 2026).is_err());
    }
}
